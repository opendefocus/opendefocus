// Water on the front glass of the lens. throw_light sends grains of every bright light through the blobs of water on the
// part of the glass that the light passes, and counts where they land: a flare with the folds and rays of real caustics.
// settle smooths the counts, and compose lays soft drops, large planes and the flares over the picture.

struct Params {
    // Width and height of the window in pixels, number of lights, and 0.
    window: vec4<u32>,
    // Full-frame pixel of the window's first texel, and the factors from pixels to physical pixels.
    place: vec4<f32>,
    // Frame size in physical pixels, reach of the flares in physical pixels, and radius in radii of the aperture of the
    // glass around a light through which light can still reach the aperture.
    frame: vec4<f32>,
    // Units of the counts per unit of light, share of the light in the flares, contrast of the streaks, and
    // how far a view one physical pixel to the side passes the glass, in radii of the aperture.
    amounts: vec4<f32>,
    // Numbers of grains, of planes and of soft drops, and texels per row of the counts.
    counts: vec4<u32>,
    // Mean RGB of the picture, and the power by which light that bends little bends even less.
    mean: vec4<f32>,
}
struct Light { place: vec4<f32>, color: vec4<f32>, glass: vec4<f32> }
struct Blob { place: vec4<f32>, shape: vec4<f32> }
struct Plane { place: vec4<f32>, color: vec4<f32>, phases: vec4<f32>, stretch: vec4<f32> }
struct Smudge { place: vec4<f32>, shape: vec4<f32> }

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> lights: array<Light>;
@group(0) @binding(2) var<storage, read> blobs: array<Blob>;
@group(0) @binding(3) var<storage, read_write> counted: array<atomic<u32>>;
@group(0) @binding(4) var<storage, read_write> settled: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> flares: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read> planes: array<Plane>;
@group(0) @binding(6) var<storage, read> smudges: array<Smudge>;
@group(0) @binding(7) var picture: texture_2d<f32>;
@group(0) @binding(8) var picture_sampler: sampler;
@group(0) @binding(9) var<storage, read> frame: array<vec4<f32>>;
@group(0) @binding(10) var<storage, read_write> result: array<vec4<f32>>;

const TAU: f32 = 6.2831853;
// Grains per row of dispatched workgroups.
const GRAIN_ROW: u32 = 65536u;
// Largest slope of a bump exp(-r^2 / 2), which it has at r = 1.
const LARGEST_SLOPE: f32 = 0.60653066;
// Distance that grains are moved at most, in distances between grains.
const JITTER: f32 = 3.0;
// Shares by which red bends less and blue more than green.
const SPREAD: f32 = 0.012;
// Grains that land closer to their light than this stay part of it, in physical pixels.
const STAYS: f32 = 1.5;
// Edge in pixels of a texel of the counts.
const TEXEL: f32 = 2.0;
// Texels on every side that the wide mean of the counts takes.
const WIDE: i32 = 4;
// Mean units of the counts in the brightest grain.
const GRAIN_UNITS: f32 = 100.0;
// Share of its radius over which a plane fades at its crisp edge, and at the opposite side.
const CRISP: f32 = 0.05;
const MELTED: f32 = 0.62;
// Size of the waves in the outline of a plane.
const WAVES: f32 = 0.05;
// Width of the rim of a plane as a share of its radius, and its colour against that of the plane.
const RIM: f32 = 0.028;
const RIM_COLOR: vec3<f32> = vec3<f32>(0.62, 0.30, 0.09);
// Level of the picture that a soft drop shows, on which a texel is 64 pixels wide.
const SMUDGE_LEVEL: f32 = 6.0;

