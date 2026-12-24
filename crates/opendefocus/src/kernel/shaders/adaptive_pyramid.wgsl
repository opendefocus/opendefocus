// Near/far mip reduction and the writes of the gather textures share the layer buffer.
struct PyramidSettings { frame: vec4<u32>, }
@group(0) @binding(0) var<uniform> settings: PyramidSettings;
@group(0) @binding(1) var<storage, read> source: array<f32>;
@group(0) @binding(2) var<storage, read_write> target_pixels: array<f32>;
@group(0) @binding(2) var near_color: texture_storage_2d<rgba32float, write>;
@group(0) @binding(3) var far_color: texture_storage_2d<rgba32float, write>;
@group(0) @binding(4) var near_metadata: texture_storage_2d<rgba32float, write>;
@group(0) @binding(5) var far_metadata: texture_storage_2d<rgba32float, write>;
@group(0) @binding(6) var<storage, read> source_color: array<vec4<f32>>;

// Weight that a black pixel keeps where CoCs are mixed by brightness.
const COC_WEIGHT_FLOOR: f32 = 1.0e-3;
// The weight that is added to it for a near pixel. A near surface also covers what lies behind it, by its area and not
// by its light: beside a dark blurred surface, a white one without this floor took 1 % of its cover.
const NEAR_COC_WEIGHT_FLOOR: f32 = 0.1;

