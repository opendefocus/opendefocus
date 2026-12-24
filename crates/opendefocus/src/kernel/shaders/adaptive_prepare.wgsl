struct Params {
    width: u32,
    height: u32,
    jump_step: u32,
    foreground_positive: u32,
    max_radius: f32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> source: array<f32>;
@group(0) @binding(2) var<storage, read> coc: array<f32>;
@group(0) @binding(3) var<storage, read> seeds_in: array<u32>;
@group(0) @binding(4) var<storage, read_write> seeds_out: array<u32>;
@group(0) @binding(5) var<storage, read_write> prepared: array<f32>;

// Smallest step in CoC between a near surface and the one it hides, in pixels and as a share of the larger CoC.
const NEAR_STEP: f32 = 0.5;
const NEAR_STEP_SHARE: f32 = 0.25;
// CoC over which a near surface beside a more blurred one moves to the layer behind it.
const BESIDE_FROM: f32 = 1.0;
const BESIDE_TO: f32 = 2.0;
// CoC step, relative to the smallest one between two surfaces, from which it moves there entirely.
const BESIDE_FULL_STEP: f32 = 1.3;
// Distance, as a share of its CoC, at which a pixel looks for the seeds of other silhouettes.
const BESIDE_PROBE: f32 = 0.5;

fn pixel_index(x: u32, y: u32) -> u32 { return y * params.width + x; }

// A pixel holds three seeds, each a position packed into one word: x in the low half, y in the high half. The far seed
// lies on a surface behind the focus. The other two lie on one in focus or in front of it, beside a clearly more
// blurred surface: the near seed where the pixel hides it, the own seed where it is the surface of the pixel. Frames are at most 16384 pixels on a side. The jump flood reads nine pixels' seeds per pass and is bound by
// memory: as four 32-bit coordinates they cost twice the time.
const SEEDS_PER_PIXEL: u32 = 3u;
const FAR_SEED: u32 = 0u;
const NEAR_SEED: u32 = 1u;
const OWN_SEED: u32 = 2u;
const NO_SEED: u32 = 0xffffffffu;
// Set in the near seed of a pixel that is a near seed for others.
const IS_NEAR_SEED: u32 = 0x8000u;
const NO_NEAR_SEED: u32 = 0xffff7fffu;

// Packs `seed`, or no seed when its x is negative.
fn pack_seed(seed: vec2<i32>) -> u32 {
    if (seed.x < 0) { return NO_SEED; }
    return u32(seed.x) | (u32(seed.y) << 16u);
}

// Unpacks a seed that `pack_seed` wrote; no seed is (-1, -1).
fn unpack_seed(packed: u32) -> vec2<i32> {
    if ((packed | IS_NEAR_SEED) == NO_SEED) { return vec2<i32>(-1); }
    return vec2<i32>(i32(packed & 0x7fffu), i32(packed >> 16u));
}

// Whether a surface with the CoC `behind` lies clearly behind one in front of the focus with the CoC `front`: a step
// that the slope of one surface does not make between neighbouring pixels.
fn is_hidden_by(behind: f32, front: f32) -> bool {
    return behind >= 0.0 && front - behind > max(NEAR_STEP, NEAR_STEP_SHARE * front);
}
fn foreground(value: f32) -> bool {
    // Treat the focal plane as an occluding near surface. Its zero CoC must
    // stay sharp at the output, while keeping it out of the blurred far layer
    // prevents that layer's mip chain from bleeding across focused silhouettes.
    if (params.foreground_positive != 0u) { return value >= 0.0; }
    return value <= 0.0;
}

// Whether a pixel with the CoC `own` keeps a near seed with the CoC `seed`: one that it hides, or, in focus itself, one
// in focus, as the pixels beside a silhouette pass the seeds of their surface on to those that it hides.
fn continues_behind(seed: f32, own: f32) -> bool {
    return is_hidden_by(seed, own) || max(seed, own) <= NEAR_STEP;
}

// Whether a pixel with the CoC `own` keeps an own seed with the CoC `seed`: one that may lie on the same near surface.
fn continues_beside(seed: f32, own: f32) -> bool {
    return seed >= 0.0 && own > 0.0 && !is_hidden_by(own, seed) && !is_hidden_by(seed, own);
}

// CoC at `position`, or zero outside the frame, with `inside` telling them apart.
fn coc_at(position: vec2<i32>, inside: ptr<function, bool>) -> f32 {
    if (any(position < vec2<i32>(0)) || position.x >= i32(params.width) || position.y >= i32(params.height)) {
        *inside = false;
        return 0.0;
    }
    return coc[pixel_index(u32(position.x), u32(position.y))];
}

fn source_at(position: vec2<i32>) -> vec4<f32> {
    let inside = clamp(position, vec2<i32>(0), vec2<i32>(i32(params.width), i32(params.height)) - vec2<i32>(1));
    let i = pixel_index(u32(inside.x), u32(inside.y)) * 4u;
    return vec4<f32>(source[i], source[i + 1u], source[i + 2u], source[i + 3u]);
}

// Pixels on the far side of a silhouette whose colour may still hold the surface in front: an antialiased or soft
// edge, or a depth that misses the edge of the colour.
const EDGE_BAND: i32 = 3;
// CoC step across a silhouette that is required per pixel of distance to the surface in front. A smaller step blurs
// the far side too little to hide that its detail was replaced, and may be one slanted surface.
const EDGE_COC_STEP: f32 = 4.0;
// Smallest CoC rise per pixel that is followed towards the surface in front.
const EDGE_OWN_STEP: f32 = 0.25;
// CoC change per pixel, relative to the rise at the silhouette, below which the depth has levelled off. A slanted
// surface rises evenly, also through the focal plane, and never does.
const EDGE_LEVEL_RATIO: f32 = 0.25;
// Coverage at which a far pixel starts to count as mixed, and from which its far colour is replaced entirely.
const EDGE_MIN_COVERAGE: f32 = 0.02;
const EDGE_FULL_COVERAGE: f32 = 0.1;
// Squared distance from the line between both colours, relative to the squared length of the line or of the colour,
// whichever is smaller, up to which a colour is a mixture of the two, and from which it is another colour. Relative
// to the line alone, every colour beside a bright light passed as a mixture with it, which repeated the light. A
// single limit left holes in textured edges.
const EDGE_MIN_RESIDUAL: f32 = 0.02;
const EDGE_MAX_RESIDUAL: f32 = 0.1;
// Pixels from a mixed pixel within which the depth has to level off on both sides.
const EDGE_LEVEL_REACH: i32 = 2 * EDGE_BAND + 1;
// Directions in which the surface in front is searched.
const EDGE_DIRECTIONS = array<vec2<i32>, 8>(
    vec2<i32>(1, 0), vec2<i32>(-1, 0), vec2<i32>(0, 1), vec2<i32>(0, -1),
    vec2<i32>(1, 1), vec2<i32>(-1, -1), vec2<i32>(1, -1), vec2<i32>(-1, 1),
);

// A far pixel's share of the surface in front of it, with the colour and CoC of the background beside it and the
// CoC of that surface. Coverage is zero for a pixel that is not mixed. It may be lower than `share`, the
// `mixture_share` of the pixel, where the colours match only about or the pixels around it speak against a mixture.
struct EdgeMixture { coverage: f32, share: f32, back: vec4<f32>, back_coc: f32, front_coc: f32 };

// Share of `front` in the mixture of `front` and `back` that is closest to `color`.
fn mixture_share(color: vec4<f32>, front: vec4<f32>, back: vec4<f32>) -> f32 {
    let line = front - back;
    return clamp(dot(color - back, line) / max(dot(line, line), 1e-6), 0.0, 1.0);
}

// Share of `front` in `color`, which is zero unless `color` is a mixture of `front` and `back`.
fn mixture_coverage(color: vec4<f32>, front: vec4<f32>, back: vec4<f32>) -> f32 {
    let line = front - back;
    let length_squared = dot(line, line);
    if (length_squared <= 1e-6) { return 0.0; }
    let coverage = mixture_share(color, front, back);
    let residual = color - back - line * coverage;
    let scale = max(min(length_squared, dot(color.rgb, color.rgb)), 1e-6);
    return coverage * (1.0 - smoothstep(EDGE_MIN_RESIDUAL, EDGE_MAX_RESIDUAL, dot(residual, residual) / scale));
}

// Where the depth levels off on one side of a silhouette, if it does within reach, and the steepest rise on the way.
struct EdgeSide { position: vec2<i32>, coc: f32, levelled: bool, steepest: f32 };

// Follows the depth from `start` along `direction`, in which the CoC rises (`rise_sign` 1) or falls (-1) by about
// `slope` per pixel, to one pixel past where it levels off, as the first pixel there may still be mixed. Takes at
// least `least_steps` steps while the CoC does not turn back, and at most `most_steps`.
fn edge_side(start: vec2<i32>, direction: vec2<i32>, rise_sign: f32, slope: f32, least_steps: i32, most_steps: i32) -> EdgeSide {
    var inside = true;
    var side = EdgeSide(start, coc_at(start, &inside), false, slope);
    for (var step = 1; step <= most_steps; step += 1) {
        let next = side.position + direction;
        let next_coc = coc_at(next, &inside);
        let rise = (next_coc - side.coc) * rise_sign;
        side.steepest = max(side.steepest, rise);
        // The frame ends here, or another surface starts.
        if (!inside || rise < -EDGE_LEVEL_RATIO * side.steepest) {
            side.levelled = true;
            return side;
        }
        side.position = next;
        side.coc = next_coc;
        side.levelled = rise < EDGE_LEVEL_RATIO * side.steepest;
        if (side.levelled && step >= least_steps) { return side; }
    }
    return side;
}

// Mixture of the far pixel at `pixel` with a less blurred surface up to EDGE_BAND pixels away. Every pixel between
// that surface and `pixel` has to be mixed at least as much, so background detail of a similar colour stays.
fn edge_mixture(pixel: vec2<i32>) -> EdgeMixture {
    var result = EdgeMixture(0.0, 0.0, vec4<f32>(0.0), 0.0, 0.0);
    let own_coc = coc[pixel_index(u32(pixel.x), u32(pixel.y))];
    // Steepest rise in every direction, and the sum of the rises. The sum leads across the silhouette, also out of a
    // notch, whose sides are as steep as its end.
    var slopes = array<f32, 8>();
    var slope_steps = array<i32, 8>();
    var gradient = vec2<f32>(0.0);
    for (var k = 0; k < 8; k += 1) {
        let unit = length(vec2<f32>(EDGE_DIRECTIONS[k]));
        slopes[k] = EDGE_OWN_STEP;
        for (var step = 1; step <= EDGE_BAND; step += 1) {
            let distance = f32(step) * unit;
            var inside = true;
            let front_coc = coc_at(pixel + EDGE_DIRECTIONS[k] * step, &inside);
            if (!inside || distance > f32(EDGE_BAND)) { break; }
            let slope = (front_coc - own_coc) / distance;
            gradient += vec2<f32>(EDGE_DIRECTIONS[k]) * (max(slope, 0.0) / unit);
            if (slope > slopes[k]) {
                slopes[k] = slope;
                slope_steps[k] = step;
            }
        }
    }
    var direction = vec2<i32>(0);
    var steps = 0;
    var steepest = 0.0;
    var front_distance = 0.0;
    var alignment = 0.0;
    for (var k = 0; k < 8; k += 1) {
        let unit = length(vec2<f32>(EDGE_DIRECTIONS[k]));
        let along = dot(vec2<f32>(EDGE_DIRECTIONS[k]), gradient) / unit;
        if (slope_steps[k] > 0 && along > alignment) {
            alignment = along;
            direction = EDGE_DIRECTIONS[k];
            steps = slope_steps[k];
            steepest = slopes[k];
            front_distance = f32(steps) * unit;
        }
    }
    if (steps == 0) { return result; }
    let front = edge_side(pixel + direction * steps, direction, 1.0, steepest, 1, EDGE_LEVEL_REACH - steps);
    let back = edge_side(pixel, -direction, -1.0, steepest, EDGE_BAND + 1 - steps, EDGE_LEVEL_REACH);
    if (!front.levelled || !back.levelled || all(back.position == pixel)) { return result; }
    // Against the step further out, the depth is level on both sides of this pixel: it lies beside a bump on the surface
    // in front, a few pixels from the silhouette, and not on the silhouette itself.
    let outward_rise = own_coc - coc[pixel_index(u32(pixel.x - direction.x), u32(pixel.y - direction.y))];
    if (max(steepest, outward_rise) < EDGE_LEVEL_RATIO * back.steepest) { return result; }
    // A filtered depth puts the pixel between both sides, about halfway at the silhouette.
    let coc_step = max(front.coc - own_coc, 0.5 * (front.coc - back.coc));
    if (coc_step < EDGE_COC_STEP * front_distance) { return result; }
    result.front_coc = front.coc;
    result.back_coc = back.coc;
    result.back = source_at(back.position);
    let front_color = source_at(front.position);
    // Only a surface brighter than the background glows. A darker one next to a brighter object further back would
    // pull that object to the silhouette, so there only the antialiased pixel itself is split.
    let brightest = max(dot(front_color.rgb, vec3<f32>(1.0)), dot(source_at(pixel).rgb, vec3<f32>(1.0)));
    let glows = brightest > dot(result.back.rgb, vec3<f32>(1.0));
    if (!glows && front_distance > 1.5) { return result; }
    result.share = mixture_share(source_at(pixel), front_color, result.back);
    var coverage = 1.0;
    for (var step = 0; step < steps; step += 1) {
        coverage = min(coverage, mixture_coverage(source_at(pixel + direction * step), front_color, result.back));
    }
    if (!glows && outward_rise < EDGE_LEVEL_RATIO * steepest) {
        // Where the depth is not filtered, an antialiased pixel is the last mixed one. The same colour further out is
        // an object of the background. Its edge may cross the silhouette, so straight outward is not enough.
        var outward = 0.0;
        for (var k = 0; k < 8; k += 1) {
            let turn = dot(vec2<f32>(EDGE_DIRECTIONS[k]), vec2<f32>(-direction));
            if (turn <= 0.0) { continue; }
            outward = max(outward, mixture_coverage(source_at(pixel + EDGE_DIRECTIONS[k]), front_color, result.back));
        }
        coverage -= outward;
    }
    result.coverage = select(0.0, coverage, coverage > EDGE_MIN_COVERAGE);
    return result;
}

// Difference between the colours of both surfaces, relative to the brighter one, from which the colour of a pixel tells its
// share of them, and from which it does so entirely.
const SHARE_MIN_CONTRAST: f32 = 0.1;
const SHARE_FULL_CONTRAST: f32 = 0.3;
// Largest CoC of a surface in front whose steps are smoothed, in pixels. More blur reaches the pixels beside the silhouette and
// smooths the steps by itself; a share on top of that, which is drawn sharp, stood out as a dot.
const SHAPE_MAX_BLUR: f32 = 0.5;
// How far the share by colour may lie from the one by the shape of the silhouette.
const SHAPE_MARGIN: f32 = 0.25;
// An antialiased picture has mixed pixels on the front side of a slanted silhouette. Share of the back up to which the colours
// there count as pure, and area by the shape from which pure colours mean that the picture has the stair steps of the depth.
const PURE_SHARE: f32 = 0.02;
const PURE_AREA: f32 = 0.1;
// Pixels along a silhouette within which the ends of its stair steps are searched. Flatter edges keep their steps.
const STAIR_REACH: i32 = 16;

// How far the silhouette between `pixel` and its neighbour in direction `across` has moved at the end of its stair step in
// direction `along`: half a pixel into `pixel` (0.5) or away from it (-0.5). Zero when no end is within reach. `steps` is
// the number of pixels to the end. Both sides are told apart by `threshold`, a CoC between theirs.
fn stair_end(pixel: vec2<i32>, across: vec2<i32>, along: vec2<i32>, threshold: f32, steps: ptr<function, f32>) -> f32 {
    var inside = true;
    let own = coc_at(pixel, &inside) > threshold;
    for (var step = 1; step <= STAIR_REACH; step += 1) {
        let here = coc_at(pixel + along * step, &inside) > threshold;
        let beside = coc_at(pixel + across + along * step, &inside) > threshold;
        if (!inside) { return 0.0; }
        if (here == own && beside != own) { continue; }
        *steps = f32(step) - 0.5;
        // A line of one pixel wide moves over whole: both sides swap, and the surface in front has moved towards the other.
        if (here != own && beside == own) { return select(0.5, -0.5, own); }
        return select(-0.5, 0.5, here != own);
    }
    return 0.0;
}

// Area of `pixel`, up to a half, that the surface on the other side of the silhouette towards `across` covers when the
// stair steps of the silhouette are drawn as the line through their middles. Only steps that go the same way at both ends
// lie on a line: corners, bumps and straight edges keep their shape.
fn stair_area(pixel: vec2<i32>, across: vec2<i32>, threshold: f32) -> f32 {
    let along = across.yx;
    var before = 0.0;
    var after = 0.0;
    let start = stair_end(pixel, across, -along, threshold, &before);
    if (start == 0.0) { return 0.0; }
    let end = stair_end(pixel, across, along, threshold, &after);
    if (start * end >= 0.0) { return 0.0; }
    let slope = (end - start) / (before + after);
    let middle = start + slope * before;
    let low = middle - 0.5 * abs(slope);
    let high = middle + 0.5 * abs(slope);
    if (high <= 0.0) { return 0.0; }
    if (low >= 0.0) { return middle; }
    return 0.5 * high * high / abs(slope);
}

// The part of a pixel beside a sharp silhouette that the surface on the other side covers, by the shape of the
// silhouette, with the direction to that surface. The area is zero for a pixel without one.
struct EdgeShape { area: f32, across: vec2<i32> };

// Finds the `EdgeShape` of `pixel`.
fn edge_shape(pixel: vec2<i32>) -> EdgeShape {
    var result = EdgeShape(0.0, vec2<i32>(0));
    var inside = true;
    let own = coc_at(pixel, &inside);
    var most = 0.0;
    // Both sides of a thin line add up. A step to the side and one up or down are the same corner of the same line.
    var areas = vec2<f32>(0.0);
    for (var k = 0; k < 4; k += 1) {
        inside = true;
        let other = coc_at(pixel + EDGE_DIRECTIONS[k], &inside);
        let front = max(own, other);
        if (!inside || abs(own - other) < EDGE_COC_STEP || abs(front) > SHAPE_MAX_BLUR) { continue; }
        let area = stair_area(pixel, EDGE_DIRECTIONS[k], 0.5 * (own + other));
        areas += area * vec2<f32>(abs(EDGE_DIRECTIONS[k]));
        if (area > most) {
            most = area;
            result.across = EDGE_DIRECTIONS[k];
        }
    }
    result.area = min(max(areas.x, areas.y), 0.5);
    return result;
}

// Position on the surface that lies `towards` from `pixel`, a pixel further from the silhouette where that is still on it,
// as the first one may be mixed.
fn past_edge(pixel: vec2<i32>, towards: vec2<i32>, threshold: f32) -> vec2<i32> {
    var inside = true;
    let first = coc_at(pixel + towards, &inside) > threshold;
    let second = coc_at(pixel + 2 * towards, &inside) > threshold;
    return pixel + towards * select(1, 2, inside && first == second);
}

// Splits the pixel at `pixel` between both surfaces of the silhouette it lies on by the shape of the silhouette, where the
// colour did not already tell its share.
fn compose_edge_shape(pixel: vec2<i32>, output_i: u32) {
    let edge = edge_shape(pixel);
    if (edge.area <= 0.0) { return; }
    var inside = true;
    let own_coc = coc_at(pixel, &inside);
    let other_coc = coc_at(pixel + edge.across, &inside);
    let threshold = 0.5 * (own_coc + other_coc);
    let is_front = own_coc > other_coc;
    let other = past_edge(pixel, edge.across, threshold);
    let same = past_edge(pixel, -edge.across, threshold);
    let front_at = select(other, same, is_front);
    let back_at = select(same, other, is_front);
    let own = source_at(pixel);
    let front = source_at(front_at);
    let back = source_at(back_at);
    // The colour tells the share exactly where both surfaces differ and the pixel is a mixture of them; the shape is off by
    // a tenth, so it only decides where the colour does not, and bounds what the colour may say.
    let line = front - back;
    let share = mixture_share(own, front, back);
    let residual = own - back - line * share;
    let scale = max(dot(line, line), 1e-6);
    let largest = max(max(dot(front, front), dot(back, back)), 1e-6);
    let told = smoothstep(SHARE_MIN_CONTRAST, SHARE_FULL_CONTRAST, sqrt(dot(line, line) / largest))
        * (1.0 - smoothstep(EDGE_MIN_RESIDUAL, EDGE_MAX_RESIDUAL, dot(residual, residual) / scale));
    let shape = select(edge.area, 1.0 - edge.area, is_front);
    let edge_front = select(pixel + edge.across, pixel, is_front);
    let outward = select(-edge.across, edge.across, is_front);
    var mixed = 0.0;
    for (var step = -1; step <= 1; step += 1) {
        let at = edge_front + step * edge.across.yx;
        if (coc_at(at, &inside) > threshold && coc_at(at + outward, &inside) <= threshold) {
            // Where the depth misses the edge of the colour, the pixel across still shows the surface in front.
            let missed = smoothstep(0.5, 0.75, mixture_share(source_at(at + outward), front, back));
            mixed = max(mixed, max(missed, 1.0 - mixture_share(source_at(at), front, back)));
        }
    }
    let antialiased = max(smoothstep(PURE_SHARE, 3.0 * PURE_SHARE, mixed), 1.0 - smoothstep(0.5 * PURE_AREA, PURE_AREA, edge.area));
    // On the far side `edge_mixture` already took the share that the colour tells, and left out what is background.
    let by_color = select(0.0, clamp(share, shape - SHAPE_MARGIN, shape + SHAPE_MARGIN), is_front);
    // Rounding may take it past one, which the gather refuses.
    let coverage = saturate(mix(shape, by_color, told * antialiased));
    // A mixed colour holds the other surface as well.
    let near_color = select(front, mix(own, front, told), is_front) * coverage;
    let far_color = select(own, back, is_front);
    if (is_front && foreground(own_coc)) {
        for (var c = 0u; c < 4u; c += 1u) { prepared[output_i + c] = near_color[c]; }
        prepared[output_i + 10u] = coverage;
        return;
    }
    for (var c = 0u; c < 4u; c += 1u) {
        prepared[output_i + c] = near_color[c];
        prepared[output_i + 4u + c] = far_color[c];
    }
    prepared[output_i + 9u] = select(own_coc, coc_at(back_at, &inside), is_front);
    prepared[output_i + 10u] = coverage;
}

@compute @workgroup_size(8, 8, 1)
fn initialize(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) { return; }
    let pixel = pixel_index(gid.x, gid.y);
    let i = pixel * SEEDS_PER_PIXEL;
    var near_edge = false;
    // The largest CoC beside the pixel and two pixels away.
    var beside = 0.0;
    var around = 0.0;
    for (var oy = -1; oy <= 1; oy += 1) {
        for (var ox = -1; ox <= 1; ox += 1) {
            if (ox == 0 && oy == 0) { continue; }
            let nx = i32(gid.x) + ox;
            let ny = i32(gid.y) + oy;
            if (nx < 0 || ny < 0 || nx >= i32(params.width) || ny >= i32(params.height)) { continue; }
            let neighbor_coc = coc[u32(ny) * params.width + u32(nx)];
            if (foreground(neighbor_coc)) { near_edge = true; }
            beside = max(beside, neighbor_coc);
            var inside = true;
            around = max(around, coc_at(vec2<i32>(nx + ox, ny + oy), &inside));
        }
    }
    // Edge pixels can contain foreground matte color even when the depth
    // already classifies them as far. Seed the far plate from one pixel into
    // the background so this color is not spread into the defocused halo.
    let pixel_coc = coc[pixel];
    let own = vec2<i32>(gid.xy);
    var seeds_far = !foreground(pixel_coc) && !near_edge;
    if (seeds_far) { seeds_far = edge_mixture(own).coverage <= 0.0; }
    seeds_out[i] = pack_seed(select(vec2<i32>(-1), own, seeds_far));
    // A second nearest-seed field continues what lies in focus or in front of it behind surfaces of a clearly larger
    // CoC. Its seeds are the pixels one pixel away from such a silhouette, and those in exact focus. The silhouette is
    // a step from one pixel to the next: over two pixels the slope of a single surface can be as large.
    let near_seed = !is_hidden_by(pixel_coc, beside) && (pixel_coc == 0.0 || is_hidden_by(beside, around));
    seeds_out[i + NEAR_SEED] = select(NO_NEAR_SEED, NO_SEED, near_seed);
    seeds_out[i + OWN_SEED] = NO_SEED;
}

