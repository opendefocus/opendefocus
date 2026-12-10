// Diffusion and bloom: a mip pyramid that spreads light into a wide halo of Gaussian-like levels.
// downsample builds the pyramid, upsample_accumulate sums its levels from the coarsest up, and composite writes the
// frame. Pixels are RGBA f32 in rows; only RGB scatters. Texels outside a level drop out of every average.

struct Params {
    // Source width and height, then destination width and height, in texels.
    sizes: vec4<u32>,
    // x: weight of the destination level, y: weight of the coarser level, z: amount.
    weights: vec4<f32>,
    // x: bloom threshold, y: knee, z: 1 when only the light above the threshold scatters.
    bloom: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> input_pixels: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> output_pixels: array<vec4<f32>>;

const LUMA = vec3<f32>(0.2126, 0.7152, 0.0722);
const KNEE_EPSILON: f32 = 1.0e-5;

// Share of a pixel that bloom scatters; the same formula as `highlight_share` in post.rs.
fn highlight_share(color: vec3<f32>) -> f32 {
    let luma = dot(color, LUMA);
    if luma <= 0.0 {
        return 0.0;
    }
    let threshold = params.bloom.x;
    let knee = params.bloom.y;
    let soft = clamp(luma - threshold + knee, 0.0, 2.0 * knee);
    let scattered = max(soft * soft / (4.0 * knee + KNEE_EPSILON), luma - threshold);
    return min(scattered / luma, 1.0);
}

// The light of one pixel that scatters: all of it, or the part above the threshold.
fn scattered_light(color: vec3<f32>) -> vec3<f32> {
    if params.bloom.z > 0.5 {
        return color * highlight_share(color);
    }
    return color;
}

// Weight of tap `tap` (0 to 3) of the [1 3 3 1] / 8 tent that halves a level.
fn down_weight(tap: i32) -> f32 {
    return select(1.0, 3.0, tap == 1 || tap == 2);
}

// Averages the 4x4 texels of `input_pixels` around each 2x2 block, so that the mean of the level is kept.
@compute @workgroup_size(8, 8, 1)
fn downsample(@builtin(global_invocation_id) id: vec3<u32>) {
    let source_size = vec2<i32>(params.sizes.xy);
    let target_size = vec2<u32>(params.sizes.zw);
    if id.x >= target_size.x || id.y >= target_size.y {
        return;
    }
    var sum = vec3<f32>(0.0);
    var total = 0.0;
    for (var row = 0; row < 4; row++) {
        let y = i32(id.y) * 2 + row - 1;
        for (var column = 0; column < 4; column++) {
            let x = i32(id.x) * 2 + column - 1;
            if x < 0 || y < 0 || x >= source_size.x || y >= source_size.y {
                continue;
            }
            let weight = down_weight(row) * down_weight(column);
            let color = input_pixels[u32(y) * u32(source_size.x) + u32(x)].rgb;
            sum += scattered_light(color) * weight;
            total += weight;
        }
    }
    output_pixels[id.y * target_size.x + id.x] = vec4<f32>(sum / total, 0.0);
}

// Weights of the four coarse texels that a fine pixel reads along one axis. The fine pixel lies `fraction` of a
// coarse texel past the first texel's neighbour; the weights are the (1 2 1) / 4 tent applied to a linear lookup.
fn up_weights(fraction: f32) -> vec4<f32> {
    return 0.25 * vec4<f32>(
        1.0 - fraction,
        2.0 - fraction,
        1.0 + fraction,
        fraction,
    );
}

// Reads the coarse level `input_pixels` at fine pixel (x, y) with a smooth, mean-preserving tent upsample.
fn upsample_at(x: u32, y: u32) -> vec3<f32> {
    let coarse_size = vec2<i32>(params.sizes.xy);
    let position = (vec2<f32>(f32(x), f32(y)) + 0.5) * 0.5 - 0.5;
    let base = vec2<i32>(floor(position));
    let fraction = position - floor(position);
    let weights_x = up_weights(fraction.x);
    let weights_y = up_weights(fraction.y);
    var sum = vec3<f32>(0.0);
    var total = 0.0;
    for (var row = 0; row < 4; row++) {
        let sample_y = base.y + row - 1;
        if sample_y < 0 || sample_y >= coarse_size.y {
            continue;
        }
        for (var column = 0; column < 4; column++) {
            let sample_x = base.x + column - 1;
            if sample_x < 0 || sample_x >= coarse_size.x {
                continue;
            }
            let weight = weights_y[row] * weights_x[column];
            sum += input_pixels[u32(sample_y) * u32(coarse_size.x) + u32(sample_x)].rgb * weight;
            total += weight;
        }
    }
    return sum / total;
}

// level = weight * level + coarser weight * upsampled coarser level, in place.
@compute @workgroup_size(8, 8, 1)
fn upsample_accumulate(@builtin(global_invocation_id) id: vec3<u32>) {
    let target_size = vec2<u32>(params.sizes.zw);
    if id.x >= target_size.x || id.y >= target_size.y {
        return;
    }
    let index = id.y * target_size.x + id.x;
    let level = output_pixels[index].rgb;
    output_pixels[index] = vec4<f32>(params.weights.x * level + params.weights.y * upsample_at(id.x, id.y), 0.0);
}

// frame = frame - amount * scattered light + amount * halo. Alpha stays.
@compute @workgroup_size(8, 8, 1)
fn composite(@builtin(global_invocation_id) id: vec3<u32>) {
    let target_size = vec2<u32>(params.sizes.zw);
    if id.x >= target_size.x || id.y >= target_size.y {
        return;
    }
    let index = id.y * target_size.x + id.x;
    let pixel = output_pixels[index];
    let amount = params.weights.z;
    let color = pixel.rgb - amount * scattered_light(pixel.rgb) + amount * upsample_at(id.x, id.y);
    output_pixels[index] = vec4<f32>(color, pixel.a);
}