// Weight of the CoC of a layer pixel with the premultiplied `color` and `valid`ity in a mix with its neighbours: its light.
// The mixed colour is mostly that of the brightest pixel, and has to keep that pixel's blur. An even mix gave the edge of
// a lamp a blur between its own and that of the wall behind it, and its light landed in rings around its disc.
fn layer_light(color: vec3<f32>, valid: f32) -> f32 {
    if valid <= 0.0 { return 0.0; }
    return max(dot(color, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0) + COC_WEIGHT_FLOOR * valid;
}

// Smallest CoC, in pixels of the pyramid's base, that the light of a far pixel is taken to spread over in `far_density`.
// Without it a sharp surface gave its CoC to all that shares a texel with it, and brightened the blur beside it.
const DENSITY_COC_FLOOR: f32 = 12.0;

// Weight of the CoC of a far pixel with the `light` from `layer_light`: what it adds to each pixel of its disc. A lamp
// in front of a wall that is blurred more fills a smaller disc, so its light counts for more than the wall's. By light
// alone the edge of a lamp got a blur in between, and drew specks around the disc.
fn far_density(light: f32, coc: f32) -> f32 {
    let radius = max(abs(coc), DENSITY_COC_FLOOR);
    return light / (radius * radius);
}

// Tent weight of the four source rows or columns from one before a texel's own two on: the [1 3 3 1] filter keeps
// the centre of everything it averages where it was. A 2x2 box moved anything smaller than a mip texel to the texel's
// centre, so the sampled gather put a blur up to a pixel off Accurate's, depending on where the content fell on the
// half-size grid. Taps beyond the frame drop out and the rest are renormalised.
fn tent_weight(tap: i32) -> f32 {
    return select(3.0, 1.0, tap == 0 || tap == 3);
}

// Shares of the widest near CoC of a texel between which a near pixel fades into it. A texel has one blur, and the
// gather reads these texels only for wide ones: a sharp lantern that shared a texel with blurred reeds got their blur,
// and every sample that hit it drew a copy of it. A slope stays whole, as its pixels differ less.
const NEAR_KEPT_FROM: f32 = 0.25;
const NEAR_KEPT_TO: f32 = 0.5;

// Largest near CoC of the four rows and columns of pixels from `start` on.
fn widest_near(start: vec2<i32>) -> f32 {
    let low = max(start, vec2<i32>(0));
    let high = min(start + vec2<i32>(4), vec2<i32>(settings.frame.xy));
    var widest = 0.0;
    for (var y = low.y; y < high.y; y++) {
        for (var x = low.x; x < high.x; x++) {
            let base = (u32(y) * settings.frame.x + u32(x)) * 12u;
            if source[base + 10u] > 0.0 { widest = max(widest, source[base + 8u]); }
        }
    }
    return widest;
}

// Share with which a near pixel of `coc` counts in a texel whose widest near CoC is `widest`. The pixel added to both
// keeps a surface that crosses the focus whole.
fn near_share(coc: f32, widest: f32) -> f32 {
    return smoothstep(NEAR_KEPT_FROM, NEAR_KEPT_TO, (coc + 1.0) / (widest + 1.0));
}

@compute @workgroup_size(8, 8)
fn reduce_layers(@builtin(global_invocation_id) gid: vec3<u32>) {
    if gid.x >= settings.frame.z || gid.y >= settings.frame.w { return; }
    let start = vec2<i32>(gid.xy * 2u) - vec2<i32>(1);
    var color: array<f32, 8>;
    var near_coc = 0.0;
    var far_coc = 0.0;
    var near_valid = 0.0;
    var far_valid = 0.0;
    var far_weight = 0.0;
    var children = 0.0;
    let widest = widest_near(start);
    for (var dy = 0; dy < 4; dy++) {
        let y = start.y + dy;
        if y < 0 || y >= i32(settings.frame.y) { continue; }
        let wy = tent_weight(dy);
        for (var dx = 0; dx < 4; dx++) {
            let x = start.x + dx;
            if x < 0 || x >= i32(settings.frame.x) { continue; }
            let w = wy * tent_weight(dx);
            let base = (u32(y) * settings.frame.x + u32(x)) * 12u;
            let kept = near_share(source[base + 8u], widest);
            let nv = clamp(source[base + 10u], 0.0, 1.0) * w * kept;
            let fv = clamp(source[base + 11u], 0.0, 1.0) * w;
            for (var channel = 0u; channel < 8u; channel++) {
                color[channel] += source[base + channel] * w * select(1.0, kept, channel < 4u);
            }
            near_coc += source[base + 8u] * nv;
            let fw = far_density(layer_light(vec3<f32>(source[base + 4u], source[base + 5u], source[base + 6u]), clamp(source[base + 11u], 0.0, 1.0)), source[base + 9u]) * w;
            far_coc += source[base + 9u] * fw;
            far_weight += fw;
            near_valid += nv;
            far_valid += fv;
            children += w;
        }
    }
    let base = (gid.y * settings.frame.z + gid.x) * 12u;
    let divisor = max(children, 1.0);
    for (var channel = 0u; channel < 8u; channel++) {
        target_pixels[base + channel] = color[channel] / divisor;
    }
    target_pixels[base + 8u] = 0.0;
    target_pixels[base + 9u] = 0.0;
    if near_valid > 0.0 { target_pixels[base + 8u] = near_coc / near_valid; }
    if far_weight > 0.0 { target_pixels[base + 9u] = far_coc / far_weight; }
    target_pixels[base + 10u] = near_valid / divisor;
    target_pixels[base + 11u] = far_valid / divisor;
}

// The four floats of `source` from `at` on.
fn load_source(at: u32) -> vec4<f32> {
    return vec4<f32>(source[at], source[at + 1u], source[at + 2u], source[at + 3u]);
}

@compute @workgroup_size(8, 8)
fn pack_layers(@builtin(global_invocation_id) gid: vec3<u32>) {
    if gid.x >= settings.frame.x || gid.y >= settings.frame.y { return; }
    let index = gid.y * settings.frame.x + gid.x;
    let base = index * 12u;
    let coc = load_source(base + 8u);
    let near_light = layer_light(load_source(base).rgb, coc.z) + NEAR_COC_WEIGHT_FLOOR * coc.z;
    let far_light = far_density(layer_light(load_source(base + 4u).rgb, coc.w), coc.y);
    textureStore(near_color, gid.xy, load_source(base));
    textureStore(far_color, gid.xy, load_source(base + 4u));
    textureStore(near_metadata, gid.xy, vec4<f32>(coc.x * coc.z, coc.z, coc.x * near_light, near_light));
    textureStore(far_metadata, gid.xy, vec4<f32>(coc.y * coc.w, coc.w, coc.y * far_light, far_light));
}

// Writes the source colour that the gather reads. A near pixel takes its prepared colour, which the preparation cleaned
// of the surface behind it; the layer holds that colour times its coverage.
@compute @workgroup_size(8, 8)
fn pack_source(@builtin(global_invocation_id) gid: vec3<u32>) {
    if gid.x >= settings.frame.x || gid.y >= settings.frame.y { return; }
    let index = gid.y * settings.frame.x + gid.x;
    let valid = source[index * 12u + 10u];
    var color = source_color[index];
    if valid > 0.0 { color = load_source(index * 12u) / valid; }
    textureStore(near_color, gid.xy, color);
}