@compute @workgroup_size(8, 8, 1)
fn jump_flood(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) { return; }
    let out_i = pixel_index(gid.x, gid.y) * SEEDS_PER_PIXEL;
    let own_best = unpack_seed(seeds_in[out_i]);
    var best_x = own_best.x;
    var best_y = own_best.y;
    var best_dist2 = 3.402823e+38;
    if (best_x >= 0) {
        let dx = f32(best_x - i32(gid.x));
        let dy = f32(best_y - i32(gid.y));
        best_dist2 = dx * dx + dy * dy;
    }
    let own_coc = coc[out_i / SEEDS_PER_PIXEL];
    let own_near = seeds_in[out_i + NEAR_SEED];
    var near_best = unpack_seed(own_near);
    var near_best_dist2 = 3.402823e+38;
    if (near_best.x >= 0) {
        let offset = vec2<f32>(near_best - vec2<i32>(gid.xy));
        near_best_dist2 = dot(offset, offset);
    }
    var own_seed = unpack_seed(seeds_in[out_i + OWN_SEED]);
    var own_seed_dist2 = 3.402823e+38;
    if (own_seed.x >= 0) {
        let offset = vec2<f32>(own_seed - vec2<i32>(gid.xy));
        own_seed_dist2 = dot(offset, offset);
    }
    let step = i32(params.jump_step);
    for (var oy = -1; oy <= 1; oy += 1) {
        for (var ox = -1; ox <= 1; ox += 1) {
            if (ox == 0 && oy == 0) { continue; }
            let sx = i32(gid.x) + ox * step;
            let sy = i32(gid.y) + oy * step;
            if (sx < 0 || sy < 0 || sx >= i32(params.width) || sy >= i32(params.height)) { continue; }
            let source_i = (u32(sy) * params.width + u32(sx)) * SEEDS_PER_PIXEL;
            let candidate = unpack_seed(seeds_in[source_i]);
            let candidate_x = candidate.x;
            let candidate_y = candidate.y;
            if (candidate_x >= 0) {
                let dx = f32(candidate_x - i32(gid.x));
                let dy = f32(candidate_y - i32(gid.y));
                let dist2 = dx * dx + dy * dy;
                if (dist2 < best_dist2) {
                    best_dist2 = dist2;
                    best_x = candidate_x;
                    best_y = candidate_y;
                }
            }
            // The neighbour, and the seeds it found, which lie on surfaces of their own.
            let near_word = seeds_in[source_i + NEAR_SEED];
            let own_word = seeds_in[source_i + OWN_SEED];
            if (near_word == NO_NEAR_SEED && own_word == NO_SEED) { continue; }
            let candidates = array<vec2<i32>, 3>(
                select(vec2<i32>(-1), vec2<i32>(sx, sy), (near_word & IS_NEAR_SEED) != 0u), unpack_seed(near_word), unpack_seed(own_word),
            );
            for (var k = 0; k < 3; k += 1) {
                let near_candidate = candidates[k];
                if (near_candidate.x < 0) { continue; }
                let offset = vec2<f32>(near_candidate - vec2<i32>(gid.xy));
                let dist2 = dot(offset, offset);
                if (dist2 >= max(near_best_dist2, own_seed_dist2)) { continue; }
                let candidate_coc = coc[pixel_index(u32(near_candidate.x), u32(near_candidate.y))];
                if (dist2 < near_best_dist2 && continues_behind(candidate_coc, own_coc)) {
                    near_best_dist2 = dist2;
                    near_best = near_candidate;
                }
                if (dist2 < own_seed_dist2 && continues_beside(candidate_coc, own_coc)) {
                    own_seed_dist2 = dist2;
                    own_seed = near_candidate;
                }
            }
        }
    }
    seeds_out[out_i] = pack_seed(vec2<i32>(best_x, best_y));
    seeds_out[out_i + OWN_SEED] = pack_seed(own_seed);
    seeds_out[out_i + NEAR_SEED] = (pack_seed(near_best) & ~IS_NEAR_SEED) | (own_near & IS_NEAR_SEED);
}