// How far the water at `at` on the glass bends light, as a share of the reach of the flares. `before` holds the first
// and the number of the blobs that can lie there.
fn bend(at: vec2<f32>, before: vec2<f32>) -> vec2<f32> {
    var sum = vec2<f32>(0.0);
    let first = u32(before.x);
    for (var i = first; i < first + u32(before.y); i++) {
        let blob = blobs[i];
        let offset = at - blob.place.xy;
        let u = vec2<f32>(dot(offset, blob.place.zw), dot(offset, vec2<f32>(-blob.place.w, blob.place.z))) * blob.shape.xy;
        let square = dot(u, u);
        if square > 18.0 { continue; }
        // The slope of the bump, which is steepest across its short side.
        let slope = u * blob.shape.xy / max(blob.shape.x, blob.shape.y) * exp(-0.5 * square) / LARGEST_SLOPE * blob.shape.z;
        sum -= slope.x * blob.place.zw + slope.y * vec2<f32>(-blob.place.w, blob.place.z);
    }
    // Fine water is a thin film between thick folds, so most of its light bends only a little and stays near the lamp.
    // A smooth drop spreads its light evenly.
    return sum * pow(max(length(sum), 1.0e-6), params.mean.w);
}

// A random number from 0 up to 1 for `word`.
fn scrambled(word: u32) -> f32 {
    let state = word * 747796405u + 2891336453u;
    let mixed = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return f32(((mixed >> 22u) ^ mixed) >> 8u) / 16777216.0;
}

@compute @workgroup_size(64, 1, 1)
fn throw_light(@builtin(global_invocation_id) id: vec3<u32>) {
    let grain = id.y * GRAIN_ROW + id.x;
    if grain >= params.counts.x { return; }
    // The light whose grain this is.
    var low = 0u;
    var high = params.window.z;
    while high - low > 1u {
        let middle = (low + high) / 2u;
        if u32(lights[middle].place.w) <= grain { low = middle; } else { high = middle; }
    }
    let light = lights[low];
    let number = grain - u32(light.place.w);
    // Evenly spread over the glass around the light: whole steps of 0.7548776662 and 0.5698402910 turns, as shares of 2^32, each moved
    // a little, as a regular pattern would show in smooth veils.
    let moved = (vec2<f32>(scrambled(number), scrambled(~number)) - 0.5) * JITTER / sqrt(max(light.color.w, 1.0));
    let even = fract(vec2<f32>(number * vec2<u32>(3242174889u, 2447445414u)) / 4294967296.0 + moved + 1.0);
    let on_glass = params.frame.w * sqrt(even.x) * vec2<f32>(cos(TAU * even.y), sin(TAU * even.y));
    let bent = bend(on_glass + light.glass.xy, light.glass.zw) * params.frame.z;
    if dot(bent, bent) < STAYS * STAYS { return; }
    // A light shines on the whole glass, and only what the water bends towards the aperture is seen. A flare
    // travels with its light, but shows only around its drop: all over the frame on a long lens, in a small part on a wide one.
    let pupil = on_glass - bent * params.amounts.w;
    if dot(pupil, pupil) > 1.0 { return; }
    let area = params.frame.w * params.frame.w;
    let energy = light.color.rgb / max(light.color.w, 1.0) * params.amounts.x * params.amounts.y * area;
    // Every grain has a wavelength of its own, from red to blue, so that the edges fade through the colours.
    let hue = f32(number * 2654435769u) / 4294967296.0;
    let landed = light.place.xy + light.place.z * pupil + bent * (1.0 + SPREAD * (2.0 * hue - 1.0));
    let texel = vec2<i32>(floor((landed / params.place.zw - params.place.xy) / TEXEL));
    let size = vec2<i32>(i32(params.counts.w), i32((params.window.y + 1u) / 2u));
    if any(texel < vec2<i32>(0)) || any(texel >= size) { return; }
    // On average one in every channel.
    let shares = vec3<f32>(2.0 - 2.0 * hue, 4.0 * min(hue, 1.0 - hue), 2.0 * hue);
    let rounding = scrambled(number ^ 0x5bd1e995u);
    for (var channel = 0u; channel < 3u; channel++) {
        // A random rounding keeps dim lights from vanishing.
        let units = u32(energy[channel] * shares[channel] + rounding);
        atomicAdd(&counted[u32(texel.y * size.x + texel.x) * 3u + channel], units);
    }
}