// Pixels to either side of a seed at which the CoC is compared. Seeds keep one
// pixel of distance to the foreground, so this reaches past an antialiased edge.
const RAMP_PROBE: f32 = 3.0;
// Curvature of the CoC across a seed, relative to its change, up to which one
// surface passes through the focal plane and from which it is a silhouette. A
// plane has a CoC that is linear in screen space; a step has a ratio near one.
const RAMP_RATIO: f32 = 0.25;
const SILHOUETTE_RATIO: f32 = 0.5;
// Largest change of the CoC between two pixels across a seed, relative to the change across all of them, up to which
// it is one surface, and from which it is a silhouette. A plane makes six equal steps.
const RAMP_STEP: f32 = 0.35;
const SILHOUETTE_STEP: f32 = 0.45;

// One where the surface at `seed` runs on through the focal plane as the
// foreground at `pixel`, zero where `pixel` belongs to a silhouette in front of
// it: the CoC is linear across the seed and extrapolates to the pixel's own, and past the seed it reaches the focal
// plane. Three surfaces at even steps in depth are as linear, but all in front of the focus, or, where the middle one is
// a sliver in focus, with a jump from one pixel to the next.
fn ramp_weight(seed: vec2<i32>, pixel: vec2<i32>) -> f32 {
    let direction = vec2<f32>(pixel - seed);
    let distance = length(direction);
    if (distance < 1.0) { return 0.0; }
    let step = vec2<i32>(round(direction * (RAMP_PROBE / distance)));
    var inside = true;
    let ahead = coc_at(seed + step, &inside);
    let center = coc_at(seed, &inside);
    let behind = coc_at(seed - step, &inside);
    let change = abs(ahead - behind);
    if (!inside || change <= 0.0) { return 0.0; }
    let curvature = abs(ahead - 2.0 * center + behind) / change;
    let pixel_coc = coc[pixel_index(u32(pixel.x), u32(pixel.y))];
    let expected = min(center + (ahead - behind) * (0.5 * distance / length(vec2<f32>(step))), params.max_radius);
    let mismatch = abs(pixel_coc - expected) / max(max(pixel_coc, expected), 1.0);
    var jump = 0.0;
    var previous = behind;
    for (var k = 1.0 - RAMP_PROBE; k <= RAMP_PROBE; k += 1.0) {
        let next = coc_at(seed + vec2<i32>(round(direction * (k / distance))), &inside);
        jump = max(jump, abs(next - previous));
        previous = next;
    }
    let one_surface = 1.0 - smoothstep(RAMP_STEP, SILHOUETTE_STEP, jump / change);
    return one_surface * (1.0 - smoothstep(RAMP_RATIO, SILHOUETTE_RATIO, max(max(curvature, mismatch), behind / change)));
}

// Colour with which a ramp continues as itself at `pixel`: its own, without
// highlights smaller than `radius`. The front layer already carries those;
// repeating them under it would draw a second, smaller bokeh.
fn ramp_color(pixel: vec2<i32>, radius: f32) -> vec4<f32> {
    let reach = max(i32(ceil(radius)), 1);
    var surround = vec4<f32>(0.0);
    for (var oy = -1; oy <= 1; oy += 1) {
        for (var ox = -1; ox <= 1; ox += 1) {
            if (ox != 0 || oy != 0) {
                surround = max(surround, source_at(pixel + vec2<i32>(ox, oy) * reach));
            }
        }
    }
    return min(source_at(pixel), surround);
}

// Continuation colour and CoC for a hidden pixel, or their weighted sums while they are gathered.
struct Continuation { color: vec4<f32>, coc: f32 };

// Directions around a hidden pixel in which the seeds of its neighbours are read.
const BLEND_DIRECTIONS = array<vec2<f32>, 8>(
    vec2<f32>(1.0, 0.0), vec2<f32>(0.7071, 0.7071), vec2<f32>(0.0, 1.0), vec2<f32>(-0.7071, 0.7071),
    vec2<f32>(-1.0, 0.0), vec2<f32>(-0.7071, -0.7071), vec2<f32>(0.0, -1.0), vec2<f32>(0.7071, -0.7071),
);
// Fraction of its reach from which a seed fades out, so the continuation does not end in a line.
const BLEND_FADE_START: f32 = 0.75;
// Smallest weight of a seed within reach, so a pixel whose seeds all lie in the fade keeps a colour.
const BLEND_MIN_WEIGHT: f32 = 1e-4;
// Distance, relative to the nearest seed, at which a seed has faded out of the blend. A surface several times as
// far away as the nearest one is not what the foreground hides; blending it in fully drew its colour as a faint
// band. A shorter reach brought back the hard cells between far and focused seeds.
const BLEND_RELATIVE_REACH: f32 = 3.0;