fn count_at(x: i32, y: i32) -> vec3<f32> {
    let size = vec2<i32>(i32(params.counts.w), i32((params.window.y + 1u) / 2u));
    if x < 0 || y < 0 || x >= size.x || y >= size.y { return vec3<f32>(0.0); }
    let i = u32(y * size.x + x) * 3u;
    return vec3<f32>(vec3<u32>(atomicLoad(&counted[i]), atomicLoad(&counted[i + 1u]), atomicLoad(&counted[i + 2u])));
}

@compute @workgroup_size(8, 8, 1)
fn settle(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<u32>(params.counts.w, (params.window.y + 1u) / 2u);
    if id.x >= size.x || id.y >= size.y { return; }
    var near = vec3<f32>(0.0);
    var middle = vec3<f32>(0.0);
    var wide = vec3<f32>(0.0);
    for (var y = -WIDE; y <= WIDE; y++) {
        for (var x = -WIDE; x <= WIDE; x++) {
            let count = count_at(i32(id.x) + x, i32(id.y) + y);
            wide += count;
            if max(abs(x), abs(y)) <= 2 { middle += count / 25.0; }
            if max(abs(x), abs(y)) <= 1 { near += count * f32((4 - 3 * abs(x)) * (4 - 3 * abs(y))) / 36.0; }
        }
    }
    let side = f32(2 * WIDE + 1);
    wide /= side * side;
    // Where the difference is no larger than the noise of so few grains, the veil is even and the wide mean is right.
    let noise = sqrt(max(dot(wide, vec3<f32>(1.0 / 3.0)) * GRAIN_UNITS, 1.0)) / 5.0;
    let structure = smoothstep(1.0, 4.0, abs(dot(middle - wide, vec3<f32>(1.0 / 3.0))) / noise);
    let sum = mix(wide, mix(middle, near, structure), structure);
    settled[id.y * size.x + id.x] = vec4<f32>(sum / (params.amounts.x * TEXEL * TEXEL), 0.0);
}

fn flare_texel(x: i32, y: i32) -> vec3<f32> {
    let size = vec2<i32>(i32(params.counts.w), i32((params.window.y + 1u) / 2u));
    let at = clamp(vec2<i32>(x, y), vec2<i32>(0), size - 1);
    return flares[u32(at.y * size.x + at.x)].rgb;
}

fn flare_at(pixel: vec2<f32>) -> vec3<f32> {
    let at = pixel / TEXEL - 0.5;
    let first = vec2<i32>(floor(at));
    let part = fract(at);
    return mix(
        mix(flare_texel(first.x, first.y), flare_texel(first.x + 1, first.y), part.x),
        mix(flare_texel(first.x, first.y + 1), flare_texel(first.x + 1, first.y + 1), part.x), part.y,
    );
}

fn random(cell: vec2<i32>) -> f32 {
    var v = bitcast<vec2<u32>>(cell) * vec2<u32>(1664525u, 1013904223u) + vec2<u32>(374761393u);
    v.x += v.y * 1103515245u;
    v ^= v.yx >> vec2<u32>(15u);
    v.x += v.y * 2246822519u;
    return f32((v.x ^ (v.x >> 13u)) >> 8u) / 16777216.0;
}

fn noise(at: vec2<f32>) -> f32 {
    let cell = vec2<i32>(floor(at));
    let part = fract(at);
    let soft = part * part * (3.0 - 2.0 * part);
    return mix(
        mix(random(cell), random(cell + vec2<i32>(1, 0)), soft.x),
        mix(random(cell + vec2<i32>(0, 1)), random(cell + vec2<i32>(1, 1)), soft.x), soft.y,
    );
}