// Nearest seed of the given `kind` that the jump flood found for `position`: itself where others start from it.
fn seed_at(position: vec2<i32>, kind: u32) -> vec2<i32> {
    let inside = clamp(position, vec2<i32>(0), vec2<i32>(i32(params.width), i32(params.height)) - vec2<i32>(1));
    let i = pixel_index(u32(inside.x), u32(inside.y)) * SEEDS_PER_PIXEL;
    if (kind != FAR_SEED && (seeds_in[i + NEAR_SEED] & IS_NEAR_SEED) != 0u) { return inside; }
    return unpack_seed(seeds_in[i + kind]);
}

// Colour with which `seed` continues over `distance` pixels: its own, without highlights smaller than that. A light
// beside a silhouette is not a wall of light behind it; copied, it drew a glowing fan under a blurred foreground.
fn seed_color(seed: vec2<i32>, near: bool, distance: f32) -> vec4<f32> {
    let color = source_at(seed);
    let seed_coc = coc[pixel_index(u32(seed.x), u32(seed.y))];
    // Closer by where the background around the seed is only a narrow gap.
    for (var reach = distance; reach >= 1.0; reach *= 0.5) {
        // The second highest value, as the highest may be another light.
        var highest = vec4<f32>(0.0);
        var surround = vec4<f32>(0.0);
        var found = 0;
        for (var k = 0; k < 8; k += 1) {
            let position = seed + vec2<i32>(round(BLEND_DIRECTIONS[k] * reach));
            var inside = true;
            let value_coc = coc_at(position, &inside);
            if (inside && (!foreground(value_coc) || (near && !is_hidden_by(seed_coc, value_coc)))) {
                let value = source_at(position);
                surround = max(surround, min(highest, value));
                highest = max(highest, value);
                found += 1;
            }
        }
        if (found >= 2) { return min(color, surround); }
    }
    return color;
}

// Adds `seed` to the sums for `pixel` with an inverse-square weight when it lies within `reach` and not much
// farther than the `nearest` seed distance.
// A near seed continues in the far layer with the blur of its surface.
fn add_continuation_seed(pixel: vec2<i32>, seed: vec2<i32>, near: bool, reach: f32, nearest: f32, sums: ptr<function, Continuation>, weight_sum: ptr<function, f32>) {
    if (seed.x < 0) { return; }
    let seed_coc = coc[pixel_index(u32(seed.x), u32(seed.y))];
    if (near && !is_hidden_by(seed_coc, coc[pixel_index(u32(pixel.x), u32(pixel.y))])) { return; }
    let distance = length(vec2<f32>(seed - pixel));
    if (distance > reach) { return; }
    let fade = max(1.0 - smoothstep(BLEND_FADE_START * reach, reach, distance), BLEND_MIN_WEIGHT);
    let relative = 1.0 - smoothstep(1.0, BLEND_RELATIVE_REACH, distance / nearest);
    let weight = fade * relative / max(distance * distance, 1.0);
    (*sums).color += weight * seed_color(seed, near, distance);
    (*sums).coc += weight * -abs(seed_coc);
    *weight_sum += weight;
}

// Continuation behind a foreground `pixel`, blended from the seeds that it and its neighbours at
// `ring` pixels found, far and, with `use_near`, near. Copying only the nearest seed
// drew its Voronoi cells as hard blocks, sharp where the seed is in focus, under a blurred foreground.
fn blended_continuation(pixel: vec2<i32>, ring: f32, use_near: bool, far_reach: f32, near_reach: f32) -> Continuation {
    var sums = Continuation(vec4<f32>(0.0), 0.0);
    var weight_sum = 0.0;
    for (var k = 0; k <= 8; k += 1) {
        var position = pixel;
        if (k > 0) { position = pixel + vec2<i32>(round(BLEND_DIRECTIONS[k - 1] * ring)); }
        add_continuation_seed(pixel, seed_at(position, FAR_SEED), false, far_reach, ring, &sums, &weight_sum);
        if (use_near) { add_continuation_seed(pixel, seed_at(position, NEAR_SEED), true, near_reach, ring, &sums, &weight_sum); }
    }
    if (weight_sum <= 0.0) { return sums; }
    return Continuation(sums.color / weight_sum, sums.coc / weight_sum);
}

// Splits the far pixel at `pixel` into the surface in front of it and the background beside it, and writes both to its
// layers at `output_i`. Without this the mixed colour spread into a glow of the background's blur radius, and the
// silhouette kept only whole pixels.
fn compose_edge_mixture(pixel: vec2<i32>, output_i: u32) {
    let edge = edge_mixture(pixel);
    if (edge.coverage <= 0.0) { return; }
    let replaced = smoothstep(EDGE_MIN_COVERAGE, EDGE_FULL_COVERAGE, edge.coverage);
    // A blurred surface reaches this pixel with its own disc once that spans the band; until then its share stays here.
    let covered = edge.coverage * (1.0 - smoothstep(1.0, f32(EDGE_BAND), abs(edge.front_coc)));
    // The share gives the colour of the surface. A lower coverage would leave light of the background in it.
    var front = max(source_at(pixel) - edge.back * (1.0 - edge.share), vec4<f32>(0.0)) * (covered / edge.share);
    // The colours match only about, and a layer more opaque than the area it covers rendered with an alpha above one.
    front.w = min(front.w, covered);
    for (var c = 0u; c < 4u; c += 1u) {
        prepared[output_i + c] = front[c];
        prepared[output_i + 4u + c] = mix(prepared[output_i + 4u + c], edge.back[c], replaced);
    }
    prepared[output_i + 9u] = mix(prepared[output_i + 9u], edge.back_coc, replaced);
    prepared[output_i + 10u] = covered;
}

// Colour of the near `pixel`: right beside a more blurred surface its own may still hold that surface, which its smaller
// blur would draw as a line along the silhouette, so it takes that of the seed next to it, but not a light there.
fn clean_near_color(pixel: vec2<i32>) -> vec4<f32> {
    let own = coc[pixel_index(u32(pixel.x), u32(pixel.y))];
    let seed = seed_at(pixel, OWN_SEED);
    let offset = seed - pixel;
    if (seed.x < 0 || dot(offset, offset) > 4 || is_hidden_by(coc[pixel_index(u32(seed.x), u32(seed.y))], own)) { return source_at(pixel); }
    for (var k = 0; k < 8; k += 1) {
        var inside = true;
        if (is_hidden_by(own, coc_at(pixel + vec2<i32>(round(BLEND_DIRECTIONS[k])), &inside))) { return seed_color(seed, true, 2.0); }
    }
    return source_at(pixel);
}