// Light of a plane at a physical position.
fn plane_light(plane: Plane, place: vec2<f32>) -> vec3<f32> {
    let offset = (place - plane.place.xy) / plane.place.z;
    if dot(offset, offset) > 2.6 { return vec3<f32>(0.0); }
    let turn = plane.stretch.xy;
    let along = vec2<f32>(dot(offset, turn) / plane.stretch.z, dot(offset, vec2<f32>(-turn.y, turn.x)) * plane.stretch.z);
    let angle = atan2(along.y, along.x);
    let outline = 1.0 + WAVES * (cos(2.0 * angle + plane.phases.x) + 0.8 * cos(3.0 * angle + plane.phases.y)
        + 0.5 * cos(4.0 * angle + plane.phases.z) + 0.3 * cos(6.0 * angle + plane.phases.w));
    let far = length(along) / outline;
    let facing = 0.5 + 0.5 * cos(atan2(offset.y, offset.x) - plane.place.w);
    let fade = mix(MELTED, CRISP, smoothstep(0.15, 0.85, facing));
    let cover = 1.0 - smoothstep(1.0 - fade, 1.0 + 0.2 * fade, far);
    // Fine streaks along one direction, slightly bent, like creases in a film.
    let way = vec2<f32>(cos(plane.color.w), sin(plane.color.w));
    var line = vec2<f32>(dot(offset, way), dot(offset, vec2<f32>(-way.y, way.x)));
    line.y += 0.16 * sin(2.3 * line.x + plane.phases.x) + 0.10 * (noise(offset * 2.7 + plane.phases.yz) - 0.5);
    let streaks = 0.6 * noise(vec2<f32>(line.x * 2.2 + plane.phases.w, line.y * 34.0)) + 0.4 * noise(vec2<f32>(line.x * 4.0, line.y * 85.0 + plane.phases.z));
    let texture = 1.0 + 2.6 * params.amounts.z * (streaks - 0.5);
    let edge = (far - (1.0 - RIM)) / RIM;
    let rim = exp(-edge * edge) * smoothstep(0.35, 0.95, facing);
    return plane.color.rgb * (cover * texture + rim * RIM_COLOR);
}

@compute @workgroup_size(8, 8, 1)
fn compose(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= params.window.x || id.y >= params.window.y { return; }
    let index = id.y * params.window.x + id.x;
    let pixel = vec2<f32>(id.xy) + 0.5;
    let place = (params.place.xy + pixel) * params.place.zw;
    var color = frame[index].rgb;
    let size = vec2<f32>(textureDimensions(picture));
    for (var i = 0u; i < params.counts.z; i++) {
        let drop = smudges[i];
        let offset = (place - drop.place.xy) / drop.place.z;
        if dot(offset, offset) > 9.0 { continue; }
        let along = vec2<f32>(dot(offset, drop.shape.xy) / drop.shape.z, dot(offset, vec2<f32>(-drop.shape.y, drop.shape.x)));
        let angle = atan2(along.y, along.x);
        let far = length(along) / (1.0 + 0.07 * cos(2.0 * angle + drop.shape.w) + 0.05 * cos(3.0 * angle + 2.0 * drop.shape.w));
        let cover = (1.0 - smoothstep(0.25, 1.7, far)) * drop.place.w;
        if cover <= 0.0 { continue; }
        // It shows only a blur of the scene, dark on the side of the middle of the frame and milky on the outer side.
        let middle = (drop.place.xy / params.place.zw - params.place.xy) / size;
        let seen = 0.5 * textureSampleLevel(picture, picture_sampler, middle, SMUDGE_LEVEL).rgb + 0.5 * params.mean.rgb * vec3<f32>(0.96, 1.0, 1.05);
        let side = smoothstep(-0.9, 0.9, along.x);
        let shade = mix(1.0, mix(0.08, 1.8, side), 1.0 - smoothstep(0.7, 1.7, far));
        color = mix(color, seen * shade, cover);
    }
    for (var i = 0u; i < params.counts.y; i++) { color += plane_light(planes[i], place); }
    if params.counts.x > 0u { color += flare_at(pixel); }
    result[index] = vec4<f32>(color, frame[index].a);
}