// Share of a near pixel at `pixel` with the CoC `own` that belongs behind the more blurred surface beside `seed`: one
// where the blur of both meets and their CoC is far enough apart.
fn beside_seed(pixel: vec2<i32>, own: f32, seed: vec2<i32>) -> f32 {
    if (seed.x < 0) { return 0.0; }
    let seed_coc = coc[pixel_index(u32(seed.x), u32(seed.y))];
    let same_surface = 1.0 - smoothstep(0.5, 1.0, abs(own - seed_coc) / max(NEAR_STEP, NEAR_STEP_SHARE * max(own, seed_coc)));
    if (same_surface <= 0.0) { return 0.0; }
    var front = 0.0;
    for (var k = 0; k < 8; k += 1) {
        var inside = true;
        front = max(front, coc_at(seed + vec2<i32>(round(BLEND_DIRECTIONS[k] * 2.0)), &inside));
        front = max(front, coc_at(seed + vec2<i32>(round(BLEND_DIRECTIONS[k] * 2.9)), &inside));
    }
    // Not past the largest radius, which is what tiles are padded for.
    let reach = min(front + own, params.max_radius) + 2.5;
    let apart = 1.0 - smoothstep(BLEND_FADE_START * reach, reach, length(vec2<f32>(seed - pixel)));
    return same_surface * apart * smoothstep(1.0, BESIDE_FULL_STEP, (front - own) / max(NEAR_STEP, NEAR_STEP_SHARE * front));
}

// Share of the near `pixel` that belongs behind a more blurred surface beside it. The largest share of several seeds
// around it: one pixel that stays in front among pixels that moved behind has lost the light around it.
fn beside_silhouette(pixel: vec2<i32>) -> f32 {
    let own = coc[pixel_index(u32(pixel.x), u32(pixel.y))];
    if (own <= BESIDE_FROM) { return 0.0; }
    var seed = seed_at(pixel, OWN_SEED);
    var share = beside_seed(pixel, own, seed);
    for (var k = 0; k < 8 && share < 1.0; k += 1) {
        let other = seed_at(pixel + vec2<i32>(round(BLEND_DIRECTIONS[k] * max(BESIDE_PROBE * own, 2.0))), OWN_SEED);
        if (all(other == seed)) { continue; }
        seed = other;
        share = max(share, beside_seed(pixel, own, seed));
    }
    return share * smoothstep(BESIDE_FROM, BESIDE_TO, own);
}

// Fills the layer behind the near `pixel` at `output_i` with what it hides.
fn continue_hidden(pixel: vec2<i32>, output_i: u32) {
    let own = coc[pixel_index(u32(pixel.x), u32(pixel.y))];
    let seed_i = pixel_index(u32(pixel.x), u32(pixel.y)) * SEEDS_PER_PIXEL;
    let far_seed = unpack_seed(seeds_in[seed_i]);
    let near_seed = unpack_seed(seeds_in[seed_i + NEAR_SEED]);
    let sx = far_seed.x;
    let sy = far_seed.y;
    let near_sx = near_seed.x;
    let near_sy = near_seed.y;
    // The defocused far plate continues behind focused occluders as before.
    // The color of a near seed is used only beneath a positive defocused near layer;
    // copying it into focused pixels would spread that silhouette through mips.
    // It must also be nearer than the far plate: preferring it over a closer far
    // surface switches plates at the reach and draws a line there.
    var continuation_x = sx;
    var continuation_y = sy;
    var continuation_is_near = false;
    // Near seeds exclude a one-pixel edge neighborhood; allow that inset
    // and the half-pixel aperture tent when deciding whether to fill the plate.
    let near_reach = params.max_radius + 2.5;
    if (own > NEAR_STEP && near_sx >= 0 && near_sy >= 0) {
        let near_dx = f32(near_sx - pixel.x);
        let near_dy = f32(near_sy - pixel.y);
        let near_dist2 = near_dx * near_dx + near_dy * near_dy;
        let far_dx = f32(sx - pixel.x);
        let far_dy = f32(sy - pixel.y);
        let nearest = sx < 0 || sy < 0 || near_dist2 <= far_dx * far_dx + far_dy * far_dy;
        if (nearest && near_dist2 <= near_reach * near_reach) {
            continuation_x = near_sx;
            continuation_y = near_sy;
            continuation_is_near = true;
        }
    }
    if (continuation_x < 0 || continuation_y < 0) { return; }
    let dx = f32(continuation_x - pixel.x);
    let dy = f32(continuation_y - pixel.y);
    let distance_to_silhouette = max(sqrt(dx * dx + dy * dy) - 1.0, 0.0);
    let continuation_reach = select(params.max_radius, near_reach, continuation_is_near);
    if (dx * dx + dy * dy > continuation_reach * continuation_reach) { return; }
    // A surface that runs through the focal plane hides nothing. Copying its
    // focused row under its own blur draws that row's texture as sharp blocks,
    // so it continues as itself, blurred only as far as the crossing: a wider
    // disc would bleed the foreground into the focused row.
    var ramp = 0.0;
    if (own > 0.5) {
        ramp = ramp_weight(vec2<i32>(continuation_x, continuation_y), pixel);
    }
    let use_near = own > NEAR_STEP && near_sx >= 0;
    let blend = blended_continuation(pixel, max(sqrt(dx * dx + dy * dy), 1.0), use_near, params.max_radius, near_reach);
    // Far seeds lie up to two pixels before the crossing; one of them is already subtracted.
    let ramp_coc = -min(own, max(distance_to_silhouette - 1.0, 0.0));
    var ramp_plate = vec4<f32>(0.0);
    if (ramp > 0.0) { ramp_plate = ramp_color(pixel, -ramp_coc); }
    // The continuation fades out towards its reach rather than ending: seen through a thin, blurred near layer,
    // its end drew a hard line (a step of 0.5 in alpha on the alpha_edges fixture).
    let reach_fade = 1.0 - smoothstep(BLEND_FADE_START * continuation_reach, continuation_reach, sqrt(dx * dx + dy * dy));
    for (var c = 0u; c < 4u; c += 1u) {
        prepared[output_i + 4u + c] = mix(blend.color[c] * reach_fade, ramp_plate[c], ramp);
    }
    prepared[output_i + 9u] = mix(blend.coc, ramp_coc, ramp);
    prepared[output_i + 11u] = 1.0;
}

@compute @workgroup_size(8, 8, 1)
fn compose_layers(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) { return; }
    let pixel = pixel_index(gid.x, gid.y);
    let source_i = pixel * 4u;
    let output_i = pixel * 12u;
    let is_foreground = foreground(coc[pixel]);
    let seed_i = pixel * SEEDS_PER_PIXEL;
    let far_seed = unpack_seed(seeds_in[seed_i]);
    let sx = far_seed.x;
    let sy = far_seed.y;
    var near_edge = false;
    if (is_foreground && sx >= 0 && sy >= 0) {
        let dx = f32(sx - i32(gid.x));
        let dy = f32(sy - i32(gid.y));
        // Far seeds are kept one pixel away from the depth boundary. Reuse
        // the jump-flood result to identify the first foreground edge pixels
        // without another per-pixel neighborhood scan.
        near_edge = dx * dx + dy * dy <= 8.0;
    }
    var near_coverage = 1.0;
    var near_color = source_at(vec2<i32>(gid.xy));
    if (coc[pixel] > NEAR_STEP) { near_color = clean_near_color(vec2<i32>(gid.xy)); }
    // A focus crossing is a continuous depth ramp, so its color differences
    // must not be interpreted as a partially covered object silhouette.
    var focus_crossing = false;
    if (near_edge && abs(coc[pixel]) <= 0.25) {
        if (gid.x > 0u && gid.x + 1u < params.width) {
            focus_crossing = coc[pixel - 1u] * coc[pixel + 1u] < 0.0;
        }
        if (gid.y > 0u && gid.y + 1u < params.height) {
            focus_crossing = focus_crossing || coc[pixel - params.width] * coc[pixel + params.width] < 0.0;
        }
    }
    if (near_edge && !focus_crossing) {
        // The nearest clean far seed points away from the silhouette.
        // Sample one pixel inward for a constant-cost foreground estimate.
        if (sx >= 0 && sy >= 0) {
            let far_pixel = u32(sy) * params.width + u32(sx);
            let far_source_i = far_pixel * 4u;
            let far_color = vec4<f32>(
                source[far_source_i],
                source[far_source_i + 1u],
                source[far_source_i + 2u],
                source[far_source_i + 3u],
            );
            let dx = sx - i32(gid.x);
            let dy = sy - i32(gid.y);
            // Move exactly one pixel toward the foreground. Stepping on
            // both axes for a diagonal seed moved sqrt(2) pixels and could
            // pull a visibly different color across a curved silhouette.
            let horizontal = abs(dx) >= abs(dy);
            let step_x = select(0, select(-1, 1, dx > 0), horizontal);
            let step_y = select(select(-1, 1, dy > 0), 0, horizontal);
            let inner_x = clamp(i32(gid.x) - step_x, 0, i32(params.width) - 1);
            let inner_y = clamp(i32(gid.y) - step_y, 0, i32(params.height) - 1);
            let inner_pixel = u32(inner_y) * params.width + u32(inner_x);
            let edge_coc = coc[pixel];
            let inner_coc = coc[inner_pixel];
            // RGB alone cannot distinguish antialiasing from a legitimate
            // foreground color gradient. Only estimate matte coverage when
            // the edge also has an independent, sharp CoC discontinuity from
            // the interior foreground sample.
            let coc_step = abs(edge_coc - inner_coc);
            let coc_step_threshold = max(1.0, 0.25 * abs(inner_coc));
            if (foreground(inner_coc) && coc_step > coc_step_threshold) {
                let inner_source_i = inner_pixel * 4u;
                let inner_color = vec4<f32>(
                    source[inner_source_i],
                    source[inner_source_i + 1u],
                    source[inner_source_i + 2u],
                    source[inner_source_i + 3u],
                );
                let foreground_delta = inner_color.xyz - far_color.xyz;
                let foreground_length_squared = dot(foreground_delta, foreground_delta);
                if (foreground_length_squared > 1e-6) {
                    let source_delta = vec3<f32>(
                        source[source_i],
                        source[source_i + 1u],
                        source[source_i + 2u],
                    ) - far_color.xyz;
                    let estimated_coverage = clamp(
                        dot(source_delta, foreground_delta) / foreground_length_squared,
                        0.0,
                        1.0,
                    );
                    let residual = source_delta - foreground_delta * estimated_coverage;
                    // Fractional coverage requires a measured color mixture.
                    // An uncertain estimate or a focus crossing stays opaque.
                    if (estimated_coverage < 0.999 && dot(residual, residual) <= foreground_length_squared * 0.02) {
                        near_coverage = estimated_coverage;
                        near_color = inner_color;
                    }
                }
            }
        }
    }
    for (var c = 0u; c < 4u; c += 1u) {
        prepared[output_i + c] = select(0.0, near_color[c] * near_coverage, is_foreground);
        prepared[output_i + 4u + c] = 0.0;
    }
    prepared[output_i + 8u] = select(0.0, coc[pixel], is_foreground);
    prepared[output_i + 9u] = 0.0;
    // Validity records geometric layer support; alpha remains opacity in the
    // premultiplied color and must not shrink the filter's normalization area.
    prepared[output_i + 10u] = select(0.0, near_coverage, is_foreground);
    prepared[output_i + 11u] = 0.0;

    if (!is_foreground) {
        var far_source_i = source_i;
        if (sx >= 0 && sy >= 0) {
            let dx = f32(sx - i32(gid.x));
            let dy = f32(sy - i32(gid.y));
            if (dx * dx + dy * dy <= 4.0) {
                far_source_i = (u32(sy) * params.width + u32(sx)) * 4u;
            }
        }
        for (var c = 0u; c < 4u; c += 1u) { prepared[output_i + 4u + c] = source[far_source_i + c]; }
        prepared[output_i + 9u] = coc[pixel];
        prepared[output_i + 11u] = 1.0;
        compose_edge_mixture(vec2<i32>(gid.xy), output_i);
        if (prepared[output_i + 10u] <= 0.0) { compose_edge_shape(vec2<i32>(gid.xy), output_i); }
        return;
    }
    continue_hidden(vec2<i32>(gid.xy), output_i);
    if (near_coverage >= 1.0) { compose_edge_shape(vec2<i32>(gid.xy), output_i); }
    let behind = beside_silhouette(vec2<i32>(gid.xy));
    if (behind <= 0.0) { return; }
    // Behind, the surface reaches further than where it leaves the front: a disc over the end of one part would
    // otherwise miss light.
    let shown = select(1.0, smoothstep(0.0, 0.5, behind), prepared[output_i + 11u] > 0.0);
    let left = 1.0 - smoothstep(0.5, 1.0, behind);
    for (var c = 0u; c < 4u; c += 1u) {
        prepared[output_i + 4u + c] = mix(prepared[output_i + 4u + c], prepared[output_i + c], shown);
        prepared[output_i + c] *= left;
    }
    prepared[output_i + 9u] = mix(prepared[output_i + 9u], -coc[pixel], shown);
    prepared[output_i + 10u] *= left;
    prepared[output_i + 11u] = 1.0;
}
