// Authored convolution for every Adaptive GPU quality tier.
// One explicit resource contract covers circular and spatial apertures.

struct AdaptiveGatherSettings {
    frame: vec4<u32>,
    tile_origin: vec2<u32>,
    source_opaque: u32,
    first_row: u32,
    samples: vec4<u32>,
    radius: vec4<f32>,
};

struct ConvolveSettings {
    process_region: vec4<i32>,
    full_region: vec4<i32>,
    resolution: vec2<u32>,
    filter_resolution: vec2<u32>,
    center: vec2<f32>,
    flags: u32,
    non_uniform_flags: u32,
    samples: u32,
    pixel_aspect: f32,
    size: f32,
    max_size: f32,
    catseye_amount: f32,
    catseye_gamma: f32,
    catseye_softness: f32,
    astigmatism_amount: f32,
    astigmatism_gamma: f32,
    barndoors_amount: f32,
    barndoors_gamma: f32,
    barndoors_top: f32,
    barndoors_bottom: f32,
    barndoors_left: f32,
    barndoors_right: f32,
    filter_aspect_ratio_normalizer: f32,
    image_elements: u32,
    ring_distance: f32,
    filter_aspect_ratio: f32,
    pixel_aspect_normalizer: f32,
    full_size_scale: f32,
    axial_aberration_amount: f32,
    axial_aberration_type: i32,
    spherical_amount: f32,
    axial_near_scale: vec4<f32>,
    axial_far_scale: vec4<f32>,
    shimmer_axis: vec2<f32>,
    shimmer_amount: f32,
    shimmer_seed: u32,
    shimmer_color: f32,
    shimmer_softness: f32,
    coma_amount: f32,
    catseye_start: f32,
    catseye_slope: f32,
    catseye_edge: f32,
    dirt_amount: f32,
    dirt_size: f32,
    dirt_shift: f32,
    // Already in the pattern.
    shimmer_rainbow: f32,
};

// Stored sums of a tree node. Where it lies is in `topology`, which the near
// and far trees share and which depends on the frame size only; keeping it out
// of the nodes halves what a visit reads and measured 12% to 16% of a plain
// disc frame on Metal.
struct NodeSums {
    weighted_premul: vec4<f32>,
    coc_min: f32,
    coc_max: f32,
    weighted_valid: f32,
    occupied_area: f32,
};

// A node with its place: exclusive preorder end of its subtree, and the half
// size of its block with one flag per leaf child in the top four bits.
struct IntegralNode {
    weighted_premul: vec4<f32>,
    bounds: vec4<u32>,
    subtree_end: u32,
    leaves: u32,
    coc_min: f32,
    coc_max: f32,
    weighted_valid: f32,
    occupied_area: f32,
};

struct LayerSample {
    color: vec4<f32>,
    coc: f32,
    valid: f32,
};

struct IntegralPixel {
    premul: vec4<f32>,
    coc: f32,
    valid: f32,
    occupied: f32,
};

struct LensIntegral {
    premul: vec4<f32>,
    valid: vec4<f32>,
    presence: vec4<f32>,
};

// Far sources whose CoC exceeds `probe` lie partly, and above `behind` wholly,
// behind the destination's own far surface (`far_behind_weight`). `state` is
// FAR_UNOCCLUDED, FAR_HIDDEN or FAR_PARTIAL; a partial occluder is the
// probe-disc model of radius `probe` described at FAR_PROBE_SCALE, with its
// edge softened by `softness` pixels. Of sources behind the CoC `until` it hides
// the part `left`; a deeper occluder hides the others (FAR_DEEPER_SCALE), and
// `again` marks that one.
struct FarOcclusion {
    state: u32,
    probe: f32,
    behind: f32,
    softness: f32,
    normal: vec2<f32>,
    edge: f32,
    one_sided: f32,
    open: f32,
    until: f32,
    left: f32,
    again: bool,
    eclipse: vec2<f32>,
};

// `split_front` holds the front layer's share of the pixels that the local layer shares with it: alpha and weight.
struct LocalIntegral {
    premul: vec4<f32>,
    local_weight: vec4<f32>,
    support_weight: vec4<f32>,
    occupied_support: vec4<f32>,
    split_front: vec2<f32>,
};

struct NodeClass {
    empty_mask: u32,
    accept_mask: u32,
    coefficient: vec4<f32>,
};

struct NonUniformValue {
    opacity: f32,
    offset: vec2<f32>,
};

struct Interval {
    lo: f32,
    hi: f32,
};

@group(0) @binding(0) var<uniform> settings: AdaptiveGatherSettings;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var<storage, read_write> output: array<f32>;
@group(0) @binding(3) var source: texture_2d<f32>;
@group(0) @binding(4) var near_color: texture_2d<f32>;
@group(0) @binding(5) var far_color: texture_2d<f32>;
@group(0) @binding(6) var near_metadata: texture_2d<f32>;
@group(0) @binding(7) var far_metadata: texture_2d<f32>;
@group(0) @binding(8) var<storage, read> tile_classes: array<u32>;
@group(0) @binding(9) var<storage, read> sample_offsets: array<f32>;
@group(0) @binding(10) var<storage, read> near_search_radii: array<f32>;
@group(0) @binding(11) var<uniform> lens: ConvolveSettings;
@group(0) @binding(12) var<storage, read> near_nodes: array<NodeSums>;
@group(0) @binding(13) var<storage, read> far_nodes: array<NodeSums>;
@group(0) @binding(14) var aperture: texture_2d_array<f32>;
@group(0) @binding(15) var<storage, read> topology: array<vec4<u32>>;
// Foreground map of the whole frame, or with LAYERED one of every picture layer in front, or a placeholder without
// ECLIPSED.
@group(0) @binding(19) var near_map: texture_2d_array<f32>;
// Mip chains of the shimmer pattern at the softness of the frame, a layer per size of disc, and its repeating sampler, or placeholders without shimmer.
@group(0) @binding(20) var shimmer_pattern: texture_2d_array<f32>;
@group(0) @binding(21) var shimmer_sampler: sampler;
// Mip chain of the dirt on the front glass, its transmission in red, green and blue and in alpha how much that varies inside the texel, and its mirroring sampler, or placeholders without dirt.
@group(0) @binding(28) var dirt_image: texture_2d<f32>;
@group(0) @binding(29) var dirt_sampler: sampler;

override PLAIN_CIRCLE: bool = false;
override FUSED_CAPPED_CIRCLE: bool = false;
// Pipelines created with LENS_SPECIALIZED carry the flags that switch whole
// lens features as constants, so the paths of disabled features are compiled
// out; that measured 36% to 67% of an Accurate frame on Metal. The other flags,
// and every flag of other pipelines, are read from the uniform.
// The streamed gather binds one source chunk; `circle_tree` walks the whole
// frame and must not serve it.
override STREAMED: bool = false;
override LENS_SPECIALIZED: bool = false;
// Blurred foreground surfaces cut into the bokeh of far sources (`near_eclipse`).
override ECLIPSED: bool = false;
// With ECLIPSED: the near map holds the picture layers in front of this one, on either side of focus, in place of this
// frame's own blurred foreground.
override LAYERED: bool = false;
override LENS_FLAGS: u32 = 0u;
override NON_UNIFORM_FLAGS: u32 = 0u;

const CHANNEL_MASK: u32 = 0x0fu;
const GLOBAL_IS_2D: u32 = 0x01u;
const GLOBAL_SIMPLE_DISC: u32 = 0x02u;
const GLOBAL_USE_NON_UNIFORM: u32 = 0x08u;
const GLOBAL_INVERSE_FOREGROUND: u32 = 0x10u;
const GLOBAL_AXIAL_ABERRATION: u32 = 0x20u;
const GLOBAL_INVERSE_Y: u32 = 0x40u;
const GLOBAL_MONOCHROME_APERTURE: u32 = 0x100u;
const NON_UNIFORM_BARNDOORS: u32 = 0x20u;
const NON_UNIFORM_SPHERICAL: u32 = 0x200u;
const NON_UNIFORM_SHIMMER: u32 = 0x400u;
const NON_UNIFORM_COMA: u32 = 0x800u;
const NON_UNIFORM_CATSEYE_VARIES: u32 = 0x1000u;
const NON_UNIFORM_DIRT: u32 = 0x2000u;
const NON_UNIFORM_POWERS: u32 = 0x4000u;

// Simple disc, inverted foreground, non-uniform effects, axial aberration and monochrome apertures.
const SPECIALIZED_LENS_BITS: u32 = 0x13au;
// Catseye, astigmatism, barndoors, spherical aberration, shimmer and coma enabled, astigmatism turned, a catseye that
// varies, lens dirt, and powers of the catseye or the astigmatism.
const SPECIALIZED_NON_UNIFORM_BITS: u32 = 0x7f31u;
const NON_UNIFORM_ASTIGMATISM_TURNED: u32 = 0x100u;

fn lens_flags() -> u32 {
    if LENS_SPECIALIZED { return (lens.flags & ~SPECIALIZED_LENS_BITS) | LENS_FLAGS; }
    return lens.flags;
}

fn non_uniform_flags() -> u32 {
    if LENS_SPECIALIZED { return (lens.non_uniform_flags & ~SPECIALIZED_NON_UNIFORM_BITS) | NON_UNIFORM_FLAGS; }
    return lens.non_uniform_flags;
}

fn component(value: vec4<f32>, channel: u32) -> f32 {
    if channel == 0u { return value.x; }
    if channel == 1u { return value.y; }
    if channel == 2u { return value.z; }
    return value.w;
}

fn set_component(value: ptr<function, vec4<f32>>, channel: u32, x: f32) {
    if channel == 0u { (*value).x = x; }
    else if channel == 1u { (*value).y = x; }
    else if channel == 2u { (*value).z = x; }
    else { (*value).w = x; }
}

fn add_component(value: ptr<function, vec4<f32>>, channel: u32, x: f32) {
    if channel == 0u { (*value).x += x; }
    else if channel == 1u { (*value).y += x; }
    else if channel == 2u { (*value).z += x; }
    else { (*value).w += x; }
}

// Returns `value` with one channel replaced. Used instead of `set_component` on a struct
// member: naga 30.0.1's SPIR-V writer panics on pointers to struct members passed as call
// arguments.
fn with_component(value: vec4<f32>, channel: u32, x: f32) -> vec4<f32> {
    var updated = value;
    set_component(&updated, channel, x);
    return updated;
}

// Returns `value` with `x` added to one channel; see `with_component` for why this exists.
fn with_added_component(value: vec4<f32>, channel: u32, x: f32) -> vec4<f32> {
    var updated = value;
    add_component(&updated, channel, x);
    return updated;
}

fn channel_mask_vec(mask: u32) -> vec4<f32> {
    return vec4<f32>(
        select(0.0, 1.0, (mask & 1u) != 0u),
        select(0.0, 1.0, (mask & 2u) != 0u),
        select(0.0, 1.0, (mask & 4u) != 0u),
        select(0.0, 1.0, (mask & 8u) != 0u),
    );
}

fn texture_uv(position: vec2<f32>) -> vec2<f32> {
    return position / vec2<f32>(settings.frame.xy);
}

// Coordinates of frame `position` in layer mip `level`. A mip texel is centred
// on the 2^level frame pixels from its corner on, and the last texel of an odd
// side reaches over the leftover row, so the mip spans its texels times 2^level
// pixels, not the frame: frame coordinates drifted up to 12 pixels off at the
// bottom of a 540-row frame's fourth mip.
fn level_uv(position: vec2<f32>, level: f32) -> vec2<f32> {
    let texels = vec2<f32>(textureDimensions(near_color, u32(level)));
    return position / (texels * exp2(level));
}

// Whether a sample position lies on a frame pixel. The whole pixel area
// counts: the clamping sampler returns the border pixel itself in its outer
// half, and dropping that half lost up to 13% of a blurred border strip.
fn inside_frame(position: vec2<f32>) -> bool {
    return all(position >= vec2<f32>(0.0)) && all(position < vec2<f32>(settings.frame.xy));
}

fn sample_layer(position: vec2<f32>, sample_radius: f32, sample_count: u32, near: bool) -> LayerSample {
    if !inside_frame(position) {
        return LayerSample(vec4<f32>(0.0), 0.0, 0.0);
    }
    let uv = texture_uv(position);
    let samples_per_axis = select(1.0, select(8.0, 16.0, sample_count >= 256u), sample_count >= 64u);
    let footprint = max(sample_radius / samples_per_axis, 1.0);
    let lod = clamp(log2(footprint), 0.0, settings.radius.y);
    let lower_lod = floor(lod);
    let upper_lod = min(ceil(lod), settings.radius.y);
    let lod_fraction = select(0.0, fract(lod), upper_lod > lower_lod);
    var base_meta: vec4<f32>;
    if near { base_meta = textureSampleLevel(near_metadata, linear_sampler, uv, 0.0); }
    else { base_meta = textureSampleLevel(far_metadata, linear_sampler, uv, 0.0); }
    if lower_lod == 0.0 && lod_fraction == 0.0 && clamp(base_meta.y, 0.0, 1.0) <= 0.0 {
        return LayerSample(vec4<f32>(0.0), 0.0, 0.0);
    }
    let lower_uv = level_uv(position, lower_lod);
    let upper_uv = level_uv(position, upper_lod);
    var lower_color: vec4<f32>;
    var upper_color: vec4<f32>;
    var lower_meta: vec4<f32>;
    var upper_meta: vec4<f32>;
    if near {
        lower_color = textureSampleLevel(near_color, linear_sampler, lower_uv, lower_lod);
        upper_color = textureSampleLevel(near_color, linear_sampler, upper_uv, upper_lod);
        lower_meta = textureSampleLevel(near_metadata, linear_sampler, lower_uv, lower_lod);
        upper_meta = textureSampleLevel(near_metadata, linear_sampler, upper_uv, upper_lod);
    } else {
        lower_color = textureSampleLevel(far_color, linear_sampler, lower_uv, lower_lod);
        upper_color = textureSampleLevel(far_color, linear_sampler, upper_uv, upper_lod);
        lower_meta = textureSampleLevel(far_metadata, linear_sampler, lower_uv, lower_lod);
        upper_meta = textureSampleLevel(far_metadata, linear_sampler, upper_uv, upper_lod);
    }
    let color_value = mix(lower_color, upper_color, lod_fraction);
    let metadata_value = mix(lower_meta, upper_meta, lod_fraction);
    let valid = clamp(metadata_value.y, 0.0, 1.0);
    if valid <= 0.0 { return LayerSample(vec4<f32>(0.0), 0.0, 0.0); }
    var coc = metadata_value.x / valid;
    // Between pixels of a layer the brightest one sets the blur (`layer_light` in the pyramid shader).
    if metadata_value.w > 0.0 { coc = metadata_value.z / metadata_value.w; }
    return LayerSample(color_value / valid, coc, valid);
}

// Radius of each channel of a disc of signed `coc` under axial aberration. The CPU derives the channel scales of
// each CoC sign once (`ConvolveSettings::axial_radii`): choosing the offsets here for every source cost a fifth of
// a unified frame with axial aberration.
fn axial_radii(coc: f32) -> vec4<f32> {
    if PLAIN_CIRCLE || (lens_flags() & GLOBAL_AXIAL_ABERRATION) == 0u {
        return vec4<f32>(coc);
    }
    return coc * select(lens.axial_near_scale, lens.axial_far_scale, coc < 0.0);
}

fn axial_scale(coc_sign: f32, channel: u32) -> f32 {
    return component(axial_radii(coc_sign), channel) / coc_sign;
}

// Value of the barndoor edge function at which the cut lies.
const BARNDOOR_EDGE: f32 = 1.0e-5;

fn signed_pow(value: f32, exponent: f32) -> f32 {
    return sign(value) * pow(abs(value), exponent);
}

// Smallest squared length whose power is taken: the direction of a shorter position is lost.
const RADIAL_POWER_FLOOR: f32 = 1.0e-20;

// Whether a Gamma other than one, or Screen Relative, raises positions in the frame to a power.
fn has_powers() -> bool { return (non_uniform_flags() & NON_UNIFORM_POWERS) != 0u; }

// `position` from the lens centre with its length raised to `exponent`. The direction stays, so an effect grows faster or
// slower towards the edge and still points at the centre.
fn radial_pow(position: vec2<f32>, exponent: f32) -> vec2<f32> {
    return position * pow(max(dot(position, position), RADIAL_POWER_FLOOR), 0.5 * (exponent - 1.0));
}

// Scale from pixel offsets to the round lens space of the bokeh. The CoC is
// scaled by the pixel aspect on the host, and the bokeh squeezed back along
// the wide axis, so it looks round at that pixel aspect. The footprint stays
// inside the disc of the CoC, which keeps every search radius conservative.
// Plain circles have a pixel aspect of one: the host does not select them
// otherwise.
fn pixel_aspect_scale() -> vec2<f32> {
    if PLAIN_CIRCLE { return vec2<f32>(1.0); }
    return vec2<f32>(
        select(1.0, lens.pixel_aspect, lens.pixel_aspect > 1.0),
        select(1.0, lens.pixel_aspect_normalizer, lens.pixel_aspect < 1.0),
    );
}

fn non_uniform(position: vec2<u32>, distance: vec2<f32>, coc: f32) -> NonUniformValue {
    if !has_coma() { return non_uniform_parts(position, distance, distance, coc, true); }
    var pupil = vec3<f32>(distance, 1.0);
    if !coma_splits_channels() || cuts_pupil() { pupil = coma_at(position, distance, distance, coc); }
    var result = non_uniform_parts(position, distance, pupil.xy, coc, true);
    // With axial aberration every channel has its own (`channel_warp`).
    if !coma_splits_channels() {
        if has_astigmatism() { pupil = coma_at(position, distance, distance + result.offset, coc); }
        result.offset = pupil.xy - distance;
        result.opacity *= pupil.z;
    }
    return result;
}

// Pixels from the lens centre to the edge of the screen per axis.
fn screen_normalizer() -> vec2<f32> {
    return vec2<f32>(
        select(lens.center.x, f32(lens.resolution.x) * 0.5, lens.center.x == 0.0),
        select(lens.center.y, f32(lens.resolution.y) * 0.5, lens.center.y == 0.0),
    );
}

// -1 where the screen position runs against the pixel rows, else 1.
fn screen_inverse_y() -> f32 {
    return select(1.0, -1.0, (lens_flags() & GLOBAL_INVERSE_Y) != 0u);
}

// Screen position of the lens effects of the pixel at the aspect-corrected
// `distance` from `position`.
fn lens_screen(position: vec2<u32>, distance: vec2<f32>) -> vec2<f32> {
    let real_position = vec2<f32>(lens.full_region.xy) + vec2<f32>(position);
    return (real_position + distance - lens.center) / screen_normalizer() * screen_inverse_y();
}

// Whether the lens effects include barndoors.
fn has_barndoors() -> bool {
    return !PLAIN_CIRCLE && (lens_flags() & GLOBAL_USE_NON_UNIFORM) != 0u && (non_uniform_flags() & NON_UNIFORM_BARNDOORS) != 0u;
}

// The barndoor cut of the pixel at `distance` from `position` per axis: the
// pixel is open where both are above `BARNDOOR_EDGE`. Each axis depends on
// that axis of the distance only. `slope` is its change per pixel of distance.
struct BarndoorCut {
    edge: vec2<f32>,
    slope: vec2<f32>,
};

// `pupil` is the distance at which the pupil shows the pixel: `distance` but for coma.
fn barndoor_cut(position: vec2<u32>, distance: vec2<f32>, pupil: vec2<f32>, coc: f32) -> BarndoorCut {
    let flags = non_uniform_flags();
    let corrected_distance = distance * pixel_aspect_scale();
    let screen = lens_screen(position, corrected_distance);
    let kernel = pupil * pixel_aspect_scale() / coc * 2.0;
    var multiplier = vec2<f32>(lens.barndoors_amount);
    multiplier *= clamp(abs(coc) * 0.2, 0.0, 1.0);
    multiplier.x *= select(lens.barndoors_left, lens.barndoors_right, screen.x < 0.0) * 0.02;
    multiplier.y *= select(lens.barndoors_bottom, lens.barndoors_top, screen.y < 0.0) * 0.02;
    let screen_gamma = vec2<f32>(
        signed_pow(screen.x, 1.0 / lens.barndoors_gamma),
        signed_pow(screen.y, 1.0 / lens.barndoors_gamma),
    );
    var inverse = select(-1.0, 1.0, (flags & 0x40u) != 0u);
    if coc > 0.0 && (flags & 0x80u) != 0u { inverse = -inverse; }
    let positive = select(vec2<f32>(-1.0), vec2<f32>(1.0), screen >= vec2<f32>(0.0));
    let offset = inverse * kernel + (multiplier - 0.5) * positive;
    // The powered screen position changes by the power over the position per pixel.
    let reciprocal = sign(screen) / max(abs(screen), vec2<f32>(1.0e-20));
    let screen_slope = screen_gamma * reciprocal * screen_inverse_y() / (lens.barndoors_gamma * screen_normalizer());
    return BarndoorCut(
        vec2<f32>(1.0) - offset * screen_gamma,
        -(inverse * 2.0 / coc) * screen_gamma - offset * screen_slope,
    );
}

// Destination that `barndoor_middle` was found for: whether the barndoors leave
// the middle of its discs open. That is the same for the discs of every edge
// node, whose CoC is beyond the one at which the barndoors reach their amount.
var<private> barndoor_middle_position: vec2<u32> = vec2<u32>(0xffffffffu);
var<private> barndoor_middle: bool;

// Whether the barndoors leave the middle of a disc of `coc` at `position` open.
fn barndoors_open_middle(position: vec2<u32>, coc: f32) -> bool {
    if any(position != barndoor_middle_position) {
        barndoor_middle_position = position;
        barndoor_middle = all(barndoor_cut(position, vec2<f32>(0.0), vec2<f32>(0.0), coc).edge > vec2<f32>(BARNDOOR_EDGE));
    }
    return barndoor_middle;
}

// Shares of the pixels of the four blocks of `edge_blocks` that the barndoors
// leave open, as the pixels themselves would be, for a node of `side` pixels
// whose middle lies at `middle` from `position`. The open pixels of a block are
// the product of its open columns and rows. They are counted for the whole node
// where the cut crosses its threshold, and the count is checked at the pixels
// on either side of the crossing: along a straight cut every node would
// otherwise miscount alike. Negative where the barndoors close the middle of
// the disc: what remains open is a sliver along its rim, where the blocks weigh
// the few open pixels poorly.
fn barndoor_blocks(position: vec2<u32>, middle: vec2<f32>, coc: f32, side: f32) -> vec4<f32> {
    if !barndoors_open_middle(position, coc) { return vec4<f32>(-1.0); }
    let cut = barndoor_cut(position, middle, middle, coc);
    // Columns and rows are counted from the open side, at `first` pixels from the middle.
    let toward = select(vec2<f32>(-1.0), vec2<f32>(1.0), cut.slope > vec2<f32>(0.0));
    let first = 0.5 * (side - 1.0);
    let reach = first + (cut.edge - vec2<f32>(BARNDOOR_EDGE)) / max(abs(cut.slope), vec2<f32>(1.0e-20));
    var open = clamp(ceil(reach), vec2<f32>(0.0), vec2<f32>(side));
    if any((reach > vec2<f32>(-1.0)) & (reach < vec2<f32>(side + 1.0))) {
        let inside = middle + toward * (first - open);
        let next = barndoor_cut(position, inside, inside, coc).edge;
        let last = barndoor_cut(position, inside + toward, inside + toward, coc).edge;
        open += select(vec2<f32>(0.0), vec2<f32>(1.0), (open < vec2<f32>(side)) & (next > vec2<f32>(BARNDOOR_EDGE)))
            - select(vec2<f32>(0.0), vec2<f32>(1.0), (open > vec2<f32>(0.0)) & (last <= vec2<f32>(BARNDOOR_EDGE)));
    }
    let half = 0.5 * side;
    let near = min(open, vec2<f32>(half));
    let far = max(open - half, vec2<f32>(0.0));
    // The block on the open side of each axis holds the first columns or rows.
    let upper = select(far, near, toward > vec2<f32>(0.0));
    let lower = select(near, far, toward > vec2<f32>(0.0));
    return vec4<f32>(lower.x * upper.y, upper.x * upper.y, upper.x * lower.y, lower.x * lower.y) / (half * half);
}

// `non_uniform`, with the barndoors only when `barndoors`: blocks weigh them
// with `barndoor_blocks`.
// Lowest and highest `numerator` (low, high) divided by the length of a vector in the box `vector`, at most `limit`
// in size: the box of a quotient that cannot exceed `limit` where the length nears zero.
fn divide_by_length_box(numerator: vec2<f32>, vector: vec4<f32>, limit: f32) -> vec2<f32> {
    let lengths = sqrt(squared_box_range(vector));
    let low = select(numerator.x / lengths.x, numerator.x / lengths.y, numerator.x >= 0.0);
    let high = select(numerator.y / lengths.y, numerator.y / lengths.x, numerator.y >= 0.0);
    return clamp(vec2<f32>(low, high), vec2<f32>(-limit), vec2<f32>(limit));
}

// Whether the astigmatism squeezes along the radial axis instead of the tangential one. A negative amount warps as the
// positive one conjugated by a quarter turn (`astigmatic_warp`). Negating the warp instead stretched the disc, without
// bound towards the frame edge: past the max radius at -0.25, folded at -1.25.
// An astigmatic lens focuses radial and tangential detail at different distances, so with the inverted foreground a
// source in `front` of the focus takes the other direction than one behind it.
fn astigmatism_turned(front: bool) -> bool {
    let turned = (non_uniform_flags() & NON_UNIFORM_ASTIGMATISM_TURNED) != 0u;
    return turned != (front && (lens_flags() & GLOBAL_INVERSE_FOREGROUND) != 0u);
}

fn has_astigmatism() -> bool {
    return !PLAIN_CIRCLE && (non_uniform_flags() & 0x10u) != 0u && (lens_flags() & GLOBAL_USE_NON_UNIFORM) != 0u;
}

// Whether axial aberration puts channels of one source on different sides of the focus, whose astigmatism then takes
// different directions. A channel scale below zero means the other side than the CoC's.
fn astigmatism_splits_channels() -> bool {
    if !has_astigmatism() { return false; }
    let bits = GLOBAL_AXIAL_ABERRATION | GLOBAL_INVERSE_FOREGROUND;
    return (lens_flags() & bits) == bits && any(min(lens.axial_near_scale, lens.axial_far_scale) < vec4<f32>(0.0));
}

// Share of a source's distance by which the astigmatic warp moves it per unit of amount: `0.4` times the kernel's `2`.
const ASTIGMATIC_WARP: f32 = 0.8;
// Smallest share of a source's distance the warp may leave before `astigmatic_reach` gives up.
const MIN_ASTIGMATIC_SQUEEZE: f32 = 0.1;

// `ConvolveSettings::astigmatic_reach`: how many times its CoC a source in the frame rectangle from `low` to `high`
// can reach through the astigmatic warp, or the largest float where the warp may fold distant sources in.
fn astigmatic_reach(low: vec2<f32>, high: vec2<f32>) -> f32 {
    if lens.pixel_aspect != 1.0 { return 3.402823e38; }
    let screen = max(abs(low - lens.center), abs(high - lens.center)) / screen_normalizer();
    let squeeze = 1.0 - ASTIGMATIC_WARP * abs(lens.astigmatism_amount) * pow(length(screen), 1.0 / lens.astigmatism_gamma);
    return select(1.0 / squeeze, 3.402823e38, squeeze < MIN_ASTIGMATIC_SQUEEZE);
}

// Offset the astigmatism adds to the distance of a source at `distance` from `position`, in `front` of the focus or
// behind it. It does not depend on the size of the CoC, so a caller weighing one source at several radii takes it once.
fn astigmatic_offset(position: vec2<u32>, distance: vec2<f32>, front: bool) -> vec2<f32> {
    let real_position = vec2<f32>(lens.full_region.xy) + vec2<f32>(position);
    let corrected_distance = distance * pixel_aspect_scale();
    let screen = lens_screen(position, corrected_distance);
    if all(real_position - screen == vec2<f32>(0.0)) { return vec2<f32>(0.0); }
    let from_centre = real_position + corrected_distance - lens.center;
    let warp = corrected_distance * (ASTIGMATIC_WARP * abs(lens.astigmatism_amount));
    var powered = from_centre / screen_normalizer();
    if has_powers() { powered = radial_pow(powered, 1.0 / lens.astigmatism_gamma); }
    let inverse_length = select(inverseSqrt(dot(from_centre, from_centre)), 0.0, all(from_centre == vec2<f32>(0.0)));
    return astigmatic_warp(from_centre * inverse_length, warp, powered, astigmatism_turned(front));
}

// Offset of a sample at the warp `warp` of a source in direction `direction` from the lens centre whose screen powers,
// (`radial_pow`) are `powered`. The warp squeezes along one axis only: the radial one when `turned`
// (`astigmatism_turned`), else the tangential one, the positive amount's form behind the focus. Legacy rotated by the
// direction of the destination instead, which changed across a disc near the centre: discs there took a pinwheel shading, a seam along
// the centre row and a different bright centre pixel.
fn astigmatic_warp(direction: vec2<f32>, warp: vec2<f32>, powered: vec2<f32>, turned: bool) -> vec2<f32> {
    if turned { return dot(direction, warp) * powered; }
    return dot(direction, vec2<f32>(-warp.y, warp.x)) * vec2<f32>(powered.y, -powered.x);
}

// Coma (`coma.rs` repeats this maths and explains it).
const COMA_MAX: f32 = 0.1;
const COMA_FADE_FROM: f32 = 4.0;
const COMA_FADE_TO: f32 = 16.0;
// Largest error of weighing a node by its middle brightness that the node's own colour variation can cause, relative to
// the weight, largest range of the brightness over it, relative to that in the middle, and largest difference in fade over its
// radii.
const COMA_NODE_TOLERANCE: f32 = 0.016;
const COMA_NODE_RANGE: f32 = 0.12;
const COMA_FADE_RANGE: f32 = 0.02;
// Largest range in pixels of the radii of four pixels that share a ray.
const COMA_QUAD_RADIUS_RANGE: f32 = 0.1;
// Bounds of what the map does to a length: pixels per pixel of the pupil at most, and the other way round.
const COMA_STRETCH: f32 = 1.7;
const COMA_SQUEEZE: f32 = 2.5;
// `COMA_SQUEEZE` beyond the rim, where the position goes on in a straight line that depends on the direction.
const COMA_SQUEEZE_BEYOND: f32 = 7.0;
// Error of the solved pupil position as a share of the radius, with some reserve.
const COMA_SOLVE_ERROR: f32 = 1.0e-4;

fn has_coma() -> bool { return !PLAIN_CIRCLE && (non_uniform_flags() & NON_UNIFORM_COMA) != 0u; }

// Whether axial aberration gives each channel a disc, and so a coma, of its own size.
fn coma_splits_channels() -> bool { return has_coma() && (lens_flags() & GLOBAL_AXIAL_ABERRATION) != 0u; }

// How much of its coma a disc of `radius` shows.
fn coma_fade(radius: f32) -> f32 {
    return smoothstep(COMA_FADE_FROM, COMA_FADE_TO, abs(radius) * lens.full_size_scale);
}

// Half the diagonal of the frame in pixels of the round lens space.
fn coma_half_diagonal() -> f32 {
    return max(0.5 * length(vec2<f32>(lens.resolution) * pixel_aspect_scale()), 1.0);
}

// Coma of the source at `distance` from `position` for a disc without fade: its length is the strength, and it points to
// the tail of the disc. Every pixel of a disc finds the same one, as it depends on the source alone.
fn coma_vector(position: vec2<u32>, distance: vec2<f32>) -> vec2<f32> {
    let real = vec2<f32>(lens.full_region.xy) + vec2<f32>(position) + distance;
    let height = (real - lens.center) * pixel_aspect_scale() / coma_half_diagonal();
    return COMA_MAX * lens.coma_amount * height / max(length(height), 1.0);
}

// The map of the rays of one disc around one of its points, all as shares of the radius.
struct ComaRay {
    // Point of the disc: the offset it was asked for, or the rim before it.
    landing: vec2<f32>,
    // Pupil position of the ray that lands there.
    pupil: vec2<f32>,
    // Change of that position with the landing point: the entries xx, yy and xy of a symmetric matrix.
    slope: vec3<f32>,
    // Brightness there, and its relative change with the landing point.
    brightness: f32,
    change: vec2<f32>,
};

// `matrix`, given by its entries xx, yy and xy, times `value`.
fn times_symmetric(matrix: vec3<f32>, value: vec2<f32>) -> vec2<f32> { return matrix.xy * value + matrix.z * value.yx; }

// Change of the pupil position with the landing point, for `ComaRay`, at `pupil`, and the brightness there.
fn coma_slope(pupil: vec2<f32>, coma: vec2<f32>) -> vec4<f32> {
    let diagonal = vec2<f32>(1.0 - 2.0 * dot(coma, pupil)) - 4.0 * pupil * coma;
    let across = -2.0 * (pupil.x * coma.y + pupil.y * coma.x);
    let brightness = 1.0 / (diagonal.x * diagonal.y - across * across);
    return vec4<f32>(diagonal.yx * brightness, -across * brightness, brightness);
}

// Better guess for the pupil position that lands at `landing` than `pupil`.
fn coma_round(landing: vec2<f32>, pupil: vec2<f32>, coma: vec2<f32>) -> vec2<f32> {
    return landing + 2.0 * dot(coma, pupil) * pupil + (dot(pupil, pupil) - 1.0) * coma;
}

fn coma_ray(offset: vec2<f32>, coma: vec2<f32>) -> ComaRay {
    let reach = length(offset);
    let direction = offset / max(reach, 1.0e-12);
    let rim = 1.0 - 2.0 * dot(coma, direction);
    let landing = select(offset, direction * rim, reach > rim);
    let first = coma_round(landing, landing, coma);
    let second = coma_round(landing, first, coma);
    let pupil = second - times_symmetric(coma_slope(second, coma).xyz, second - coma_round(landing, second, coma));
    let slope = coma_slope(pupil, coma);
    let change = 8.0 * slope.w * ((1.0 - 4.0 * dot(coma, pupil)) * coma + dot(coma, coma) * pupil);
    return ComaRay(landing, pupil, slope.xyz, slope.w, times_symmetric(slope.xyz, change));
}

// Pupil position (x, y) of the pixel at the `offset` of a source, as a share of its radius, and the brightness there.
// Beyond the rim the position goes on in a straight line, so that the soft edge never meets the fold of the map.
fn coma_warp(offset: vec2<f32>, coma: vec2<f32>) -> vec3<f32> {
    let ray = coma_ray(offset, coma);
    return vec3<f32>(ray.pupil + times_symmetric(ray.slope, offset - ray.landing), ray.brightness);
}

// Distance (x, y) at which the pupil of a disc of `radius` shows the source at `distance` from `position`, which the
// astigmatism moved to `warped`, and the brightness there.
fn coma_at(position: vec2<u32>, distance: vec2<f32>, warped: vec2<f32>, radius: f32) -> vec3<f32> {
    let fade = coma_fade(radius);
    if fade <= 0.0 { return vec3<f32>(warped, 1.0); }
    let scale = pixel_aspect_scale();
    let support = max(abs(radius), 0.5);
    let pupil = coma_warp(warped * scale / support, coma_vector(position, distance) * fade);
    return vec3<f32>(pupil.xy * support / scale, pupil.z);
}

// `coma_at` for the four pixels of `quad`, whose astigmatism moved them to `x` and `y`, for the signed `radius` of each.
// Neighbours are alike: one ray and its slopes serve all four, with an error of a fiftieth of a pixel. Blocks of
// pixels and pixels of different radii have a ray each.
fn quad_coma(position: vec2<u32>, quad: LeafQuad, x: vec4<f32>, y: vec4<f32>, radius: vec4<f32>) -> QuadLens {
    var result = QuadLens(x, y, vec4<f32>(1.0), mat2x4<f32>());
    let sizes = abs(radius);
    let largest = max(max(sizes.x, sizes.y), max(sizes.z, sizes.w));
    let smallest = min(min(sizes.x, sizes.y), min(sizes.z, sizes.w));
    let fade = coma_fade(largest);
    if fade <= 0.0 { return result; }
    if quad.dx.y - quad.dx.x != 1.0 || largest - smallest > COMA_QUAD_RADIUS_RANGE {
        for (var pixel = 0u; pixel < 4u; pixel++) {
            let warped = coma_at(position, vec2<f32>(quad.dx[pixel], quad.dy[pixel]), vec2<f32>(x[pixel], y[pixel]), radius[pixel]);
            result.x[pixel] = warped.x;
            result.y[pixel] = warped.y;
            result.opacity[pixel] = warped.z;
        }
        return result;
    }
    let scale = pixel_aspect_scale();
    let across = x * scale.x / sizes;
    let down = y * scale.y / sizes;
    let middle = vec2<f32>(quad.dx.x + 0.5, quad.dy.z + 0.5);
    let ray = coma_ray(0.25 * vec2<f32>(dot(across, vec4<f32>(1.0)), dot(down, vec4<f32>(1.0))), coma_vector(position, middle) * fade);
    let u = across - ray.landing.x;
    let v = down - ray.landing.y;
    result.x = (ray.pupil.x + ray.slope.x * u + ray.slope.z * v) * sizes / scale.x;
    result.y = (ray.pupil.y + ray.slope.y * v + ray.slope.z * u) * sizes / scale.y;
    result.opacity = ray.brightness * max(vec4<f32>(1.0) + ray.change.x * u + ray.change.y * v, vec4<f32>(0.0));
    return result;
}

// Spherical aberration (`spherical.rs` repeats this maths): the brightness of a disc at the share `u` of its radius
// relative to its mean of one, from the coefficient `k`. `k` fades in with the radius in full-size pixels, since the
// rim of the profile is too thin for the pixels of a small disc.
const SPHERICAL_K_MAX: f32 = 0.15;
const SPHERICAL_FADE_FROM: f32 = 2.0;
const SPHERICAL_FADE_TO: f32 = 8.0;
// Fits the start of the pupil radius: the profile is then within 0.07 % after one step, and within 0.01 % up to an
// amount of 0.75.
const SPHERICAL_START_FIT: f32 = 14.32;
// Largest error of weighing a node by its mean profile that the node's own colour variation can cause, relative to
// the weight; ARCHITECTURE.md has the measured error.
const SPHERICAL_NODE_TOLERANCE: f32 = 0.001;
// Largest second-order term of the mean profile over a node, relative to it.
const SPHERICAL_CURVATURE_LIMIT: f32 = 0.01;
// Largest change of the profile over a block of a disc edge, relative to it; steeper blocks descend to their pixels.
const SPHERICAL_EDGE_SLOPE: f32 = 0.3;

fn has_spherical() -> bool { return !PLAIN_CIRCLE && (non_uniform_flags() & NON_UNIFORM_SPHERICAL) != 0u; }

// How much of its pattern a disc of `radius` shows, for spherical aberration and shimmer.
fn pattern_fade(radius: f32) -> f32 {
    return smoothstep(SPHERICAL_FADE_FROM, SPHERICAL_FADE_TO, abs(radius) * lens.full_size_scale);
}

fn spherical_k(radius: f32) -> f32 {
    return SPHERICAL_K_MAX * lens.spherical_amount * select(-1.0, 1.0, radius > 0.0) * pattern_fade(radius);
}

// The pupil radius that lands at the share `t` (0 to 1) of the disc radius, from one Halley step. The start is exact at
// the centre and at the rim. Every weight solves this, so a step more costs a tenth of the frame.
fn spherical_pupil_radius(t: f32, k: f32) -> f32 {
    let target_radius = t * (1.0 + 2.0 * k);
    let t2 = t * t;
    let rho = target_radius / (1.0 + 2.0 * k * t2 * (1.0 + SPHERICAL_START_FIT * k * (1.0 - t2)));
    let excess = rho * (1.0 + 2.0 * k * rho * rho) - target_radius;
    let slope = 1.0 + 6.0 * k * rho * rho;
    return rho - excess * slope / (slope * slope - 6.0 * k * rho * excess);
}

fn spherical_profile(u: f32, k: f32) -> f32 {
    if k == 0.0 { return 1.0; }
    let rho = spherical_pupil_radius(clamp(u, 0.0, 1.0), k);
    let rho2 = rho * rho;
    return (1.0 + 2.0 * k) * (1.0 + 2.0 * k) / ((1.0 + 2.0 * k * rho2) * (1.0 + 6.0 * k * rho2));
}

// The share of the radius at which the pixel weighs the profile: its centre `u`, or, where the pixel reaches past the
// rim, the middle of the part inside, since the rim is steeper than a pixel can show. `half` is half a pixel as a
// share of the radius.
fn spherical_pixel_share(u: f32, half: f32) -> f32 {
    return select(u, 0.5 * (u + 1.0 - half), u > 1.0 - half);
}

// Profile weight of a disc of signed `radius` at the distance `reach` from its centre in pixels.
fn spherical_weight(reach: f32, radius: f32) -> f32 {
    // Beyond the soft edge the disc has no weight, whatever the profile.
    let support = max(abs(radius), 0.5);
    if !has_spherical() || reach >= support + 0.5 { return 1.0; }
    return spherical_profile(spherical_pixel_share(reach / support, 0.5 / support), spherical_k(radius));
}

fn spherical_weights(reach: vec4<f32>, radius: vec4<f32>) -> vec4<f32> {
    if !has_spherical() { return vec4<f32>(1.0); }
    return vec4<f32>(
        spherical_weight(reach.x, radius.x), spherical_weight(reach.y, radius.y),
        spherical_weight(reach.z, radius.z), spherical_weight(reach.w, radius.w),
    );
}

// Shimmer (`shimmer.rs` repeats this maths and explains it): a repeating pattern in frame space, read for every source
// at `SHIMMER_MAGNIFICATION` times its offset, so that each disc shows its own patch.
const SHIMMER_MAGNIFICATION: f32 = 2.0;
// Radius in texels of the discs that the first layer of the pattern is for; every further layer doubles it.
const SHIMMER_FIRST_RADIUS: f32 = 16.0;
// Share of each colour in the brightness of light, and what a red and a blue tint of one add to the channels: green takes
// it back, so that the brightness, which alpha follows, stays.
const SHIMMER_LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);
const SHIMMER_TINT: mat2x4<f32> = mat2x4<f32>(
    vec4<f32>(1.0, -SHIMMER_LUMA.x / SHIMMER_LUMA.y, 0.0, 0.0),
    vec4<f32>(0.0, -SHIMMER_LUMA.z / SHIMMER_LUMA.y, 1.0, 0.0),
);
const SHIMMER_SEED_STEPS: vec2<u32> = vec2<u32>(0x9e3779b1u, 0x85ebca77u);
// Largest error of weighing a node by its mean pattern that the node's own colour variation can cause, relative to the
// weight, widest node in texels, as the filtered pattern is wider than a node and rounder than a band, and largest
// difference in fade over the node's radii; ARCHITECTURE.md has the measured errors.
const SHIMMER_NODE_TOLERANCE: f32 = 0.01;
const SHIMMER_NODE_SIDE: f32 = 16.0;
const SHIMMER_FADE_RANGE: f32 = 0.02;

fn has_shimmer() -> bool { return !PLAIN_CIRCLE && (non_uniform_flags() & NON_UNIFORM_SHIMMER) != 0u; }

// Standard deviation of a channel of the pattern inside a box of `side` texels, at most: a fit to each look of the tile.
fn shimmer_deviation(side: f32) -> f32 {
    return mix(min(0.045 * side, 0.5), min(0.006 * side, 0.4), lens.shimmer_softness);
}

// Shimmer weights per channel of a source at `distance` from `position` for its signed `coc`, averaged over a square of
// `side` source pixels.
fn shimmer_weight(position: vec2<u32>, distance: vec2<f32>, coc: f32, side: f32) -> vec4<f32> {
    if !has_shimmer() { return vec4<f32>(1.0); }
    let parts = shimmer_parts(position, distance, coc, side);
    return vec4<f32>(parts.x) + SHIMMER_TINT * parts.yz;
}

// The weight that all channels of `shimmer_weight` share, above zero, and the red and blue tint that `SHIMMER_TINT` adds.
fn shimmer_parts(position: vec2<u32>, distance: vec2<f32>, coc: f32, side: f32) -> vec3<f32> {
    let strength = lens.shimmer_amount * pattern_fade(coc);
    if strength <= 0.0 { return vec3<f32>(1.0, 0.0, 0.0); }
    let axis = lens.shimmer_axis;
    let aspect = pixel_aspect_scale();
    let reach = SHIMMER_MAGNIFICATION - 1.0;
    let real = vec2<f32>(lens.full_region.xy) + vec2<f32>(position) + vec2<f32>(0.5);
    let at = (real - reach * distance) * aspect;
    let start = vec2<f32>((lens.shimmer_seed * SHIMMER_SEED_STEPS) >> vec2<u32>(22u));
    let point = vec2<f32>(dot(at, axis), at.y * axis.x - at.x * axis.y) + start;
    let side2 = (SHIMMER_MAGNIFICATION * SHIMMER_MAGNIFICATION + reach * reach * side * side)
        * dot(axis, axis) * aspect.x * aspect.y;
    let uv = point / f32(textureDimensions(shimmer_pattern).x);
    let lod = 0.5 * log2(side2 / 3.0);
    let last = f32(textureNumLayers(shimmer_pattern) - 1u);
    let layer = clamp(log2(abs(coc) * length(axis) / SHIMMER_FIRST_RADIUS), 0.0, last);
    let smaller = textureSampleLevel(shimmer_pattern, shimmer_sampler, uv, i32(layer), lod).xyz;
    let larger = textureSampleLevel(shimmer_pattern, shimmer_sampler, uv, i32(ceil(layer)), lod).xyz;
    let texel = mix(smaller, larger, fract(layer));
    let light = dot(texel, SHIMMER_LUMA);
    return vec3<f32>(1.0 + strength * (light - 1.0), strength * lens.shimmer_color * (texel.xz - light));
}

// Lens dirt: the image of the front glass, seen by every ray where it passes the glass. That is where the ray passes the
// pupil, moved towards the light by its place in the frame, so each light shows its own part. Dirt blocks light, so it
// weighs the colour sums alone: dividing by weights that carry it would cancel it.
// Largest error of weighing a node by its mean transmission, relative to its sum, the colour variation that an even
// node counts with, as the filtered image reaches past the borders of the node, and the largest difference in fade over
// the node's radii; ARCHITECTURE.md has the measured errors.
const DIRT_NODE_TOLERANCE: f32 = 0.003;
const DIRT_EVEN_SPREAD: f32 = 0.1;
const DIRT_FADE_RANGE: f32 = 0.02;

fn has_dirt() -> bool { return !PLAIN_CIRCLE && (non_uniform_flags() & NON_UNIFORM_DIRT) != 0u; }

// What the glass lets through of the red, green and blue light of a source at `distance` from `position` for its signed
// `coc`, averaged over a square of `side` source pixels, and in the last component how much that varies inside it.
fn dirt_transmission(position: vec2<u32>, distance: vec2<f32>, coc: f32, side: f32) -> vec4<f32> {
    let clean = vec4<f32>(1.0, 1.0, 1.0, 0.0);
    let strength = lens.dirt_amount * pattern_fade(coc);
    if strength <= 0.0 { return clean; }
    let aspect = pixel_aspect_scale();
    let source = vec2<f32>(lens.full_region.xy) + vec2<f32>(position) + vec2<f32>(0.5) + distance;
    let shift = (source - lens.center) * aspect / coma_half_diagonal() * lens.dirt_shift;
    var ray = distance;
    if has_astigmatism() || has_coma() { ray += non_uniform(position, distance, coc).offset; }
    ray *= aspect * lens.dirt_size;
    let radii = axial_radii(coc);
    var texel = dirt_texel(ray, shift, radii.x, side);
    if any(radii.yz != radii.xx) {
        // Each colour has its own disc, and so its own place on the glass.
        let green = dirt_texel(ray, shift, radii.y, side);
        let blue = dirt_texel(ray, shift, radii.z, side);
        texel = vec4<f32>(texel.x, green.y, blue.z, max(texel.w, max(green.w, blue.w)));
    }
    return mix(clean, texel, strength);
}

// The image where the ray at `ray` in a disc of signed `radius` passes it, `shift` from its middle. Half its shorter side
// is one unit. In front of focus the rays have crossed, which turns the image by half a turn; a 2D frame lies on no side.
fn dirt_texel(ray: vec2<f32>, shift: vec2<f32>, radius: f32, side: f32) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(dirt_image));
    let unit = 0.5 * min(size.x, size.y);
    let reach = max(abs(radius), 0.5);
    let turned = radius > 0.0 && (lens_flags() & GLOBAL_IS_2D) == 0u;
    let at = ray / select(-reach, reach, turned) + shift;
    let texels = side * lens.dirt_size * unit / reach;
    return textureSampleLevel(dirt_image, dirt_sampler, vec2<f32>(0.5) + at * unit / size, log2(max(texels, 1.0)));
}

// `dirt_transmission` as factors of the colour channels; alpha keeps its share.
fn dirt_light(position: vec2<u32>, distance: vec2<f32>, coc: f32, side: f32) -> vec4<f32> {
    if !has_dirt() { return vec4<f32>(1.0); }
    return vec4<f32>(dirt_transmission(position, distance, coc, side).xyz, 1.0);
}

// `dirt_light` of a whole node, whose last component is zero where one factor errs too much: where the dirt varies
// inside the node, the more the more its colour varies as well (`spread`, a share of its sum), or fades in across it.
fn dirt_node(bounds: vec4<u32>, destination: vec2<u32>, coc_min: f32, coc_max: f32, sign_value: f32, spread: f32) -> vec4<f32> {
    if !has_dirt() { return vec4<f32>(1.0); }
    let extent = vec2<f32>(bounds.zw - bounds.xy);
    let middle = 0.5 * (vec2<f32>(bounds.xy) + vec2<f32>(bounds.zw - vec2<u32>(1u))) - vec2<f32>(destination);
    // A range of radii moves the ray over the glass as a wider node does.
    let side = max(extent.x, extent.y) + length(middle) * (coc_max - coc_min) / max(coc_min, 0.5);
    let light = dirt_transmission(destination, middle, 0.5 * (coc_min + coc_max) * sign_value, side);
    let errs = (spread + DIRT_EVEN_SPREAD) * light.w > DIRT_NODE_TOLERANCE
        || lens.dirt_amount * (pattern_fade(coc_max) - pattern_fade(coc_min)) > DIRT_FADE_RANGE;
    return vec4<f32>(light.xyz, select(1.0, 0.0, errs));
}

// `dirt_light` of a node whose colour hardly varies, weighed as one.
fn dirt_even_node(node: IntegralNode, origin: vec2<u32>, destination: vec2<u32>, sign_value: f32) -> vec4<f32> {
    if !has_dirt() { return vec4<f32>(1.0); }
    return vec4<f32>(dirt_node(node.bounds + vec4<u32>(origin, origin), destination, node.coc_min, node.coc_max, sign_value, 0.0).xyz, 1.0);
}

// The `weights` of the four pixels of `quad` per channel (columns), dimmed by the dirt.
fn dirt_quad(quad: LeafQuad, weights: mat4x4<f32>, sign_value: f32, destination: vec2<u32>) -> mat4x4<f32> {
    if !has_dirt() { return weights; }
    var light: mat4x4<f32>;
    for (var i = 0u; i < 4u; i++) {
        light[i] = dirt_light(destination, vec2<f32>(quad.dx[i], quad.dy[i]), sign_value * quad.coc[i], 1.0);
    }
    let factors = transpose(light);
    return mat4x4<f32>(weights[0] * factors[0], weights[1] * factors[1], weights[2] * factors[2], weights[3]);
}

// Share of the catseye from which its mask is fully there. Below it the mask fades in, as its soft rim would otherwise
// appear at once where the catseye starts.
const CATSEYE_MASK_SHARE: f32 = 0.125;

// Whether the catseye has a start and an end in the frame, or an iris that is stopped down.
fn catseye_varies() -> bool { return (non_uniform_flags() & NON_UNIFORM_CATSEYE_VARIES) != 0u; }

// One over the squared radius of the circle that cuts the bokeh, in units of half the bokeh's radius.
fn catseye_edge() -> f32 {
    if catseye_varies() { return lens.catseye_edge; }
    return 0.25;
}

// Share of the catseye at the field `height`, the distance from the lens centre over half the frame diagonal.
fn catseye_share(height: vec2<f32>) -> vec2<f32> {
    if lens.catseye_slope == 0.0 { return vec2<f32>(1.0); }
    return clamp((height - lens.catseye_start) * lens.catseye_slope, vec2<f32>(0.0), vec2<f32>(1.0));
}

// Powers per axis that make the catseye follow the proportions of the frame, with Screen Relative.
fn catseye_relative_powers() -> vec2<f32> {
    if (non_uniform_flags() & 0x08u) == 0u { return vec2<f32>(1.0); }
    let aspect = f32(lens.resolution.y) * lens.pixel_aspect_normalizer / f32(lens.resolution.x);
    return vec2<f32>(min(aspect, 1.0), min(1.0 / aspect, 1.0));
}

fn non_uniform_parts(position: vec2<u32>, distance: vec2<f32>, pupil: vec2<f32>, coc: f32, barndoors: bool) -> NonUniformValue {
    var result = NonUniformValue(1.0, vec2<f32>(0.0));
    if PLAIN_CIRCLE || (lens_flags() & GLOBAL_USE_NON_UNIFORM) == 0u { return result; }
    let flags = non_uniform_flags();
    let corrected_distance = distance * pixel_aspect_scale();
    let real_position = vec2<f32>(lens.full_region.xy) + vec2<f32>(position);
    let screen = lens_screen(position, corrected_distance);
    let kernel = pupil * pixel_aspect_scale() / coc * 2.0;

    if barndoors && (flags & NON_UNIFORM_BARNDOORS) != 0u {
        let edge = barndoor_cut(position, distance, pupil, coc).edge;
        result.opacity *= select(0.0, 1.0, edge.x > BARNDOOR_EDGE && edge.y > BARNDOOR_EDGE);
    }

    if (flags & 0x10u) != 0u {
        result.offset += astigmatic_offset(position, distance, coc > 0.0);
    }

    if (flags & 0x01u) != 0u {
        var center = screen;
        var inverse = select(1.0, -1.0, coc > 0.0 && (flags & 0x02u) != 0u);
        inverse *= select(1.0, -1.0, coc > 0.0 && (flags & 0x04u) != 0u);
        center *= clamp(abs(coc * 0.2), 0.0, 1.0);
        if has_powers() {
            let relative = catseye_relative_powers();
            center = radial_pow(center, 1.0 / lens.catseye_gamma);
            if relative.x != 1.0 { center.x = signed_pow(center.x, relative.x); }
            if relative.y != 1.0 { center.y = signed_pow(center.y, relative.y); }
        }
        var share = 1.0;
        if catseye_varies() {
            let from_centre = (real_position + distance - lens.center) * pixel_aspect_scale();
            share = catseye_share(vec2<f32>(length(from_centre) / coma_half_diagonal())).x;
            center *= share;
        }
        let aperture_center = kernel + inverse * center * lens.catseye_amount;
        var mask = -(dot(aperture_center, aperture_center) * catseye_edge() - 1.0);
        if lens.catseye_softness == 0.0 { mask = select(0.0, 1.0, mask > 0.0); }
        else { mask = clamp(mask / (lens.catseye_softness * 0.5), 0.0, 1.0); }
        if catseye_varies() && share < CATSEYE_MASK_SHARE { mask = 1.0 + (mask - 1.0) * share / CATSEYE_MASK_SHARE; }
        result.opacity *= mask;
    }
    return result;
}

// Whether the barndoors or the catseye cut the pupil.
fn cuts_pupil() -> bool { return (non_uniform_flags() & (NON_UNIFORM_BARNDOORS | 0x01u)) != 0u; }

// Whether the channels of one source are seen at different offsets, as `channel_warp` gives them.
fn splits_channels() -> bool { return astigmatism_splits_channels() || coma_splits_channels(); }

// Distance (x, y) at which a channel of signed `radius` sees the source at `distance` from `position`, and what its
// brightness adds to the opacity of `non_uniform`, where the channels are split.
fn channel_warp(position: vec2<u32>, distance: vec2<f32>, radius: f32) -> vec3<f32> {
    var warped = distance;
    if has_astigmatism() { warped += astigmatic_offset(position, distance, radius > 0.0); }
    if !has_coma() { return vec3<f32>(warped, 1.0); }
    return coma_at(position, distance, warped, radius);
}

// Share of the CoC diameter that an image aperture spans along each axis: a
// non-square aperture keeps its proportions in the ellipse inside the disc, so
// every search radius stays conservative. One for square apertures.
fn aperture_extent() -> vec2<f32> {
    if PLAIN_CIRCLE || (lens_flags() & GLOBAL_SIMPLE_DISC) != 0u { return vec2<f32>(1.0); }
    return vec2<f32>(min(lens.filter_aspect_ratio, 1.0), min(lens.filter_aspect_ratio_normalizer, 1.0));
}

// Share of the disc of the CoC that the bokeh spans along each pixel axis: the
// aperture extent squeezed by the pixel aspect. Fast squeezes its samples into it.
fn footprint_extent() -> vec2<f32> {
    return aperture_extent() / pixel_aspect_scale();
}

// Aperture weight at `uv` of mip `level` and `lod`. A monochrome aperture gives every channel its alpha, so that the
// compiler weighs the channels once: read per channel, the walks of a generated aperture cost 7 % more.
fn aperture_texel(uv: vec2<f32>, level: u32, lod: f32) -> vec4<f32> {
    let texel = textureSampleLevel(aperture, linear_sampler, uv, level, lod);
    if (lens_flags() & GLOBAL_MONOCHROME_APERTURE) != 0u { return vec4<f32>(texel.w); }
    return texel;
}

// Direction in which the image of the aperture runs against the distance to a source on `side` of the focus: a light
// behind the focus shows it upright, and one in front of it (above zero) turned by half a turn with the inverted
// foreground, as its rays have not crossed yet. A 2D frame lies on no side, and keeps the bokeh as it was drawn.
fn aperture_turn(side: f32) -> f32 {
    return select(-1.0, 1.0, side > 0.0 && (lens_flags() & (GLOBAL_INVERSE_FOREGROUND | GLOBAL_IS_2D)) == GLOBAL_INVERSE_FOREGROUND);
}

fn aperture_sample(radius: f32, distance: vec2<f32>, footprint: f32) -> vec4<f32> {
    if PLAIN_CIRCLE || (lens_flags() & GLOBAL_SIMPLE_DISC) != 0u {
        var sample_distance = distance * pixel_aspect_scale();
        let lens_disk = (lens_flags() & (GLOBAL_USE_NON_UNIFORM | GLOBAL_AXIAL_ABERRATION)) != 0u;
        let support_radius = max(abs(radius), 0.5);
        if radius > 0.0 && (lens_flags() & GLOBAL_INVERSE_FOREGROUND) != 0u &&
           lens.filter_resolution.x > 0u && lens.filter_resolution.y > 0u {
            let phase_radius = select(radius, support_radius, lens_disk);
            sample_distance += 2.0 * phase_radius / vec2<f32>(lens.filter_resolution);
        } else if !lens_disk && radius > 0.0 {
            sample_distance += settings.radius.zw * radius;
        }
        let reach = length(sample_distance);
        return vec4<f32>(clamp((support_radius - reach) / max(footprint, 1.0) + 0.5, 0.0, 1.0) * spherical_weight(reach, radius));
    }
    let resolution = vec2<f32>(lens.filter_resolution);
    let diameter = max(abs(radius) * 2.0, 1.0) * aperture_extent();
    let scale = pixel_aspect_scale();
    let uv = vec2<f32>(0.5) + aperture_turn(radius) * (distance * scale) / diameter;
    let normalized = (uv - vec2<f32>(0.5)) * 2.0;
    if dot(normalized, normalized) >= 1.0 { return vec4<f32>(0.0); }
    let max_scale = max(diameter.x / (resolution.x * scale.x), diameter.y / (resolution.y * scale.y));
    let lod = max(log2(1.0 / max_scale), 0.0);
    return aperture_texel(uv, 0, lod) * spherical_weight(length(normalized) * max(abs(radius), 0.5), radius);
}

// `aperture_sample` of a lens disc for each channel's radius in `radii` at once. The channels share the sample
// distance, so the disc of axial aberration measures it once: per channel, the samples cost 3 % of a frame.
fn disc_coverages(radii: vec4<f32>, distance: vec2<f32>, footprint: f32) -> vec4<f32> {
    let support = max(abs(radii), vec4<f32>(0.5));
    let base = distance * pixel_aspect_scale();
    var lengths = vec4<f32>(length(base));
    if (lens_flags() & GLOBAL_INVERSE_FOREGROUND) != 0u && lens.filter_resolution.x > 0u && lens.filter_resolution.y > 0u {
        let step = 2.0 / vec2<f32>(lens.filter_resolution);
        let phase = select(vec4<f32>(0.0), support, radii > vec4<f32>(0.0));
        lengths = vec4<f32>(
            length(base + phase.x * step), length(base + phase.y * step),
            length(base + phase.z * step), length(base + phase.w * step),
        );
    }
    return clamp((support - lengths) / max(footprint, 1.0) + vec4<f32>(0.5), vec4<f32>(0.0), vec4<f32>(1.0)) * spherical_weights(lengths, radii);
}

fn aperture_weight(position: vec2<u32>, distance: vec2<f32>, coc: f32, search_radius: f32) -> vec4<f32> {
    return aperture_weight_with_footprint(position, distance, coc, search_radius, 1.0);
}
fn aperture_weight_with_footprint(position: vec2<u32>, distance: vec2<f32>, coc: f32, search_radius: f32, footprint: f32) -> vec4<f32> {
    if PLAIN_CIRCLE {
        let kernel = aperture_sample(coc, distance, footprint).x;
        let weight = kernel * search_radius * search_radius / max(coc * coc, 0.25);
        return vec4<f32>(weight);
    }
    let non_uniform_value = non_uniform(position, distance, coc);
    let transformed_distance = distance + non_uniform_value.offset;
    let radii = axial_radii(coc);
    var kernels = vec4<f32>(0.0);
    if coma_splits_channels() {
        for (var channel = 0u; channel < 4u; channel++) {
            let warped = channel_warp(position, distance, radii[channel]);
            kernels[channel] = component(aperture_sample(radii[channel], warped.xy, footprint), channel) * warped.z;
        }
    } else if astigmatism_splits_channels() {
        let behind = distance + astigmatic_offset(position, distance, false);
        let front = distance + astigmatic_offset(position, distance, true);
        for (var channel = 0u; channel < 4u; channel++) {
            kernels[channel] = component(aperture_sample(radii[channel], select(behind, front, radii[channel] > 0.0), footprint), channel);
        }
    } else if all(radii == vec4<f32>(radii.x)) {
        kernels = aperture_sample(radii.x, transformed_distance, footprint);
    } else if (lens_flags() & GLOBAL_SIMPLE_DISC) != 0u {
        kernels = disc_coverages(radii, transformed_distance, footprint);
    } else {
        kernels.x = aperture_sample(radii.x, transformed_distance, footprint).x;
        kernels.y = aperture_sample(radii.y, transformed_distance, footprint).y;
        kernels.z = aperture_sample(radii.z, transformed_distance, footprint).z;
        kernels.w = aperture_sample(radii.w, transformed_distance, footprint).w;
    }
    // One vector expression: the same weights through `component` and `set_component` in a loop cost 15 % of a frame
    // with axial aberration and 12 % of an Accurate frame with catseye.
    let radius = abs(radii);
    let opacity = non_uniform_value.opacity * shimmer_weight(position, distance, coc, footprint);
    return kernels * search_radius * search_radius / max(radius * radius, vec4<f32>(0.25)) * opacity;
}

fn ceil_log2(value: u32) -> u32 {
    if value <= 1u { return 0u; }
    return 32u - countLeadingZeros(value - 1u);
}

fn ratio_interval(numerator: Interval, denominator: Interval) -> Interval {
    let a = numerator.lo / denominator.lo;
    let b = numerator.lo / denominator.hi;
    let c = numerator.hi / denominator.lo;
    let d = numerator.hi / denominator.hi;
    return Interval(min(min(a, b), min(c, d)), max(max(a, b), max(c, d)));
}

fn node_weight_scale(coc_min: f32, coc_max: f32, channel_scale: f32) -> f32 {
    if channel_scale == 0.0 { return 0.0; }
    let channel_min = coc_min * abs(channel_scale);
    if channel_min >= 0.5 { return 1.0 / (channel_scale * channel_scale); }
    if coc_min == coc_max {
        let channel_radius = coc_min * abs(channel_scale);
        return coc_min * coc_min / max(channel_radius * channel_radius, 0.25);
    }
    return 0.0;
}

struct LensBounds {
    distance: vec4<f32>,
    opacity: u32,
};

// Interval arithmetic bounds a region; WGSL built-ins evaluate the leaf math.
fn widen_box(value: vec4<f32>) -> vec4<f32> {
    let margin = max(max(abs(value.xy), abs(value.zw)), vec2<f32>(1.0)) * (16.0 * 1.1920929e-7);
    return vec4<f32>(value.xy - margin, value.zw + margin);
}
fn scale_box(value: vec4<f32>, factor: vec2<f32>) -> vec4<f32> {
    return widen_box(vec4<f32>(min(value.xy * factor, value.zw * factor), max(value.xy * factor, value.zw * factor)));
}
fn multiply_box(a: vec4<f32>, b: vec4<f32>) -> vec4<f32> {
    let p00 = a.xy * b.xy;
    let p01 = a.xy * b.zw;
    let p10 = a.zw * b.xy;
    let p11 = a.zw * b.zw;
    return widen_box(vec4<f32>(min(min(p00, p01), min(p10, p11)), max(max(p00, p01), max(p10, p11))));
}
fn add_box(a: vec4<f32>, b: vec4<f32>) -> vec4<f32> {
    return widen_box(a + b);
}
fn power_box(value: vec4<f32>, exponent: vec2<f32>) -> vec4<f32> {
    let lo = select(sign(value.xy) * pow(abs(value.xy), exponent), value.xy, exponent == vec2<f32>(1.0));
    let hi = select(sign(value.zw) * pow(abs(value.zw), exponent), value.zw, exponent == vec2<f32>(1.0));
    return widen_box(vec4<f32>(lo, hi));
}
// Box of `radial_pow` over the box `value`, which it returns as it is without powers. The power grows with its own
// axis, and with the distance along the other one or against it, so the ends lie at the ends of both.
fn radial_power_box(value: vec4<f32>, exponent: f32) -> vec4<f32> {
    if !has_powers() { return value; }
    let near = max(max(value.xy, vec2<f32>(0.0)), -value.zw);
    let far = max(abs(value.xy), abs(value.zw));
    let low_x = min(radial_pow(vec2<f32>(value.x, near.y), exponent).x, radial_pow(vec2<f32>(value.x, far.y), exponent).x);
    let low_y = min(radial_pow(vec2<f32>(near.x, value.y), exponent).y, radial_pow(vec2<f32>(far.x, value.y), exponent).y);
    let high_x = max(radial_pow(vec2<f32>(value.z, near.y), exponent).x, radial_pow(vec2<f32>(value.z, far.y), exponent).x);
    let high_y = max(radial_pow(vec2<f32>(near.x, value.w), exponent).y, radial_pow(vec2<f32>(far.x, value.w), exponent).y);
    return widen_box(vec4<f32>(low_x, low_y, high_x, high_y));
}
fn squared_box_range(value: vec4<f32>) -> vec2<f32> {
    let closest = max(max(value.xy, vec2<f32>(0.0)), -value.zw);
    let farthest = max(abs(value.xy), abs(value.zw));
    return vec2<f32>(dot(closest, closest), dot(farthest, farthest));
}
fn combine_opacity(a: u32, b: u32) -> u32 {
    if a == 0u || b == 0u { return 0u; }
    if a == 1u && b == 1u { return 1u; }
    return 2u;
}

// Box of the offsets of `astigmatic_warp` for the distances in the box `corrected` of a destination at `center_delta`
// from the lens centre, whose sources lie in the box `from_centre` with the screen powers `powered`.
// With the source at `center_delta + d`, the warp's component along the source direction is
// `k (center_delta + d) . d / |center_delta + d|`, across it `k (center_delta x d) / |center_delta + d|`: the
// numerators keep the correlation that bounding the direction and the distance apart lost (10 % of a frame).
fn astigmatic_offset_box(corrected: vec4<f32>, center_delta: vec2<f32>, from_centre: vec4<f32>, powered: vec4<f32>, turned: bool) -> vec4<f32> {
    let strength = ASTIGMATIC_WARP * abs(lens.astigmatism_amount);
    let limit = strength * sqrt(squared_box_range(corrected).y);
    if turned {
        let linear = scale_box(corrected, center_delta);
        let numerator = vec2<f32>(linear.x + linear.y, linear.z + linear.w) + squared_box_range(corrected);
        let along = divide_by_length_box(numerator * strength, from_centre, limit);
        return multiply_box(along.xxyy, powered);
    }
    let linear = scale_box(corrected, vec2<f32>(center_delta.y, -center_delta.x));
    let numerator = vec2<f32>(linear.x + linear.y, linear.z + linear.w);
    let along = divide_by_length_box(numerator * strength, from_centre, limit);
    return multiply_box(along.xxyy, vec4<f32>(powered.y, -powered.z, powered.w, -powered.x));
}
// Coma of the sources in `bounds` for a disc without fade: that of the middle, and the most any other differs from it.
fn coma_range(bounds: vec4<u32>, destination: vec2<u32>) -> vec3<f32> {
    let extent = vec2<f32>(bounds.zw - bounds.xy - vec2<u32>(1u));
    let middle = vec2<f32>(bounds.xy) - vec2<f32>(destination) + 0.5 * extent;
    let drift = COMA_MAX * abs(lens.coma_amount) * 0.5 * length(extent * pixel_aspect_scale()) / coma_half_diagonal();
    return vec3<f32>(coma_vector(destination, middle), drift);
}

// Box of the pupil positions, as shares of the radius, of the sources in `bounds` whose aspect-corrected distances lie
// in `corrected`. It holds those that the disc reaches; the others weigh nothing wherever the pupil would show them.
// The discs are convex, so no position lies further from that of the middle of the box, or of the rim beside it, than
// `COMA_SQUEEZE` allows. Astigmatism brings in sources from beyond the rim.
fn coma_kernel_box(bounds: vec4<u32>, destination: vec2<u32>, corrected: vec4<f32>, radius_min: f32, radius_max: f32) -> vec4<f32> {
    let radius = 0.5 * (radius_min + radius_max);
    let fades = vec2<f32>(coma_fade(radius_min), coma_fade(radius_max));
    let fade = 0.5 * (fades.x + fades.y);
    let coma = coma_range(bounds, destination);
    let middle = 0.5 * (corrected.xy + corrected.zw) / radius;
    let reach = length(middle);
    let rim = select(1.0 - 2.0 * fade * dot(coma.xy, middle) / max(reach, 1.0e-12), 3.402823e38, has_astigmatism());
    let pupil = coma_warp(middle * min(1.0, rim / max(reach, 1.0e-12)), coma.xy * fade).xy;
    // The positions differ by the extent of the box, by the radii and by the strength of the coma.
    let extent = 0.5 * length(corrected.zw - corrected.xy) / radius_min + max(reach - rim, 0.0)
        + reach * (radius_max - radius_min) / radius_min
        + (fades.y - fades.x) * COMA_MAX + 2.0 * coma.z;
    let slack = select(COMA_SQUEEZE, COMA_SQUEEZE_BEYOND, has_astigmatism()) * extent + COMA_SOLVE_ERROR;
    return vec4<f32>(pupil - slack, pupil + slack);
}

fn lens_bounds(bounds: vec4<u32>, destination: vec2<u32>, radius_min: f32, radius_max: f32, sign_value: f32) -> LensBounds {
    let raw = widen_box(vec4<f32>(vec2<f32>(bounds.xy) - vec2<f32>(destination), vec2<f32>(bounds.zw - vec2<u32>(1u)) - vec2<f32>(destination)));
    var result = LensBounds(raw, 1u);
    let flags = non_uniform_flags();
    let corrected = scale_box(raw, pixel_aspect_scale());
    let normalizer = vec2<f32>(select(lens.center.x, f32(lens.resolution.x) * 0.5, lens.center.x == 0.0), select(lens.center.y, f32(lens.resolution.y) * 0.5, lens.center.y == 0.0));
    if any(normalizer == vec2<f32>(0.0)) || radius_min <= 0.0 {
        return LensBounds(vec4<f32>(-3.402823e38, -3.402823e38, 3.402823e38, 3.402823e38), 2u);
    }
    let real_position = vec2<f32>(lens.full_region.xy) + vec2<f32>(destination);
    let center_delta = real_position - lens.center;
    let inverse_y = select(1.0, -1.0, (lens_flags() & GLOBAL_INVERSE_Y) != 0u);
    let screen = scale_box(add_box(corrected, vec4<f32>(center_delta, center_delta)), vec2<f32>(inverse_y) / normalizer);
    let inverse_radius = vec4<f32>(vec2<f32>(1.0 / radius_max), vec2<f32>(1.0 / radius_min));
    var kernel = scale_box(multiply_box(corrected, inverse_radius), vec2<f32>(2.0 * sign_value));
    if has_coma() { kernel = coma_kernel_box(bounds, destination, corrected, radius_min, radius_max) * (2.0 * sign_value); }
    if has_coma() && sign_value < 0.0 { kernel = kernel.zwxy; }
    let size_factor = vec2<f32>(clamp(radius_min * 0.2, 0.0, 1.0), clamp(radius_max * 0.2, 0.0, 1.0));
    if (flags & 0x01u) != 0u {
        if lens.catseye_gamma <= 0.0 || lens.catseye_softness < 0.0 {
            result.opacity = 2u;
        } else {
            var inverse = select(1.0, -1.0, sign_value > 0.0 && (flags & 0x02u) != 0u);
            inverse *= select(1.0, -1.0, sign_value > 0.0 && (flags & 0x04u) != 0u);
            var powered = multiply_box(screen, vec4<f32>(vec2<f32>(size_factor.x), vec2<f32>(size_factor.y)));
            if has_powers() { powered = power_box(radial_power_box(powered, 1.0 / lens.catseye_gamma), catseye_relative_powers()); }
            var share = vec2<f32>(1.0);
            if catseye_varies() {
                let from_centre = scale_box(add_box(raw, vec4<f32>(center_delta, center_delta)), pixel_aspect_scale());
                let height = sqrt(squared_box_range(from_centre)) / coma_half_diagonal();
                share = catseye_share(height + vec2<f32>(-1.0e-6, 1.0e-6) * max(height.y, 1.0));
                powered = multiply_box(powered, share.xxyy);
            }
            let mask_center = add_box(kernel, scale_box(powered, vec2<f32>(inverse * lens.catseye_amount)));
            // In units of the circle that cuts, whose radius is 2 wide open.
            let squared = squared_box_range(mask_center) * (4.0 * catseye_edge());
            let margin = max(max(squared.x, squared.y), 1.0) * (16.0 * 1.1920929e-7);
            var opacity = 2u;
            if squared.x >= 4.0 + margin && share.x >= CATSEYE_MASK_SHARE { opacity = 0u; }
            else if share.y <= 0.0 || squared.y < 4.0 - 2.0 * lens.catseye_softness - margin { opacity = 1u; }
            result.opacity = combine_opacity(result.opacity, opacity);
        }
    }
    if (flags & 0x20u) != 0u {
        if lens.barndoors_gamma <= 0.0 { result.opacity = combine_opacity(result.opacity, 2u); }
        else {
            let powered_screen = power_box(screen, vec2<f32>(1.0 / lens.barndoors_gamma));
            var inverse = select(-1.0, 1.0, (flags & 0x40u) != 0u);
            if sign_value > 0.0 && (flags & 0x80u) != 0u { inverse = -inverse; }
            for (var axis = 0u; axis < 2u; axis++) {
                var opacity = 2u;
                if screen.xy[axis] >= 0.0 || screen.zw[axis] < 0.0 {
                    let negative = screen.zw[axis] < 0.0;
                    let side = select(select(lens.barndoors_left, lens.barndoors_right, negative), select(lens.barndoors_bottom, lens.barndoors_top, negative), axis == 1u);
                    let screen_sign = select(1.0, -1.0, negative);
                    let amount = size_factor * (lens.barndoors_amount * side * 0.02);
                    let offset = (amount - vec2<f32>(0.5)) * screen_sign;
                    let off = vec2<f32>(min(offset.x, offset.y), max(offset.x, offset.y));
                    let k = vec2<f32>(kernel.xy[axis], kernel.zw[axis]) * inverse;
                    let kr = vec2<f32>(min(k.x, k.y) + off.x, max(k.x, k.y) + off.y);
                    let sr = vec2<f32>(powered_screen.xy[axis], powered_screen.zw[axis]);
                    let products = vec4<f32>(kr.x * sr.x, kr.x * sr.y, kr.y * sr.x, kr.y * sr.y);
                    let edge = vec2<f32>(1.0 - max(max(products.x, products.y), max(products.z, products.w)), 1.0 - min(min(products.x, products.y), min(products.z, products.w)));
                    let margin = max(max(abs(edge.x), abs(edge.y)), 1.0) * (32.0 * 1.1920929e-7);
                    if edge.x > 1.0e-5 + margin { opacity = 1u; }
                    else if edge.y <= 1.0e-5 - margin { opacity = 0u; }
                }
                result.opacity = combine_opacity(result.opacity, opacity);
            }
        }
    }
    if (flags & 0x10u) != 0u {
        if lens.astigmatism_gamma <= 0.0 {
            result.distance = vec4<f32>(-3.402823e38, -3.402823e38, 3.402823e38, 3.402823e38);
        } else {
            let from_centre = add_box(corrected, vec4<f32>(center_delta, center_delta));
            let powered = widen_box(radial_power_box(scale_box(from_centre, 1.0 / normalizer), 1.0 / lens.astigmatism_gamma));
            let turned = astigmatism_turned(sign_value > 0.0);
            var offset = astigmatic_offset_box(corrected, center_delta, from_centre, powered, turned);
            if astigmatism_splits_channels() {
                let other = astigmatic_offset_box(corrected, center_delta, from_centre, powered, !turned);
                offset = vec4<f32>(min(offset.xy, other.xy), max(offset.zw, other.zw));
            }
            // The leaf drops the offset where the destination's pixel position
            // equals the screen position, which only a node whose screen box
            // holds that position can reach.
            let suppressible = all((real_position >= screen.xy) & (real_position <= screen.zw));
            let lowest = select(offset.xy, min(offset.xy, vec2<f32>(0.0)), suppressible);
            let highest = select(offset.zw, max(offset.zw, vec2<f32>(0.0)), suppressible);
            result.distance = add_box(raw, vec4<f32>(lowest, highest));
        }
    }
    return result;
}

// Mask of the channels for which `chosen` holds.
fn channel_bits(chosen: vec4<bool>) -> u32 {
    return select(0u, 1u, chosen.x) | select(0u, 2u, chosen.y) | select(0u, 4u, chosen.z) | select(0u, 8u, chosen.w);
}

// `aperture_node_class_for` of discs with an axial radius per channel, for a
// node whose lowest and highest offsets to the destination are `offsets`. All
// channels are tested at once: one by one cost a quarter of an axial frame.
fn axial_disc_class(offsets: vec4<f32>, coc_min: f32, coc_max: f32, sign_value: f32, search_radius: f32, opacity: u32, channels: u32) -> NodeClass {
    var result = NodeClass(0u, 0u, vec4<f32>(0.0));
    let scales = axial_radii(sign_value) * sign_value;
    let lower_radius = max(coc_min * abs(scales), vec4<f32>(0.5));
    let upper_radius = max(coc_max * abs(scales), vec4<f32>(0.5));
    var shift_x = vec4<f32>(0.0);
    var shift_y = vec4<f32>(0.0);
    if (lens_flags() & GLOBAL_INVERSE_FOREGROUND) != 0u && lens.filter_resolution.x > 0u && lens.filter_resolution.y > 0u {
        let shift = 2.0 / vec2<f32>(lens.filter_resolution);
        shift_x = select(vec4<f32>(0.0), vec4<f32>(shift.x), sign_value * scales > vec4<f32>(0.0));
        shift_y = select(vec4<f32>(0.0), vec4<f32>(shift.y), sign_value * scales > vec4<f32>(0.0));
    }
    let x_lo = offsets.x + shift_x * lower_radius;
    let x_hi = offsets.z + shift_x * upper_radius;
    let y_lo = offsets.y + shift_y * lower_radius;
    let y_hi = offsets.w + shift_y * upper_radius;
    let x_padding = max(max(abs(x_lo), abs(x_hi)), vec4<f32>(1.0)) * (16.0 * 1.1920929e-7);
    let y_padding = max(max(abs(y_lo), abs(y_hi)), vec4<f32>(1.0)) * (16.0 * 1.1920929e-7);
    let x_closest = max(max(x_lo - x_padding, vec4<f32>(0.0)), -(x_hi + x_padding));
    let y_closest = max(max(y_lo - y_padding, vec4<f32>(0.0)), -(y_hi + y_padding));
    let x_farthest = max(abs(x_lo - x_padding), abs(x_hi + x_padding));
    let y_farthest = max(abs(y_lo - y_padding), abs(y_hi + y_padding));
    let outer = upper_radius + 0.5;
    let inner = max(lower_radius - 0.5, vec4<f32>(0.0));
    result.empty_mask = channel_bits(x_closest * x_closest + y_closest * y_closest >= outer * outer) & channels;
    if opacity == 1u {
        // Below half a pixel of radius `inner` is zero and nothing is inside.
        let inside = x_farthest * x_farthest + y_farthest * y_farthest <= inner * inner;
        result.accept_mask = channel_bits(inside) & channels;
        result.coefficient = select(vec4<f32>(0.0), search_radius * search_radius / (scales * scales), inside);
    }
    return result;
}

fn aperture_node_class(
    bounds: vec4<u32>, destination: vec2<u32>, coc_min: f32, coc_max: f32,
    sign_value: f32, search_radius: f32,
) -> NodeClass {
    return aperture_node_class_for(bounds, destination, coc_min, coc_max, sign_value, search_radius, CHANNEL_MASK, 1.0);
}

// `aperture_node_class` for the channels of `channels`. Apertures whose
// channels weigh differently classify each channel on its own, and a caller
// with one radius per channel needs one channel per call; the bits of the
// other channels are then left unset.
fn aperture_node_class_for(
    bounds: vec4<u32>, destination: vec2<u32>, coc_min: f32, coc_max: f32,
    sign_value: f32, search_radius: f32, channels: u32, spread: f32,
) -> NodeClass {
    var result: NodeClass;
    if has_coma() {
        result = coma_node_class(bounds, destination, coc_min, coc_max, sign_value, search_radius, channels, spread);
    } else {
        result = aperture_node_class_unweighted(bounds, destination, coc_min, coc_max, sign_value, search_radius, channels);
        if has_spherical() && result.accept_mask != 0u {
            result = spherical_node_class(result, bounds, destination, coc_min, coc_max, sign_value, spread);
        }
    }
    if has_shimmer() && result.accept_mask != 0u {
        result = shimmer_node_class(result, bounds, destination, coc_min, coc_max, sign_value, spread);
    }
    return result;
}

// `aperture_node_class_for` under coma, whose discs are bounded in the image, where their rim is known, instead of in
// the pupil. A node inside the disc is weighed by the brightness in its middle, spherical aberration included, unless the
// colour that varies across the node (`spread`, a share of its sum) or the brightness itself varies too much.
fn coma_node_class(
    bounds: vec4<u32>, destination: vec2<u32>, coc_min: f32, coc_max: f32,
    sign_value: f32, search_radius: f32, channels: u32, spread: f32,
) -> NodeClass {
    var result = NodeClass(0u, 0u, vec4<f32>(0.0));
    // Most nodes are settled by the disc alone, so the bounds of the cuts wait until they matter.
    var opacity = 1u;
    var offsets = vec4<f32>(vec2<f32>(bounds.xy) - vec2<f32>(destination), vec2<f32>(bounds.zw - vec2<u32>(1u)) - vec2<f32>(destination));
    if has_astigmatism() {
        let bounded = lens_bounds(bounds, destination, coc_min, coc_max, sign_value);
        opacity = bounded.opacity;
        if opacity == 0u { return NodeClass(CHANNEL_MASK, 0u, vec4<f32>(0.0)); }
        if any(abs(bounded.distance) > vec4<f32>(1.0e30)) { return result; }
        offsets = bounded.distance;
    }
    offsets = scale_box(offsets, pixel_aspect_scale());
    var bounded = has_astigmatism() || !cuts_pupil();
    let middle = 0.5 * (offsets.xy + offsets.zw);
    let half_diagonal = 0.5 * length(offsets.zw - offsets.xy);
    let reach = length(middle);
    // Lowest and highest coma towards the sources of the node, whose directions turn by up to a quarter circle times
    // their share of the distance.
    let coma = coma_range(bounds, destination);
    let towards = dot(coma.xy, middle) / max(reach, 1.0e-12);
    let turn = length(coma.xy) * min(1.5708 * half_diagonal / max(reach, 1.0e-12), 2.0) + coma.z;
    let scales = axial_radii(sign_value) * sign_value;
    let axial = (lens_flags() & GLOBAL_AXIAL_ABERRATION) != 0u;
    for (var channel = 0u; channel < select(1u, 4u, axial); channel++) {
        let bit = select(CHANNEL_MASK, 1u << channel, axial);
        if (channels & bit) == 0u { continue; }
        let scale = component(scales, channel);
        if channel == 3u && scale == scales.y && (channels & 2u) != 0u {
            result.empty_mask |= (result.empty_mask & 2u) << 2u;
            result.accept_mask |= (result.accept_mask & 2u) << 2u;
            result.coefficient.w = result.coefficient.y;
            continue;
        }
        let side = select(-1.0, 1.0, sign_value * scale > 0.0);
        let lower = max(coc_min * abs(scale), 0.5);
        let upper = max(coc_max * abs(scale), 0.5);
        let fades = vec2<f32>(coma_fade(lower), coma_fade(upper));
        let feather = COMA_STRETCH * (0.5 + length(coma_phase(side)) * upper);
        if reach - half_diagonal >= upper * (1.0 - 2.0 * fades.y * (towards - turn)) + feather {
            result.empty_mask |= bit & channels;
            continue;
        }
        if !bounded {
            bounded = true;
            opacity = lens_bounds(bounds, destination, coc_min, coc_max, sign_value).opacity;
            if opacity == 0u { return NodeClass(CHANNEL_MASK, 0u, vec4<f32>(0.0)); }
        }
        if (lens_flags() & GLOBAL_SIMPLE_DISC) == 0u || opacity != 1u
            || reach + half_diagonal > lower * (1.0 - 2.0 * fades.x * (towards + turn)) - feather
            || fades.y - fades.x > COMA_FADE_RANGE
            || (has_spherical() && pattern_fade(upper) - pattern_fade(lower) > COMA_FADE_RANGE) { continue; }
        let weight_scale = node_weight_scale(coc_min, coc_max, scale);
        let mean = coma_node_mean(bounds, destination, 0.5 * (lower + upper) * side, spread);
        if weight_scale <= 0.0 || mean <= 0.0 { continue; }
        result.accept_mask |= bit & channels;
        if axial { result.coefficient = with_component(result.coefficient, channel, search_radius * search_radius * weight_scale * mean); }
        else { result.coefficient = vec4<f32>(search_radius * search_radius * weight_scale * mean); }
    }
    return result;
}

// Shift of the pupil of a disc in front of the focus (`side` above zero) or behind it, per pixel of radius
// (`aperture_sample`).
fn coma_phase(side: f32) -> vec2<f32> {
    if side <= 0.0 || (lens_flags() & GLOBAL_INVERSE_FOREGROUND) == 0u || any(lens.filter_resolution == vec2<u32>(0u)) { return vec2<f32>(0.0); }
    return 2.0 / vec2<f32>(lens.filter_resolution);
}

// Brightness of the disc of signed `radius` in the middle of the sources in `bounds`, or zero where it changes too much
// over them for one weight.
fn coma_node_mean(bounds: vec4<u32>, destination: vec2<u32>, radius: f32, spread: f32) -> f32 {
    let extent = vec2<f32>(bounds.zw - bounds.xy);
    let middle = vec2<f32>(bounds.xy) - vec2<f32>(destination) + 0.5 * (extent - vec2<f32>(1.0));
    let scale = pixel_aspect_scale();
    var warped = middle;
    if has_astigmatism() { warped += astigmatic_offset(destination, middle, radius > 0.0); }
    let size = abs(radius);
    let ray = coma_ray(warped * scale / size, coma_vector(destination, middle) * coma_fade(radius));
    var brightness = ray.brightness;
    var change = ray.change;
    if has_spherical() {
        let pupil = ray.pupil + coma_phase(radius);
        let reach = length(pupil);
        let profile = spherical_derivatives(reach, spherical_k(radius));
        brightness *= profile.x;
        change += times_symmetric(ray.slope, pupil / max(reach, 1.0e-6)) * (profile.y / profile.x);
    }
    let range = length(change) * length(extent * scale) / size;
    return select(brightness, 0.0, range > COMA_NODE_RANGE || spread * range > COMA_NODE_TOLERANCE);
}

// An accepted node weighed by the mean of the shimmer over it, or not accepted where that errs too much: where the
// colour that varies across the node (`spread`, a share of its sum) meets the pattern's variation inside it, or where
// the shimmer fades in across the node's radii.
fn shimmer_node_class(plain: NodeClass, bounds: vec4<u32>, destination: vec2<u32>, coc_min: f32, coc_max: f32, sign_value: f32, spread: f32) -> NodeClass {
    let fade = pattern_fade(coc_max);
    if fade <= 0.0 { return plain; }
    let extent = vec2<f32>(bounds.zw - bounds.xy);
    let side = max(extent.x, extent.y);
    let texels = side * length(lens.shimmer_axis);
    let deviation = lens.shimmer_amount * fade * shimmer_deviation(texels);
    if spread * deviation > SHIMMER_NODE_TOLERANCE || texels > SHIMMER_NODE_SIDE
        || fade - pattern_fade(coc_min) > SHIMMER_FADE_RANGE {
        return NodeClass(plain.empty_mask, 0u, vec4<f32>(0.0));
    }
    let middle = vec2<f32>(bounds.xy) + 0.5 * (extent - vec2<f32>(1.0)) - vec2<f32>(destination);
    return NodeClass(plain.empty_mask, plain.accept_mask, plain.coefficient * shimmer_weight(destination, middle, coc_max * sign_value, side));
}

// The spherical profile at the share `u` of the radius for `k`, with its first and second derivatives in `u` and the
// Laplacian of the profile as a function of the position, in (value, slope, laplacian) of the result. The slopes are
// closed forms in the pupil radius `rho`, so one solve serves all three.
fn spherical_derivatives(u: f32, k: f32) -> vec3<f32> {
    let t = clamp(u, 0.0, 1.0);
    let c = 1.0 + 2.0 * k;
    let rho = spherical_pupil_radius(t, k);
    let rho2 = rho * rho;
    let a = 1.0 + 2.0 * k * rho2;
    let b = 1.0 + 6.0 * k * rho2;
    let product = a * b;
    let product_slope = 4.0 * k * rho * (b + 3.0 * a);
    let product_curve = 4.0 * k * (b + 3.0 * a) + 96.0 * k * k * rho2;
    let value = c * c / product;
    let slope_rho = -c * c * product_slope / (product * product);
    let curve_rho = c * c * (2.0 * product_slope * product_slope / (product * product * product) - product_curve / (product * product));
    let du = b / c;
    let ddu = 12.0 * k * rho / c;
    let slope = slope_rho / du;
    let curve = (curve_rho - slope * ddu) / (du * du);
    return vec3<f32>(value, slope, curve + slope / max(t, 1.0e-3));
}

// A node that `aperture_node_class_unweighted` accepts is weighed with the mean of the spherical profile over it:
// its value at the node's centre plus the second-order term, `h^2 / 12` times the Laplacian for a node of
// half-diagonal `h` in units of the radius. It keeps that only where the error stays small: the colour that varies
// across the node (`spread`, a share of its sum) times the slope and `h` must be below `SPHERICAL_NODE_TOLERANCE` of
// the weight, and the second-order term below `SPHERICAL_CURVATURE_LIMIT` of it, which bounds the terms that are
// left. Elsewhere, and where `k` fades in across the node's radii, the node descends.
fn spherical_node_class(plain: NodeClass, bounds: vec4<u32>, destination: vec2<u32>, coc_min: f32, coc_max: f32, sign_value: f32, spread: f32) -> NodeClass {
    var result = plain;
    var offsets = widen_box(vec4<f32>(vec2<f32>(bounds.xy) - vec2<f32>(destination), vec2<f32>(bounds.zw - vec2<u32>(1u)) - vec2<f32>(destination)));
    if (non_uniform_flags() & 0x10u) != 0u { offsets = lens_bounds(bounds, destination, coc_min, coc_max, sign_value).distance; }
    offsets = scale_box(offsets, pixel_aspect_scale());
    let centre = 0.5 * (offsets.xy + offsets.zw);
    let half_diagonal = 0.5 * length(offsets.zw - offsets.xy);
    let scales = axial_radii(sign_value) * sign_value;
    let lower = max(coc_min * abs(scales), vec4<f32>(0.5));
    let upper = max(coc_max * abs(scales), vec4<f32>(0.5));
    var shift = vec2<f32>(0.0);
    if (lens_flags() & GLOBAL_INVERSE_FOREGROUND) != 0u && lens.filter_resolution.x > 0u && lens.filter_resolution.y > 0u {
        shift = 2.0 / vec2<f32>(lens.filter_resolution);
    }
    let axial = (lens_flags() & GLOBAL_AXIAL_ABERRATION) != 0u;
    var last = 0u;
    for (var channel = 0u; channel < select(1u, 4u, axial); channel++) {
        let bit = 1u << channel;
        if (result.accept_mask & bit) == 0u { continue; }
        let side = select(-1.0, 1.0, sign_value * component(scales, channel) > 0.0);
        let k = spherical_k(component(upper, channel) * side);
        let steady = k == spherical_k(component(lower, channel) * side);
        if k == 0.0 && steady { continue; }
        let radius = 0.5 * (component(lower, channel) + component(upper, channel));
        let profile = spherical_derivatives(length(centre + select(vec2<f32>(0.0), shift * radius, side > 0.0)) / radius, k);
        let reach = half_diagonal / radius;
        let second = reach * reach * profile.z / 12.0;
        let mean = profile.x + second;
        if !steady || spread * reach * abs(profile.y) > SPHERICAL_NODE_TOLERANCE * mean || abs(second) > SPHERICAL_CURVATURE_LIMIT * mean {
            result.accept_mask &= ~bit;
            result.coefficient = with_component(result.coefficient, channel, 0.0);
        } else {
            result.coefficient = with_component(result.coefficient, channel, component(result.coefficient, channel) * mean);
        }
        last = channel + 1u;
    }
    if !axial && last != 0u {
        // One channel stands for all of them without axial aberration.
        let accepted = (result.accept_mask & 1u) != 0u;
        result.accept_mask = select(0u, CHANNEL_MASK, accepted) | (result.accept_mask & ~CHANNEL_MASK);
        result.coefficient = vec4<f32>(select(0.0, result.coefficient.x, accepted));
    }
    return result;
}

// Share of the summed colour of `node` that varies across it, for `spherical_node_class`: its deviation over its
// sum, where the trees carry deviations and every pixel is valid; otherwise all of it. `shimmer_node_class` takes it too.
fn node_spread(node: IntegralNode, index: u32, near_tree: bool) -> f32 {
    if (!has_spherical() && !has_shimmer() && !has_coma() && !has_dirt()) || arrayLength(&near_nodes) <= tree_length() { return 1.0; }
    let area = f32((node.bounds.z - node.bounds.x) * (node.bounds.w - node.bounds.y));
    if node.weighted_valid * node.coc_max * node.coc_max < 0.9999 * area { return 1.0; }
    let color = node.weighted_premul;
    let total = max(max(color.x, color.y), max(color.z, color.w));
    if total <= 0.0 { return 0.0; }
    return min(node_deviation(index, near_tree) / total, 1.0);
}

// `node_spread` of the occupancy that a potential disc sums, for spherical aberration, shimmer and coma: nothing varies in
// a node that is wholly or not at all occupied.
fn potential_spread(node: IntegralNode) -> f32 {
    let area = f32((node.bounds.z - node.bounds.x) * (node.bounds.w - node.bounds.y));
    return select(1.0, 0.0, (has_spherical() || has_shimmer() || has_coma()) && (node.occupied_area <= 0.0 || node.occupied_area >= area));
}

fn aperture_node_class_unweighted(
    bounds: vec4<u32>, destination: vec2<u32>, coc_min: f32, coc_max: f32,
    sign_value: f32, search_radius: f32, channels: u32,
) -> NodeClass {
    var result = NodeClass(0u, 0u, vec4<f32>(0.0));
    var source_x = Interval(f32(bounds.x) - f32(destination.x), f32(bounds.z - 1u) - f32(destination.x));
    var source_y = Interval(f32(bounds.y) - f32(destination.y), f32(bounds.w - 1u) - f32(destination.y));
    var opacity = 1u;
    // Effects that only clip the disc: most nodes are settled by the disc alone.
    let clips_only = !PLAIN_CIRCLE && (non_uniform_flags() & 0x10u) == 0u &&
        (lens_flags() & (GLOBAL_SIMPLE_DISC | GLOBAL_USE_NON_UNIFORM | GLOBAL_AXIAL_ABERRATION)) == (GLOBAL_SIMPLE_DISC | GLOBAL_USE_NON_UNIFORM);
    if !PLAIN_CIRCLE && (lens_flags() & GLOBAL_USE_NON_UNIFORM) != 0u && !clips_only {
        let bounded = lens_bounds(bounds, destination, coc_min, coc_max, sign_value);
        source_x = Interval(bounded.distance.x, bounded.distance.z);
        source_y = Interval(bounded.distance.y, bounded.distance.w);
        opacity = bounded.opacity;
        if opacity == 0u { return NodeClass(CHANNEL_MASK, 0u, vec4<f32>(0.0)); }
    }
    if !PLAIN_CIRCLE {
        let scale = pixel_aspect_scale();
        source_x = scale_interval(source_x, scale.x);
        source_y = scale_interval(source_y, scale.y);
    }
    if PLAIN_CIRCLE || (lens_flags() & (GLOBAL_SIMPLE_DISC | GLOBAL_AXIAL_ABERRATION)) == GLOBAL_SIMPLE_DISC {
        let radius = vec2<f32>(max(coc_min, 0.5), max(coc_max, 0.5));
        var shift = vec2<f32>(0.0);
        if sign_value > 0.0 {
            shift = settings.radius.zw;
            if (lens_flags() & GLOBAL_INVERSE_FOREGROUND) != 0u &&
               lens.filter_resolution.x > 0u && lens.filter_resolution.y > 0u {
                shift = 2.0 / vec2<f32>(lens.filter_resolution);
            }
        }
        // Bound source distance plus the radius-dependent aperture phase in
        // pixel space; squared distances avoid division and square roots.
        let phase_min = min(shift * radius.x, shift * radius.y);
        let phase_max = max(shift * radius.x, shift * radius.y);
        let lo = vec2<f32>(source_x.lo, source_y.lo) + phase_min;
        let hi = vec2<f32>(source_x.hi, source_y.hi) + phase_max;
        let padding = max(max(abs(lo), abs(hi)), vec2<f32>(1.0)) * (16.0 * 1.1920929e-7);
        let lower = lo - padding;
        let upper = hi + padding;
        let closest = max(max(lower, vec2<f32>(0.0)), -upper);
        let farthest = max(abs(lower), abs(upper));
        let outer = radius.y + 0.5;
        let inner = max(radius.x - 0.5, 0.0);
        if dot(closest, closest) >= outer * outer {
            result.empty_mask = CHANNEL_MASK;
            return result;
        }
        if clips_only {
            opacity = lens_bounds(bounds, destination, coc_min, coc_max, sign_value).opacity;
            if opacity == 0u { return NodeClass(CHANNEL_MASK, 0u, vec4<f32>(0.0)); }
        }
        if dot(farthest, farthest) <= inner * inner {
            let weight_scale = node_weight_scale(coc_min, coc_max, 1.0);
            if weight_scale > 0.0 && opacity == 1u {
                result.accept_mask = CHANNEL_MASK;
                result.coefficient = vec4<f32>(search_radius * search_radius * weight_scale);
            }
        }
        return result;
    }
    if (lens_flags() & GLOBAL_AXIAL_ABERRATION) == 0u {
        let radius = Interval(max(coc_min, 0.5), max(coc_max, 0.5));
        let diameter = Interval(max(radius.lo * 2.0, 1.0), max(radius.hi * 2.0, 1.0));
        let extent = aperture_extent();
        let ux = ratio_interval(source_x, scale_interval(diameter, extent.x));
        let uy = ratio_interval(source_y, scale_interval(diameter, extent.y));
        var uv_min = vec2<f32>(0.5 - ux.hi, 0.5 - uy.hi);
        var uv_max = vec2<f32>(0.5 - ux.lo, 0.5 - uy.lo);
        let uv_padding = max(max(abs(uv_min), abs(uv_max)), vec2<f32>(1.0)) * (16.0 * 1.1920929e-7);
        uv_min -= uv_padding;
        uv_max += uv_padding;
        let closest = max(
            max(uv_min - vec2<f32>(0.5), vec2<f32>(0.0)),
            vec2<f32>(0.5) - uv_max,
        );
        if dot(closest, closest) >= 0.25 + 32.0 * 1.1920929e-7 {
            result.empty_mask = CHANNEL_MASK;
            return result;
        }
        // Nodes inside the disk descend to their pixels, here and per channel
        // below. Aggregating them needs an aperture range per node and channel,
        // which cost up to 35 times the pixels it saved, for flat apertures too.
        return result;
    }
    if (lens_flags() & GLOBAL_SIMPLE_DISC) != 0u {
        return axial_disc_class(vec4<f32>(source_x.lo, source_y.lo, source_x.hi, source_y.hi), coc_min, coc_max, sign_value, search_radius, opacity, channels);
    }
    for (var channel = 0u; channel < 4u; channel++) {
        let bit = 1u << channel;
        if (channels & bit) == 0u { continue; }
        let scale = axial_scale(sign_value, channel);
        if scale != scale || abs(scale) > 3.402823e38 { continue; }
        let radius = Interval(max(coc_min * abs(scale), 0.5), max(coc_max * abs(scale), 0.5));

        let diameter = Interval(max(radius.lo * 2.0, 1.0), max(radius.hi * 2.0, 1.0));
        let extent = aperture_extent();
        var ux = ratio_interval(source_x, scale_interval(diameter, extent.x));
        var uy = ratio_interval(source_y, scale_interval(diameter, extent.y));
        var uv_min = vec2<f32>(0.5 - ux.hi, 0.5 - uy.hi);
        var uv_max = vec2<f32>(0.5 - ux.lo, 0.5 - uy.lo);
        let uv_padding = max(max(abs(uv_min), abs(uv_max)), vec2<f32>(1.0)) * (16.0 * 1.1920929e-7);
        uv_min -= uv_padding;
        uv_max += uv_padding;
        let outside = max(max(uv_min - vec2<f32>(0.5), vec2<f32>(0.0)), vec2<f32>(0.5) - uv_max);
        if dot(outside, outside) >= 0.25 + 32.0 * 1.1920929e-7 {
            result.empty_mask |= bit;
        }
    }
    return result;
}

fn load_node(index: u32, near_tree: bool) -> IntegralNode {
    let place = topology[index];
    var sums: NodeSums;
    if near_tree { sums = near_nodes[index]; } else { sums = far_nodes[index]; }
    let bounds = vec4<u32>(place.x & 0xffffu, place.x >> 16u, place.y & 0xffffu, place.y >> 16u);
    return IntegralNode(sums.weighted_premul, bounds, place.z, place.w, sums.coc_min, sums.coc_max, sums.weighted_valid, sums.occupied_area);
}

// Whether child `child` of a node is a single pixel, which is visited here.
fn has_leaf(node: IntegralNode, child: u32) -> bool {
    return (node.leaves & (1u << (28u + child))) != 0u;
}

fn leaf_position(node: IntegralNode, child: u32) -> vec2<u32> {
    return node.bounds.xy + vec2<u32>(child & 1u, child >> 1u) * (node.leaves & 0x0fffffffu);
}

// The node buffers may hold deviation records after their nodes, so their own
// length is not the number of nodes.
fn tree_length() -> u32 { return topology[0].z; }

// Deviation of the summed colour in node `index`: the records after the nodes
// hold eight values each, in node order.
fn node_deviation(index: u32, near_tree: bool) -> f32 {
    let record = tree_length() + (index >> 3u);
    let slot = index & 7u;
    var values: NodeSums;
    if near_tree { values = near_nodes[record]; } else { values = far_nodes[record]; }
    if slot < 4u { return values.weighted_premul[slot]; }
    return vec4<f32>(values.coc_min, values.coc_max, values.weighted_valid, values.occupied_area)[slot - 4u];
}

// Prepared pixel without its colour: `premul` holds the factor that turns the
// stored premultiplied-by-validity colour into the pixel's own.
fn load_leaf_meta(position: vec2<u32>, near_front: bool) -> IntegralPixel {
    var metadata: vec4<f32>;
    if near_front { metadata = textureLoad(near_metadata, vec2<i32>(position), 0); }
    else { metadata = textureLoad(far_metadata, vec2<i32>(position), 0); }
    let valid = clamp(metadata.y, 0.0, 1.0);
    if valid <= 0.0 { return IntegralPixel(vec4<f32>(0.0), 0.0, 0.0, 0.0); }
    let coc = metadata.x / valid;
    let front = select(1.0, smoothstep(1.0, 2.0, max(coc, 0.0)), near_front);
    let occupied = valid * front;
    return IntegralPixel(vec4<f32>(1.0 / valid), select(abs(coc), max(coc, 0.0), near_front), occupied, occupied);
}

fn load_leaf_color(position: vec2<u32>, near_front: bool) -> vec4<f32> {
    if near_front { return textureLoad(near_color, vec2<i32>(position), 0); }
    return textureLoad(far_color, vec2<i32>(position), 0);
}

// Not composed of the two functions above: that cost the catseye gather 2.5%.
fn load_integral_pixel(position: vec2<u32>, near_front: bool) -> IntegralPixel {
    var metadata: vec4<f32>;
    var color: vec4<f32>;
    if near_front {
        metadata = textureLoad(near_metadata, vec2<i32>(position), 0);
        color = textureLoad(near_color, vec2<i32>(position), 0);
    } else {
        metadata = textureLoad(far_metadata, vec2<i32>(position), 0);
        color = textureLoad(far_color, vec2<i32>(position), 0);
    }
    let valid = clamp(metadata.y, 0.0, 1.0);
    if valid <= 0.0 { return IntegralPixel(vec4<f32>(0.0), 0.0, 0.0, 0.0); }
    let coc = metadata.x / valid;
    let front = select(1.0, smoothstep(1.0, 2.0, max(coc, 0.0)), near_front);
    let occupied = valid * front;
    return IntegralPixel(
        color / valid,
        select(abs(coc), max(coc, 0.0), near_front),
        occupied,
        occupied,
    );
}

// The four pixels of a 2x2 block of a disc walk, in the order of
// textureGather: pixel offsets to the destination, inverse stored validity,
// CoC and (front) validity. Reading and weighing the block at once instead of
// pixel by pixel measured 4% to 9% of a plain disc frame on Metal, and half of
// a frame with a lens effect.
struct LeafQuad {
    dx: vec4<f32>,
    dy: vec4<f32>,
    inverse_valid: vec4<f32>,
    coc: vec4<f32>,
    valid: vec4<f32>,
};

// Corner shared by the four pixels of `node`, from which a gather reads them.
fn quad_uv(node: IntegralNode) -> vec2<f32> {
    return vec2<f32>(node.bounds.xy + vec2<u32>(1u)) / vec2<f32>(settings.frame.xy);
}

fn load_quad(node: IntegralNode, destination: vec2<u32>, near_front: bool) -> LeafQuad {
    let uv = quad_uv(node);
    var coc_valid: vec4<f32>;
    var validity: vec4<f32>;
    if near_front {
        coc_valid = textureGather(0, near_metadata, linear_sampler, uv);
        validity = textureGather(1, near_metadata, linear_sampler, uv);
    } else {
        coc_valid = textureGather(0, far_metadata, linear_sampler, uv);
        validity = textureGather(1, far_metadata, linear_sampler, uv);
    }
    let offset = vec2<f32>(node.bounds.xy) - vec2<f32>(destination);
    let valid = clamp(validity, vec4<f32>(0.0), vec4<f32>(1.0));
    let inverse = select(vec4<f32>(0.0), 1.0 / valid, valid > vec4<f32>(0.0));
    let coc = coc_valid * inverse;
    let front = select(vec4<f32>(1.0), smoothstep(vec4<f32>(1.0), vec4<f32>(2.0), max(coc, vec4<f32>(0.0))), near_front);
    return LeafQuad(
        offset.x + vec4<f32>(0.0, 1.0, 1.0, 0.0), offset.y + vec4<f32>(1.0, 1.0, 0.0, 0.0),
        inverse, select(abs(coc), max(coc, vec4<f32>(0.0)), near_front), valid * front,
    );
}

// Lens effects on the block: the offsets its pixels are seen at, their
// opacity, and the red and blue share of it that `SHIMMER_TINT` adds.
struct QuadLens {
    x: vec4<f32>,
    y: vec4<f32>,
    opacity: vec4<f32>,
    tint: mat2x4<f32>,
};

fn quad_lens(quad: LeafQuad, coc: vec4<f32>, sign_value: f32, destination: vec2<u32>) -> QuadLens {
    var result = quad_lens_parts(quad, coc, sign_value, destination, true);
    return quad_shimmer(result, quad, coc, sign_value, destination, 1.0);
}

// `quad_lens`, with the barndoors only when `barndoors`, see `non_uniform_parts`.
fn quad_lens_parts(quad: LeafQuad, coc: vec4<f32>, sign_value: f32, destination: vec2<u32>, barndoors: bool) -> QuadLens {
    var result = QuadLens(quad.dx, quad.dy, vec4<f32>(1.0), mat2x4<f32>());
    if !PLAIN_CIRCLE && (lens_flags() & GLOBAL_USE_NON_UNIFORM) != 0u {
        var pupil = QuadLens(quad.dx, quad.dy, vec4<f32>(1.0), mat2x4<f32>());
        if has_coma() && (!coma_splits_channels() || cuts_pupil()) { pupil = quad_coma(destination, quad, quad.dx, quad.dy, sign_value * coc); }
        let v0 = non_uniform_parts(destination, vec2<f32>(quad.dx.x, quad.dy.x), vec2<f32>(pupil.x.x, pupil.y.x), sign_value * coc.x, barndoors);
        let v1 = non_uniform_parts(destination, vec2<f32>(quad.dx.y, quad.dy.y), vec2<f32>(pupil.x.y, pupil.y.y), sign_value * coc.y, barndoors);
        let v2 = non_uniform_parts(destination, vec2<f32>(quad.dx.z, quad.dy.z), vec2<f32>(pupil.x.z, pupil.y.z), sign_value * coc.z, barndoors);
        let v3 = non_uniform_parts(destination, vec2<f32>(quad.dx.w, quad.dy.w), vec2<f32>(pupil.x.w, pupil.y.w), sign_value * coc.w, barndoors);
        result.x += vec4<f32>(v0.offset.x, v1.offset.x, v2.offset.x, v3.offset.x);
        result.y += vec4<f32>(v0.offset.y, v1.offset.y, v2.offset.y, v3.offset.y);
        result.opacity = vec4<f32>(v0.opacity, v1.opacity, v2.opacity, v3.opacity);
        // With axial aberration every channel has its own (`quad_of_channel`).
        if has_coma() && !coma_splits_channels() {
            if has_astigmatism() { pupil = quad_coma(destination, quad, result.x, result.y, sign_value * coc); }
            result.x = pupil.x;
            result.y = pupil.y;
            result.opacity *= pupil.opacity;
        }
    }
    return result;
}

// `block` with the shimmer of the four pixels, or blocks of `side` pixels, of `quad`.
fn quad_shimmer(block: QuadLens, quad: LeafQuad, coc: vec4<f32>, sign_value: f32, destination: vec2<u32>, side: f32) -> QuadLens {
    if !has_shimmer() { return block; }
    let v0 = shimmer_parts(destination, vec2<f32>(quad.dx.x, quad.dy.x), sign_value * coc.x, side);
    let v1 = shimmer_parts(destination, vec2<f32>(quad.dx.y, quad.dy.y), sign_value * coc.y, side);
    let v2 = shimmer_parts(destination, vec2<f32>(quad.dx.z, quad.dy.z), sign_value * coc.z, side);
    let v3 = shimmer_parts(destination, vec2<f32>(quad.dx.w, quad.dy.w), sign_value * coc.w, side);
    let light = vec4<f32>(v0.x, v1.x, v2.x, v3.x);
    let tint = mat2x4<f32>(vec4<f32>(v0.y, v1.y, v2.y, v3.y) / light, vec4<f32>(v0.z, v1.z, v2.z, v3.z) / light);
    return QuadLens(block.x, block.y, block.opacity * light, tint);
}

// What the shimmer adds to each channel of the `weights` of a disc, whose alpha has no tint.
fn channel_tint(weights: vec4<f32>) -> vec4<f32> { return weights - vec4<f32>(weights.w); }

// What a red and a blue tint of one add to `channel`.
fn tint_of_channel(channel: u32) -> vec2<f32> { return vec2<f32>(SHIMMER_TINT[0][channel], SHIMMER_TINT[1][channel]); }

// `weights` of the pixels of `block` for `channel`.
fn quad_tinted(block: QuadLens, weights: vec4<f32>, channel: u32) -> vec4<f32> {
    if !has_shimmer() { return weights; }
    return weights * (vec4<f32>(1.0) + block.tint * tint_of_channel(channel));
}

// `block`, the lens effects on `quad`, with the astigmatism of the side in `front` of the focus or behind it.
fn quad_on_side(quad: LeafQuad, block: QuadLens, front: bool, destination: vec2<u32>) -> QuadLens {
    var result = QuadLens(quad.dx, quad.dy, block.opacity, block.tint);
    for (var pixel = 0u; pixel < 4u; pixel++) {
        let offset = astigmatic_offset(destination, vec2<f32>(quad.dx[pixel], quad.dy[pixel]), front);
        result.x[pixel] += offset.x;
        result.y[pixel] += offset.y;
    }
    return result;
}

// `block`, the lens effects on `quad`, as a channel of the signed radii `radius` sees it where the channels are split.
fn quad_of_channel(quad: LeafQuad, block: QuadLens, radius: vec4<f32>, destination: vec2<u32>) -> QuadLens {
    var result = QuadLens(quad.dx, quad.dy, block.opacity, block.tint);
    if has_astigmatism() { result = quad_on_side(quad, block, radius.x > 0.0, destination); }
    if has_coma() {
        let warped = quad_coma(destination, quad, result.x, result.y, radius);
        result.x = warped.x;
        result.y = warped.y;
        result.opacity *= warped.opacity;
    }
    return result;
}

// Disc weights of the block for the CoC `radius`, like `aperture_weight` of a
// disc with the aperture phase `shift` per pixel of radius.
fn quad_weights(block: QuadLens, radius: vec4<f32>, shift: vec2<f32>, sign_value: f32) -> vec4<f32> {
    let support = max(radius, vec4<f32>(0.5));
    let scale = pixel_aspect_scale();
    let x = block.x * scale.x + shift.x * support;
    let y = block.y * scale.y + shift.y * support;
    let reach = sqrt(x * x + y * y);
    let kernel = clamp(support - reach + 0.5, vec4<f32>(0.0), vec4<f32>(1.0));
    return kernel * block.opacity * spherical_weights(reach, radius * sign_value) / (support * support);
}

// Sum of the stored colours of the block, each channel weighted by its column
// of `weights`.
fn quad_color_channels(node: IntegralNode, weights: mat4x4<f32>, near_front: bool) -> vec4<f32> {
    let uv = quad_uv(node);
    if near_front {
        return vec4<f32>(
            dot(textureGather(0, near_color, linear_sampler, uv), weights[0]), dot(textureGather(1, near_color, linear_sampler, uv), weights[1]),
            dot(textureGather(2, near_color, linear_sampler, uv), weights[2]), dot(textureGather(3, near_color, linear_sampler, uv), weights[3]),
        );
    }
    return vec4<f32>(
        dot(textureGather(0, far_color, linear_sampler, uv), weights[0]), dot(textureGather(1, far_color, linear_sampler, uv), weights[1]),
        dot(textureGather(2, far_color, linear_sampler, uv), weights[2]), dot(textureGather(3, far_color, linear_sampler, uv), weights[3]),
    );
}

// Sum of the stored colours of the block weighted by `weights`.
// `quad_color` of the light that passes the dirt.
fn quad_light(quad: LeafQuad, node: IntegralNode, weights: vec4<f32>, sign_value: f32, destination: vec2<u32>, near_front: bool) -> vec4<f32> {
    if !has_dirt() { return quad_color(node, weights, near_front); }
    return quad_color_channels(node, dirt_quad(quad, mat4x4<f32>(weights, weights, weights, weights), sign_value, destination), near_front);
}

fn quad_color(node: IntegralNode, weights: vec4<f32>, near_front: bool) -> vec4<f32> {
    return quad_color_channels(node, mat4x4<f32>(weights, weights, weights, weights), near_front);
}

// Phase of a disc source per pixel of radius. A bokeh image has none.
fn disc_phase(sign_value: f32) -> vec2<f32> {
    if sign_value <= 0.0 || (!PLAIN_CIRCLE && (lens_flags() & GLOBAL_SIMPLE_DISC) == 0u) { return vec2<f32>(0.0); }
    if (lens_flags() & GLOBAL_INVERSE_FOREGROUND) != 0u && lens.filter_resolution.x > 0u && lens.filter_resolution.y > 0u {
        return 2.0 / vec2<f32>(lens.filter_resolution);
    }
    if !PLAIN_CIRCLE && (lens_flags() & (GLOBAL_USE_NON_UNIFORM | GLOBAL_AXIAL_ABERRATION)) != 0u { return vec2<f32>(0.0); }
    return settings.radius.zw;
}

// Four leaf children of one pixel each.
const QUAD_LEAVES: u32 = 0xf0000001u;

fn is_quad(node: IntegralNode) -> bool {
    return (PLAIN_CIRCLE || (!STREAMED && (lens_flags() & GLOBAL_SIMPLE_DISC) != 0u)) && node.leaves == QUAD_LEAVES;
}

// Weights of the block in the disk integral around `destination`.
fn quad_disk_weights(quad: LeafQuad, block: QuadLens, scale: f32, shift: vec2<f32>, sign_value: f32) -> vec4<f32> {
    let usable = (quad.valid > vec4<f32>(0.0)) & (quad.coc > vec4<f32>(GATHER_MIN_COC));
    return select(vec4<f32>(0.0), quad_weights(block, quad.coc * scale, shift, sign_value), usable) * quad.valid;
}

// Largest CoC of the block that has a weight.
fn quad_reach(quad: LeafQuad, weights: vec4<f32>) -> f32 {
    let reached = select(vec4<f32>(0.0), quad.coc, weights > vec4<f32>(0.0));
    return max(max(reached.x, reached.y), max(reached.z, reached.w));
}

// `weights` of the pixels of `block` for each channel.
fn tinted_weights(block: QuadLens, weights: vec4<f32>) -> mat4x4<f32> {
    return mat4x4<f32>(quad_tinted(block, weights, 0u), quad_tinted(block, weights, 1u), quad_tinted(block, weights, 2u), weights);
}

// Light of the block that passes the dirt, by the `weights` of its pixels for each channel.
fn quad_channels(quad: LeafQuad, node: IntegralNode, weights: mat4x4<f32>, sign_value: f32, destination: vec2<u32>, near_tree: bool) -> vec4<f32> {
    let inverse = quad.inverse_valid;
    let own = mat4x4<f32>(weights[0] * inverse, weights[1] * inverse, weights[2] * inverse, weights[3] * inverse);
    return quad_color_channels(node, dirt_quad(quad, own, sign_value, destination), near_tree);
}

// Contribution of the block to the disk integral around `destination`.
fn quad_disk(quad: LeafQuad, node: IntegralNode, near_tree: bool, destination: vec2<u32>, phase: vec2<f32>) -> LensIntegral {
    var result = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    let sign_value = select(-1.0, 1.0, near_tree);
    let block = quad_lens(quad, quad.coc, sign_value, destination);
    let weights = quad_disk_weights(quad, block, 1.0, phase, sign_value);
    // The colours cost four gathers; most blocks at the disc edge need them.
    if any(weights > vec4<f32>(0.0)) {
        if has_shimmer() {
            let tinted = tinted_weights(block, weights);
            result.premul = quad_channels(quad, node, tinted, sign_value, destination, near_tree);
            result.valid = vec4<f32>(1.0) * tinted;
        } else {
            result.premul = quad_light(quad, node, weights * quad.inverse_valid, sign_value, destination, near_tree);
            result.valid = vec4<f32>(dot(weights, vec4<f32>(1.0)));
        }
        result.presence = vec4<f32>(quad_reach(quad, weights));
    }
    return result;
}

// Occupied and total weight of the block in the potential disc of `radius`, for each channel.
fn quad_potential(quad: LeafQuad, radius: f32, phase: vec2<f32>, destination: vec2<u32>) -> mat2x4<f32> {
    let block = quad_lens(quad, vec4<f32>(radius), 1.0, destination);
    let weights = quad_weights(block, vec4<f32>(radius), phase, 1.0);
    if has_shimmer() {
        let tinted = tinted_weights(block, weights);
        return mat2x4<f32>(quad.valid * tinted, vec4<f32>(1.0) * tinted);
    }
    return mat2x4<f32>(vec4<f32>(dot(weights, quad.valid)), vec4<f32>(dot(weights, vec4<f32>(1.0))));
}

// `quad_disk` with the axial radius of each channel of `channels`.
fn quad_disk_channels(quad: LeafQuad, node: IntegralNode, near_tree: bool, sign_value: f32, destination: vec2<u32>, channels: u32) -> LensIntegral {
    var result = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    let block = quad_lens(quad, quad.coc, sign_value, destination);
    let scales = axial_radii(sign_value) * sign_value;
    var other = block;
    if astigmatism_splits_channels() { other = quad_on_side(quad, block, sign_value <= 0.0, destination); }
    var weights: array<vec4<f32>, 4>;
    for (var channel = 0u; channel < 4u; channel++) {
        let scale = scales[channel];
        if coma_splits_channels() {
            if channel == 3u && scale == scales.y { weights[3] = weights[1]; continue; }
            let own = quad_of_channel(quad, block, quad.coc * (scale * sign_value), destination);
            weights[channel] = quad_disk_weights(quad, own, abs(scale), disc_phase(sign_value * scale), sign_value * scale);
        } else if scale < 0.0 { weights[channel] = quad_disk_weights(quad, other, -scale, disc_phase(sign_value * scale), sign_value * scale); }
        else { weights[channel] = quad_disk_weights(quad, block, scale, disc_phase(sign_value * scale), sign_value * scale); }
        weights[channel] = quad_tinted(block, weights[channel], channel);
    }
    let red = weights[0];
    let green = weights[1];
    let blue = weights[2];
    let alpha = weights[3];
    if any(red + green + blue + alpha > vec4<f32>(0.0)) {
        let mask = channel_mask_vec(channels);
        result.premul = mask * quad_channels(quad, node, mat4x4<f32>(red, green, blue, alpha), sign_value, destination, near_tree);
        let one = vec4<f32>(1.0);
        result.valid = mask * vec4<f32>(dot(red, one), dot(green, one), dot(blue, one), dot(alpha, one));
        result.presence = mask * vec4<f32>(quad_reach(quad, red), quad_reach(quad, green), quad_reach(quad, blue), quad_reach(quad, alpha));
    }
    return result;
}

// `quad_potential` with the axial radius of `channel` for the CoC `coc`.
fn quad_potential_channel(quad: LeafQuad, coc: f32, channel: u32, sign_value: f32, destination: vec2<u32>) -> vec2<f32> {
    let scale = axial_scale(sign_value, channel);
    var block = quad_lens(quad, vec4<f32>(coc), sign_value, destination);
    if splits_channels() { block = quad_of_channel(quad, block, vec4<f32>(coc * scale * sign_value), destination); }
    let weights = quad_tinted(block, quad_weights(block, vec4<f32>(coc * abs(scale)), disc_phase(sign_value * scale), sign_value * scale), channel);
    return vec2<f32>(dot(weights, quad.valid), dot(weights, vec4<f32>(1.0)));
}

// Largest side of a node whose pixels a disc edge weighs in four blocks.
const EDGE_MAX_SIDE: u32 = 16u;
// Smallest radius in pixels of a disc whose edge is weighed in blocks:
// `EDGE_GROUP_MIN_RADIUS_PX` of the host, which adds the deviations to the
// trees. Smaller discs gain less than that costs.
const EDGE_MIN_RADIUS: f32 = 32.0;
// Smallest radius of the disc in sides of such a node, and that of the smallest
// axial channel. With fewer the blocks show as a grid in the error.
const EDGE_MIN_RADIUS_SIDES: f32 = 8.0;
const EDGE_MIN_CHANNEL_SIDES: f32 = 6.0;
// Largest CoC range in pixels of such a node. With barndoors it is smaller:
// the block counts their cut at the mean CoC, and along a straight cut the
// nodes that the range moves it across show as lines in the error.
const EDGE_MAX_COC_RANGE: f32 = 0.25;
const EDGE_MAX_BARNDOOR_COC_RANGE: f32 = 0.05;
// Largest deviation of its colour, relative to the strongest channel.
const EDGE_MAX_VARIATION: f32 = 0.1;
// Largest stretch of such a node by astigmatism.
const EDGE_MAX_STRETCH: f32 = 3.0;
// Share of the pixels of such a node that must be valid.
const EDGE_MIN_VALID: f32 = 0.999;

fn node_side(node: IntegralNode) -> f32 { return f32(node.bounds.z - node.bounds.x); }

// Whether `node` is a square that is small for a disc of `coc`, of a frame whose
// trees carry deviations.
fn is_edge_square(node: IntegralNode, coc: f32, sign_value: f32) -> bool {
    // Coma bends the cut of the barndoors, which the blocks count along a line.
    if STREAMED || (has_coma() && has_barndoors()) || arrayLength(&near_nodes) <= tree_length() || any(pixel_aspect_scale() != vec2<f32>(1.0)) { return false; }
    var smallest = coc;
    if !PLAIN_CIRCLE {
        if (lens_flags() & GLOBAL_SIMPLE_DISC) == 0u { return false; }
        let channels = abs(axial_radii(sign_value));
        smallest *= min(min(channels.x, channels.y), channels.z);
    }
    let extent = node.bounds.zw - node.bounds.xy;
    return extent.x == extent.y && extent.x <= EDGE_MAX_SIDE && countOneBits(extent.x) == 1u
        && coc >= max(EDGE_MIN_RADIUS, EDGE_MIN_RADIUS_SIDES * f32(extent.x))
        && smallest >= EDGE_MIN_CHANNEL_SIDES * f32(extent.x);
}

// Whether a disc edge may weigh node `index` in blocks: its pixels are valid and
// have nearly one CoC and colour. Black nodes stay exact, as their alpha has no
// colour to compare with.
fn is_edge_disk(node: IntegralNode, index: u32, near_tree: bool) -> bool {
    let range = select(EDGE_MAX_COC_RANGE, EDGE_MAX_BARNDOOR_COC_RANGE, has_barndoors());
    if node.coc_max - node.coc_min > range || !is_edge_square(node, node.coc_min, select(-1.0, 1.0, near_tree)) { return false; }
    if node.occupied_area < EDGE_MIN_VALID * node_side(node) * node_side(node) { return false; }
    let color = node.weighted_premul.xyz;
    return node_deviation(index, near_tree) < EDGE_MAX_VARIATION * max(max(color.x, color.y), color.z);
}

// `is_edge_disk` for the potential disc of `radius`, which reads occupancy only.
fn is_edge_potential(node: IntegralNode, radius: f32) -> bool {
    return is_edge_square(node, radius, 1.0)
        && (node.occupied_area <= 0.0 || node.occupied_area >= EDGE_MIN_VALID * node_side(node) * node_side(node));
}

// Mean CoC of the node.
fn edge_coc(node: IntegralNode) -> f32 {
    return clamp(sqrt(node.occupied_area / node.weighted_valid), node.coc_min, node.coc_max);
}

// The centres of the four blocks of the node, seen from `destination`.
fn edge_quad(node: IntegralNode, coc: f32, destination: vec2<u32>) -> LeafQuad {
    let side = 0.5 * node_side(node);
    let offset = vec2<f32>(node.bounds.xy) - vec2<f32>(destination) + 0.5 * (side - 1.0);
    return LeafQuad(
        offset.x + side * vec4<f32>(0.0, 1.0, 1.0, 0.0), offset.y + side * vec4<f32>(1.0, 1.0, 0.0, 0.0),
        vec4<f32>(1.0), vec4<f32>(coc), vec4<f32>(1.0),
    );
}

// Whether each channel needs its own blocks: with axial aberration their offsets or their profiles differ.
fn splits_edges() -> bool {
    return splits_channels() || (has_spherical() && (lens_flags() & GLOBAL_AXIAL_ABERRATION) != 0u);
}

// The four blocks of the node, at their centres, through the lens effects that
// the channels share. The barndoors weigh the pixels of each block they leave
// open.
fn edge_blocks(node: IntegralNode, coc: f32, sign_value: f32, destination: vec2<u32>) -> QuadLens {
    let side = 0.5 * node_side(node);
    let quad = edge_quad(node, coc, destination);
    var result = quad_lens_parts(quad, quad.coc, sign_value, destination, false);
    if has_barndoors() {
        let open = barndoor_blocks(destination, vec2<f32>(quad.dx.x, quad.dy.z) + 0.5 * side, sign_value * coc, node_side(node));
        result.opacity = select(result.opacity * open, open, open < vec4<f32>(0.0));
    }
    if has_spherical() && !splits_edges() { result = spherical_blocks(result, coc, sign_value, node_side(node)); }
    // The shimmer is above zero, so blocks marked as not compact stay marked.
    return quad_shimmer(result, quad, quad.coc, sign_value, destination, side);
}

// `blocks` weighed by the spherical profile at their centres, or marked as not compact (see `are_compact`) where the
// profile changes over a block by more than `SPHERICAL_EDGE_SLOPE` of itself, as it does towards the rim.
fn spherical_blocks(blocks: QuadLens, coc: f32, sign_value: f32, side: f32) -> QuadLens {
    var result = blocks;
    let k = spherical_k(coc * sign_value);
    if k == 0.0 || any(blocks.opacity < vec4<f32>(0.0)) { return result; }
    let shift = disc_phase(sign_value) * coc;
    var profile = vec4<f32>(1.0);
    var smooth_blocks = true;
    for (var block = 0u; block < 4u; block++) {
        let derivatives = spherical_derivatives(length(vec2<f32>(blocks.x[block], blocks.y[block]) + shift) / coc, k);
        smooth_blocks = smooth_blocks && 0.5 * side / coc * abs(derivatives.y) <= SPHERICAL_EDGE_SLOPE * derivatives.x;
        profile[block] = derivatives.x;
    }
    if smooth_blocks { result.opacity *= profile; } else { result.opacity = vec4<f32>(-1.0); }
    return result;
}

// Whether the lens effects keep the blocks of a node of `side` pixels together,
// and the barndoors could count them.
fn are_compact(blocks: QuadLens, side: f32) -> bool {
    if PLAIN_CIRCLE || (lens_flags() & GLOBAL_USE_NON_UNIFORM) == 0u { return true; }
    if any(blocks.opacity < vec4<f32>(0.0)) { return false; }
    let a = vec2<f32>(blocks.x.x - blocks.x.z, blocks.y.x - blocks.y.z);
    let b = vec2<f32>(blocks.x.y - blocks.x.w, blocks.y.y - blocks.y.w);
    return max(dot(a, a), dot(b, b)) <= 0.5 * side * side * EDGE_MAX_STRETCH * EDGE_MAX_STRETCH;
}

// Mean weight of the blocks of a node of `side` pixels in a disc, before the
// division by its area. The edge ramps over a block instead of a pixel.
fn edge_weight(blocks: QuadLens, radius: f32, shift: vec2<f32>, side: f32) -> f32 {
    return 0.25 * dot(edge_kernel(blocks, radius, shift, side), blocks.opacity);
}

// What `SHIMMER_TINT` adds to `edge_weight`.
fn edge_tint(blocks: QuadLens, radius: f32, shift: vec2<f32>, side: f32) -> vec2<f32> {
    if !has_shimmer() { return vec2<f32>(0.0); }
    return 0.25 * ((edge_kernel(blocks, radius, shift, side) * blocks.opacity) * blocks.tint);
}

fn edge_kernel(blocks: QuadLens, radius: f32, shift: vec2<f32>, side: f32) -> vec4<f32> {
    let x = blocks.x + shift.x * radius;
    let y = blocks.y + shift.y * radius;
    return clamp((radius - sqrt(x * x + y * y)) / (0.5 * side) + 0.5, vec4<f32>(0.0), vec4<f32>(1.0));
}

// Contribution of the node, whose blocks are `blocks` at `coc`, to the disk
// integral.
fn edge_disk(node: IntegralNode, blocks: QuadLens, coc: f32, sign_value: f32) -> LensIntegral {
    let weight = edge_weight(blocks, coc, disc_phase(sign_value), node_side(node));
    var result = LensIntegral(node.weighted_premul * weight, vec4<f32>(node.weighted_valid * weight), vec4<f32>(select(0.0, node.coc_max, weight > 0.0)));
    if has_shimmer() {
        let tint = SHIMMER_TINT * edge_tint(blocks, coc, disc_phase(sign_value), node_side(node));
        result.premul += node.weighted_premul * tint;
        result.valid += node.weighted_valid * tint;
    }
    return result;
}

// Occupied and total weight of the node in the potential disc of `radius`, for each channel.
fn edge_potential(node: IntegralNode, blocks: QuadLens, radius: f32) -> mat2x4<f32> {
    let side = node_side(node);
    let areas = vec2<f32>(node.occupied_area, side * side);
    var weights = vec4<f32>(edge_weight(blocks, radius, disc_phase(1.0), side) / (radius * radius));
    if has_shimmer() { weights += SHIMMER_TINT * edge_tint(blocks, radius, disc_phase(1.0), side) / (radius * radius); }
    return mat2x4<f32>(areas.x * weights, areas.y * weights);
}

// `edge_weight` with the axial radius of each channel of `channels` for `coc`,
// relative to the area of the disc of `coc`. Below zero where a channel does
// not keep its blocks together.
fn edge_weights(node: IntegralNode, coc: f32, sign_value: f32, destination: vec2<u32>, channels: u32) -> vec4<f32> {
    let blocks = edge_blocks(node, coc, sign_value, destination);
    let side = node_side(node);
    let scales = axial_radii(sign_value) * sign_value;
    let radii = max(abs(scales) * coc, vec4<f32>(0.5));
    var weights: vec4<f32>;
    if !splits_edges() && !are_compact(blocks, side) { return vec4<f32>(-1.0); }
    if splits_edges() {
        if any(blocks.opacity < vec4<f32>(0.0)) { return vec4<f32>(-1.0); }
        let quad = edge_quad(node, coc, destination);
        for (var channel = 0u; channel < 4u; channel++) {
            if (channels & (1u << channel)) == 0u { continue; }
            let radius = radii[channel] * sign(sign_value * scales[channel]);
            var own = blocks;
            if splits_channels() { own = quad_of_channel(quad, blocks, vec4<f32>(radius), destination); }
            if has_spherical() { own = spherical_blocks(own, radii[channel], sign(radius), side); }
            if !are_compact(own, side) { return vec4<f32>(-1.0); }
            weights[channel] = edge_weight(own, radii[channel], disc_phase(radius), side)
                + dot(tint_of_channel(channel), edge_tint(own, radii[channel], disc_phase(radius), side));
        }
        return weights * (coc * coc) / (radii * radii);
    }
    weights = vec4<f32>(
        edge_weight(blocks, radii.x, disc_phase(sign_value * scales.x), side),
        edge_weight(blocks, radii.y, disc_phase(sign_value * scales.y), side),
        edge_weight(blocks, radii.z, disc_phase(sign_value * scales.z), side),
        edge_weight(blocks, radii.w, disc_phase(sign_value * scales.w), side),
    );
    if has_shimmer() {
        weights += vec4<f32>(
            dot(tint_of_channel(0u), edge_tint(blocks, radii.x, disc_phase(sign_value * scales.x), side)),
            dot(tint_of_channel(1u), edge_tint(blocks, radii.y, disc_phase(sign_value * scales.y), side)),
            dot(tint_of_channel(2u), edge_tint(blocks, radii.z, disc_phase(sign_value * scales.z), side)),
            0.0,
        );
    }
    return channel_mask_vec(channels) * weights * (coc * coc) / (radii * radii);
}

fn circle_tree(destination: vec2<u32>, sign_value: f32, near_tree: bool, potential_radius: f32) -> LensIntegral {
    var result = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    let potential = potential_radius > 0.5;
    if settings.frame.x == 1u && settings.frame.y == 1u {
        let pixel = load_integral_pixel(vec2<u32>(0u), near_tree);
        if potential {
            let weight = aperture_weight(destination, vec2<f32>(0.0), sign_value * potential_radius, 1.0).w;
            result.premul = vec4<f32>(pixel.valid * weight);
            result.valid = vec4<f32>(weight);
        } else if pixel.valid > 0.0 && pixel.coc > 0.5 {
            let weight = aperture_weight(destination, vec2<f32>(0.0), sign_value * pixel.coc, 1.0).w;
            result.premul = pixel.premul * (pixel.valid * weight);
            result.valid = vec4<f32>(pixel.valid * weight);
            if weight > 0.0 { result.presence = vec4<f32>(pixel.coc); }
        }
        return result;
    }
    let count = tree_length();
    var reference = 0u;
    while reference < count {
        let node = load_node(reference, near_tree);
        if !potential && node.weighted_valid <= 0.0 {
            reference = node.subtree_end;
            continue;
        }
        let minimum = select(node.coc_min, potential_radius, potential);
        let maximum = select(node.coc_max, potential_radius, potential);
        let classification = aperture_node_class_for(node.bounds, destination, minimum, maximum, sign_value, 1.0, CHANNEL_MASK, select(node_spread(node, reference, near_tree), potential_spread(node), potential));
        var dirt = vec4<f32>(1.0);
        if has_dirt() && !potential && classification.accept_mask == CHANNEL_MASK {
            dirt = dirt_node(node.bounds, destination, minimum, maximum, sign_value, node_spread(node, reference, near_tree));
        }
        if classification.empty_mask == CHANNEL_MASK {
            reference = node.subtree_end;
        } else if classification.accept_mask == CHANNEL_MASK && dirt.w > 0.0 {
            let coefficient = classification.coefficient.w;
            let tint = channel_tint(classification.coefficient);
            if potential {
                let weight = coefficient / max(potential_radius * potential_radius, 0.25);
                let area = f32((node.bounds.z - node.bounds.x) * (node.bounds.w - node.bounds.y));
                result.premul += vec4<f32>(node.occupied_area * weight);
                result.valid += vec4<f32>(area * weight);
                if has_shimmer() {
                    result.premul += tint * (node.occupied_area / max(potential_radius * potential_radius, 0.25));
                    result.valid += tint * (area / max(potential_radius * potential_radius, 0.25));
                }
            } else {
                result.premul += node.weighted_premul * coefficient * dirt;
                result.valid += vec4<f32>(node.weighted_valid * coefficient);
                if has_shimmer() {
                    result.premul += node.weighted_premul * tint * dirt;
                    result.valid += node.weighted_valid * tint;
                }
                result.presence = max(result.presence, vec4<f32>(node.coc_max));
            }
            reference = node.subtree_end;
        } else {
            var is_edge: bool;
            if potential { is_edge = is_edge_potential(node, potential_radius); }
            else { is_edge = is_edge_disk(node, reference, near_tree); }
            if is_edge {
                let coc = select(edge_coc(node), potential_radius, potential);
                let blocks = edge_blocks(node, coc, sign_value, destination);
                if are_compact(blocks, node_side(node)) {
                    if potential {
                        let weights = edge_potential(node, blocks, coc);
                        result.premul += weights[0];
                        result.valid += weights[1];
                    } else {
                        let group = edge_disk(node, blocks, coc, sign_value);
                        result.premul += group.premul * dirt_even_node(node, vec2<u32>(0u), destination, sign_value);
                        result.valid += group.valid;
                        result.presence = max(result.presence, group.presence);
                    }
                    reference = node.subtree_end;
                    continue;
                }
            }
            // Nodes are preorder-contiguous. Evaluate pixel children here;
            // advancing visits the internal children exactly once.
            if is_quad(node) {
                let quad = load_quad(node, destination, near_tree);
                let phase = disc_phase(sign_value);
                if potential {
                    let weights = quad_potential(quad, potential_radius, phase, destination);
                    result.premul += weights[0];
                    result.valid += weights[1];
                } else {
                    let block = quad_disk(quad, node, near_tree, destination, phase);
                    result.premul += block.premul;
                    result.valid += block.valid;
                    result.presence = max(result.presence, block.presence);
                }
                reference += 1u;
                continue;
            }
            for (var child = 0u; child < 4u; child++) {
                if has_leaf(node, child) {
                    let position = leaf_position(node, child);
                    let distance = vec2<f32>(position) - vec2<f32>(destination);
                    if potential {
                        let weights = aperture_weight(destination, distance, sign_value * potential_radius, 1.0);
                        let weight = weights.w;
                        let metadata = textureLoad(near_metadata, vec2<i32>(position), 0);
                        let valid = clamp(metadata.y, 0.0, 1.0);
                        let coc = metadata.x / max(valid, 1.0e-6);
                        let occupied = valid * smoothstep(1.0, 2.0, max(coc, 0.0));
                        result.premul += vec4<f32>(occupied * weight);
                        result.valid += vec4<f32>(weight);
                        if has_shimmer() {
                            result.premul += occupied * channel_tint(weights);
                            result.valid += channel_tint(weights);
                        }
                    } else {
                        let pixel = load_leaf_meta(position, near_tree);
                        if pixel.valid > 0.0 && pixel.coc > 0.5 {
                            let weights = aperture_weight(destination, distance, sign_value * pixel.coc, 1.0);
                            let weight = weights.w;
                            if weight > 0.0 {
                                let color = load_leaf_color(position, near_tree) * pixel.premul
                                    * dirt_light(destination, distance, sign_value * pixel.coc, 1.0);
                                result.premul += color * (pixel.valid * weight);
                                result.valid += vec4<f32>(pixel.valid * weight);
                                if has_shimmer() {
                                    result.premul += color * (pixel.valid * channel_tint(weights));
                                    result.valid += pixel.valid * channel_tint(weights);
                                }
                                result.presence = max(result.presence, vec4<f32>(pixel.coc));
                            }
                        }
                    }
                }
            }
            reference += 1u;
        }
    }
    return result;
}

struct FusedCircleIntegral {
    front: LensIntegral,
    potential: vec2<f32>,
};

// The ordinary near-front and potential gathers walk the same preorder tree.
// Walk it once while keeping independent subtree skip points for each term.
// The potential term uses the cap radius; the caller consumes it only when
// the exact front presence is that cap, matching the unfused path.
fn integrate_fused_capped_circle(destination: vec2<u32>) -> FusedCircleIntegral {
    var front = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    var potential = vec2<f32>(0.0);
    let cap = settings.radius.x;
    if settings.frame.x == 1u && settings.frame.y == 1u {
        let pixel = load_integral_pixel(vec2<u32>(0u), true);
        let weight = aperture_weight(destination, vec2<f32>(0.0), cap, 1.0).x;
        potential = vec2<f32>(pixel.valid * weight, weight);
        if pixel.valid > 0.0 && pixel.coc > 0.5 {
            let front_weight = aperture_weight(destination, vec2<f32>(0.0), pixel.coc, 1.0).x;
            front.premul = pixel.premul * (pixel.valid * front_weight);
            front.valid = vec4<f32>(pixel.valid * front_weight);
            if front_weight > 0.0 { front.presence = vec4<f32>(pixel.coc); }
        }
        return FusedCircleIntegral(front, potential);
    }

    let count = tree_length();
    var reference = 0u;
    var front_skip_end = 0u;
    var potential_skip_end = 0u;
    while reference < count {
        let node = load_node(reference, true);
        let subtree_end = node.subtree_end;
        var front_active = reference >= front_skip_end;
        var potential_active = reference >= potential_skip_end;
        var front_class = NodeClass(0u, 0u, vec4<f32>(0.0));
        var front_class_valid = false;

        if front_active && node.weighted_valid <= 0.0 {
            front_skip_end = subtree_end;
            front_active = false;
        }
        if front_active {
            front_class = aperture_node_class(
                node.bounds, destination, node.coc_min, node.coc_max, 1.0, 1.0,
            );
            front_class_valid = true;
            if front_class.empty_mask == CHANNEL_MASK {
                front_skip_end = subtree_end;
                front_active = false;
            } else if front_class.accept_mask == CHANNEL_MASK {
                let coefficient = front_class.coefficient.x;
                front.premul += node.weighted_premul * coefficient;
                front.valid += vec4<f32>(node.weighted_valid * coefficient);
                front.presence = max(front.presence, vec4<f32>(node.coc_max));
                front_skip_end = subtree_end;
                front_active = false;
            }
        }

        if potential_active {
            var potential_class = NodeClass(0u, 0u, vec4<f32>(0.0));
            if front_class_valid && node.coc_min == cap && node.coc_max == cap {
                potential_class = front_class;
            } else {
                potential_class = aperture_node_class(
                    node.bounds, destination, cap, cap, 1.0, 1.0,
                );
            }
            if potential_class.empty_mask == CHANNEL_MASK {
                potential_skip_end = subtree_end;
                potential_active = false;
            } else if potential_class.accept_mask == CHANNEL_MASK {
                let weight = potential_class.coefficient.x / max(cap * cap, 0.25);
                let area = f32((node.bounds.z - node.bounds.x) * (node.bounds.w - node.bounds.y));
                potential.x += node.occupied_area * weight;
                potential.y += area * weight;
                potential_skip_end = subtree_end;
                potential_active = false;
            }
        }

        if !front_active && !potential_active {
            reference = min(front_skip_end, potential_skip_end);
            continue;
        }

        if front_active && is_edge_disk(node, reference, true) {
            let coc = edge_coc(node);
            let group = edge_disk(node, edge_blocks(node, coc, 1.0, destination), coc, 1.0);
            front.premul += group.premul;
            front.valid += group.valid;
            front.presence = max(front.presence, group.presence);
            front_skip_end = subtree_end;
            front_active = false;
        }
        if potential_active && is_edge_potential(node, cap) {
            let weights = edge_potential(node, edge_blocks(node, cap, 1.0, destination), cap);
            potential += vec2<f32>(weights[0].w, weights[1].w);
            potential_skip_end = subtree_end;
            potential_active = false;
        }
        if !front_active && !potential_active {
            reference = min(front_skip_end, potential_skip_end);
            continue;
        }
        if is_quad(node) {
            let quad = load_quad(node, destination, true);
            let phase = disc_phase(1.0);
            if front_active {
                let block = quad_disk(quad, node, true, destination, phase);
                front.premul += block.premul;
                front.valid += block.valid;
                front.presence = max(front.presence, block.presence);
            }
            if potential_active {
                let weights = quad_potential(quad, cap, phase, destination);
                potential += vec2<f32>(weights[0].w, weights[1].w);
            }
            reference += 1u;
            continue;
        }
        for (var child = 0u; child < 4u; child++) {
            if has_leaf(node, child) {
                let position = leaf_position(node, child);
                let distance = vec2<f32>(position) - vec2<f32>(destination);
                let pixel = load_leaf_meta(position, true);
                var front_weight = 0.0;
                var have_front_weight = false;
                if front_active && pixel.valid > 0.0 && pixel.coc > 0.5 {
                    front_weight = aperture_weight(destination, distance, pixel.coc, 1.0).x;
                    have_front_weight = true;
                    if front_weight > 0.0 {
                        front.premul += load_leaf_color(position, true) * pixel.premul * (pixel.valid * front_weight);
                        front.valid += vec4<f32>(pixel.valid * front_weight);
                        front.presence = max(front.presence, vec4<f32>(pixel.coc));
                    }
                }
                if potential_active {
                    var weight = 0.0;
                    if have_front_weight && pixel.coc == cap {
                        weight = front_weight;
                    } else {
                        weight = aperture_weight(destination, distance, cap, 1.0).x;
                    }
                    potential.x += pixel.occupied * weight;
                    potential.y += weight;
                }
            }
        }
        reference += 1u;
    }
    return FusedCircleIntegral(front, potential);
}

// Image apertures without lens effects.
fn is_image_aperture() -> bool {
    return !PLAIN_CIRCLE && (lens_flags() & (GLOBAL_SIMPLE_DISC | GLOBAL_USE_NON_UNIFORM | GLOBAL_AXIAL_ABERRATION)) == 0u;
}

// Image apertures whose only lens effect is axial aberration.
fn is_axial_image_aperture() -> bool {
    return !PLAIN_CIRCLE && (lens_flags() & (GLOBAL_SIMPLE_DISC | GLOBAL_USE_NON_UNIFORM | GLOBAL_AXIAL_ABERRATION)) == GLOBAL_AXIAL_ABERRATION;
}

// Scale of each channel's radius to the CoC on the side of `sign_value`.
fn image_scales(sign_value: f32) -> vec4<f32> {
    return axial_radii(sign_value) * sign_value;
}

// Whether `image_channels` integrates the side of `sign_value`. An axial scale
// below zero turns the aperture over, which the grouped weights do not.
fn walks_image(sign_value: f32) -> bool {
    return is_image_aperture() || (is_axial_image_aperture() && all(image_scales(sign_value) > vec4<f32>(0.0)));
}

// `image_tree` for every channel, one walk per distinct axial scale: each channel is the image aperture at its own
// scale of the CoC.
fn image_channels(destination: vec2<u32>, sign_value: f32, near_tree: bool, potential_radius: f32) -> LensIntegral {
    if !is_axial_image_aperture() { return image_tree(destination, sign_value, near_tree, potential_radius, 1.0, CHANNEL_MASK); }
    var result = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    let scales = image_scales(sign_value);
    var pending = CHANNEL_MASK;
    while pending != 0u {
        let scale = component(scales, firstTrailingBit(pending));
        let same = channel_bits(scales == vec4<f32>(scale)) & pending;
        let walk = image_tree(destination, sign_value, near_tree, potential_radius, scale, same);
        result.premul += walk.premul;
        result.valid += walk.valid;
        result.presence = max(result.presence, walk.presence);
        pending &= ~same;
    }
    return result;
}

// Pixels of a tile take the same path through the tree, decided for the whole
// tile: pixels that each take their own path cost a third to a half more on
// Metal, without any difference in the output.
const IMAGE_TILE: u32 = 8u;
// Layers of `aperture` that hold the mean weight of a 2^n pixel square node,
// and after them the deviation of the weights in it.
const GROUP_LEVELS: u32 = 5u;
// Largest share of a result that aggregating one node may be off by.
const GROUP_TOLERANCE: f32 = 1.0e-5;
// Largest deviation of the weights in an aggregated node above 2x2 pixels,
// relative to the mean aperture weight: the mean weight of a 2x2 node is exact,
// that of larger nodes is interpolated and off most at hard aperture edges.
const GROUP_MAX_DEVIATION: f32 = 0.06;
// Largest shift in pixels of the aperture over a node that the CoC range of
// the node may cause: its pixels share one mean radius.
const GROUP_MAX_SKEW: f32 = 0.5;
// Darkest reference the relative tolerance applies to.
const GROUP_REFERENCE_FLOOR: f32 = 0.01;
// Squares along each side of a node across an aperture edge that are weighed apart.
const EDGE_SQUARES: u32 = 4u;

// What one tile needs to decide whether nodes may be aggregated.
struct ImageGroups {
    enabled: bool,
    mean_weight: f32,
    last_lod: f32,
    reference: f32,
};

// Strongest channel of the mean colour around `position` at the scale of its
// blur.
fn image_reference(position: vec2<u32>, near_tree: bool) -> f32 {
    let count = tree_length();
    var index = 0u;
    while index < count {
        let node = load_node(index, near_tree);
        if any(position < node.bounds.xy) || any(position >= node.bounds.zw) {
            index = node.subtree_end;
            continue;
        }
        index += 1u;
        if f32(node.bounds.z - node.bounds.x) <= max(node.coc_max, 2.0) || node.subtree_end == index {
            let color = node.weighted_premul.xyz / max(node.weighted_valid, 1.0e-12);
            return max(max(max(color.x, color.y), color.z), GROUP_REFERENCE_FLOOR);
        }
    }
    return GROUP_REFERENCE_FLOOR;
}

fn image_groups(tile: vec2<u32>, near_tree: bool, potential: bool) -> ImageGroups {
    var groups = ImageGroups(false, 0.0, 0.0, 1.0);
    if textureNumLayers(aperture) <= 2u * GROUP_LEVELS || lens.filter_resolution.x != lens.filter_resolution.y || any(pixel_aspect_scale() != vec2<f32>(1.0)) { return groups; }
    let last_level = textureNumLevels(aperture) - 1u;
    let mean = textureLoad(aperture, vec2<i32>(0), 0, i32(last_level));
    groups.mean_weight = max(max(mean.x, mean.y), max(mean.z, mean.w)) * 4.0 / PI;
    groups.last_lod = f32(last_level);
    groups.enabled = groups.mean_weight > 0.0;
    if !potential { groups.reference = image_reference(min(tile + vec2<u32>(IMAGE_TILE / 2u), settings.frame.xy - vec2<u32>(1u)), near_tree); }
    return groups;
}

// Mip of a group layer that covers a pixel of `texels` aperture texels, at least one. Between two mips the averaged area
// grows with the square of the scale, the mip blend linearly.
fn square_lod(texels: f32) -> f32 {
    let lod = log2(texels);
    return floor(lod) + (exp2(2.0 * fract(lod)) - 1.0) / 3.0;
}

// Mean aperture weight of a square of `side` pixels around `uv`; `texels` is the
// size of a pixel in aperture texels.
fn image_square_weight(uv: vec2<f32>, side: u32, texels: f32) -> vec4<f32> {
    let lod = log2(texels);
    if side == 1u { return aperture_texel(uv, 0, max(lod, 0.0)); }
    let level = firstTrailingBit(side);
    if texels >= 1.0 {
        return aperture_texel(uv, level, square_lod(texels));
    }
    // The aperture is magnified: blend the two squares around this one so that
    // the spread of the averaged positions is kept.
    let spread = (f32(side * side) - 1.0) * texels * texels + 1.0;
    let lower = u32(floor(0.5 * log2(spread)));
    let base = exp2(2.0 * f32(lower));
    return mix(
        aperture_texel(uv, lower, 0.0),
        aperture_texel(uv, min(lower + 1u, GROUP_LEVELS), 0.0),
        (spread - base) / (3.0 * base),
    );
}

// Mean aperture weight of a square node of `side` pixels of one radius whose
// centre lies at `uv`, from its four quarters: exact for 2x2 pixels.
fn image_mean_weight(uv: vec2<f32>, side: u32, radius: f32, texels: f32) -> vec4<f32> {
    let offset = 0.125 * f32(side) / radius;
    return 0.25 * (image_square_weight(uv + vec2<f32>(-offset, -offset), side / 2u, texels)
        + image_square_weight(uv + vec2<f32>(offset, -offset), side / 2u, texels)
        + image_square_weight(uv + vec2<f32>(-offset, offset), side / 2u, texels)
        + image_square_weight(uv + vec2<f32>(offset, offset), side / 2u, texels));
}

// Deviation of the aperture weights in a node of `side` pixels seen from any
// pixel of a tile, or a negative value when the aperture has no bound for it.
// `uv` is the node centre seen from the tile centre and `skew` how far the CoC
// range of the node moves it.
fn image_weight_deviation(uv: vec2<f32>, side: f32, skew: f32, texels: f32, last_lod: f32) -> f32 {
    // The coarser mip, where a group covers at least as many pixels.
    let lod = ceil(max(log2(texels), 0.0));
    if lod > last_lod { return -1.0; }
    let covered = (side + f32(IMAGE_TILE - 1u) + skew) * min(texels, 1.0);
    let level = max(u32(ceil(log2(covered) - 0.01)), 1u);
    if level > GROUP_LEVELS { return -1.0; }
    return textureSampleLevel(aperture, linear_sampler, uv, GROUP_LEVELS + level, lod).x;
}

// Whether `image_tree` may weigh node `index`, which lies across the edge of
// the disc or of the aperture inside it, with its mean aperture weight, as the
// plain disc weighs such nodes in blocks: a small square whose pixels are valid
// and have nearly one CoC and colour, or for a potential disc of
// `potential_radius` are all occupied or none.
fn is_image_edge(node: IntegralNode, index: u32, near_tree: bool, potential_radius: f32, scale: f32) -> bool {
    let extent = node.bounds.zw - node.bounds.xy;
    let side = f32(extent.x);
    let area = side * side;
    if extent.x != extent.y || extent.x > EDGE_MAX_SIDE || countOneBits(extent.x) != 1u { return false; }
    if potential_radius > 0.5 {
        return potential_radius * scale >= EDGE_MIN_RADIUS_SIDES * side
            && (node.occupied_area <= 0.0 || node.occupied_area >= EDGE_MIN_VALID * area);
    }
    if (node.coc_max - node.coc_min) * scale > EDGE_MAX_COC_RANGE || node.coc_min * scale < EDGE_MIN_RADIUS_SIDES * side { return false; }
    if node.occupied_area < EDGE_MIN_VALID * area { return false; }
    let color = node.weighted_premul.xyz;
    return node_deviation(index, near_tree) < EDGE_MAX_VARIATION * max(max(color.x, color.y), color.z);
}

// Mean aperture weight of a square node of `side` pixels across an edge of the aperture, whose centre lies `middle` from
// the destination, through a disc of `radius`. It takes at most 4x4 squares of one read each, so it is exact up to 4x4
// pixels; a read per pixel of larger nodes cost a fifth of the frame. The groups of a magnified aperture are off by a
// percent at a hard edge, so there every pixel is read.
fn image_edge_weight(middle: vec2<f32>, side: u32, radius: f32, texels: f32, turn: f32) -> vec4<f32> {
    let count = select(min(side, EDGE_SQUARES), side, texels < 1.0);
    let square = side / count;
    let level = firstTrailingBit(square);
    let lod = select(square_lod(texels), max(log2(texels), 0.0), level == 0u);
    let first = middle - 0.5 * f32(side - square);
    var sum = vec4<f32>(0.0);
    for (var y = 0u; y < count; y++) {
        for (var x = 0u; x < count; x++) {
            let uv = vec2<f32>(0.5) + turn * (first + f32(square) * vec2<f32>(f32(x), f32(y))) / (2.0 * radius);
            let normalized = 2.0 * uv - vec2<f32>(1.0);
            // The exact walk clips its samples to the disc, and so do the group layers; the aperture itself is not.
            if level > 0u || dot(normalized, normalized) < 1.0 { sum += aperture_texel(uv, level, lod); }
        }
    }
    return sum / f32(count * count);
}

// Contribution of one pixel to `image_tree` for the channels of `mask`, whose
// radius is `scale` times the CoC.
fn image_leaf(position: vec2<u32>, destination: vec2<u32>, sign_value: f32, near_tree: bool, potential_radius: f32, scale: f32, mask: u32) -> LensIntegral {
    if potential_radius > 0.5 {
        return potential_leaf(position, vec2<u32>(0u), destination, potential_radius, sign_value, mask);
    }
    var result = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    let pixel = load_leaf_meta(position, near_tree);
    if pixel.valid > 0.0 && pixel.coc > 0.5 {
        let distance = vec2<f32>(position) - vec2<f32>(destination);
        var weights: vec4<f32>;
        if is_axial_image_aperture() {
            // One sample at the radius of these channels, where `aperture_weight` takes one per channel.
            let radius = sign_value * pixel.coc * scale;
            weights = aperture_sample(radius, distance, 1.0) / max(radius * radius, 0.25) * channel_mask_vec(mask) * pixel.valid;
        } else {
            weights = aperture_weight(destination, distance, sign_value * pixel.coc, 1.0) * pixel.valid;
        }
        result.premul = load_leaf_color(position, near_tree) * pixel.premul * weights
            * dirt_light(destination, distance, sign_value * pixel.coc, 1.0);
        result.valid = weights;
        result.presence = select(vec4<f32>(0.0), vec4<f32>(pixel.coc), weights > vec4<f32>(0.0));
    }
    return result;
}

// `integrate_disk`, or with a potential radius `integrate_potential`, for image
// apertures. A node is aggregated with its mean aperture weight when the error
// of that, at most the deviation of its pixels times that of the weights, is
// below `GROUP_TOLERANCE` of the result, or when it lies across an edge of the
// aperture and `is_image_edge`: an aperture edge inside the disc, such as a
// blade's, took such nodes down to their pixels at three times the cost. Only the channels of `mask` are integrated, through
// an aperture of `scale` times the CoC; the node CoCs and `potential_radius`
// stay unscaled.
fn image_tree(destination: vec2<u32>, sign_value: f32, near_tree: bool, potential_radius: f32, scale: f32, mask: u32) -> LensIntegral {
    var result = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    let potential = potential_radius > 0.5;
    let channels = channel_mask_vec(mask);
    // The node weights hold one over the squared CoC; a channel's own radius divides by its square.
    let inverse_scale = 1.0 / (scale * scale);
    let resolution = f32(min(lens.filter_resolution.x, lens.filter_resolution.y));
    let tile = destination / IMAGE_TILE * IMAGE_TILE;
    let tile_low = vec2<f32>(tile);
    let tile_high = tile_low + f32(IMAGE_TILE - 1u);
    let tile_center = 0.5 * (tile_low + tile_high);
    let groups = image_groups(tile, near_tree, potential);
    let share = GROUP_TOLERANCE * PI * groups.mean_weight * select(1.0, potential_radius * potential_radius, potential) * scale * scale;
    let turn = aperture_turn(sign_value);
    let count = tree_length();
    var reference = 0u;
    while reference < count {
        let node = load_node(reference, near_tree);
        let coc_min = select(node.coc_min, potential_radius, potential) * scale;
        let coc_max = select(node.coc_max, potential_radius, potential) * scale;
        let node_low = vec2<f32>(node.bounds.xy);
        let node_high = vec2<f32>(node.bounds.zw - vec2<u32>(1u));
        let lo = node_low - tile_high;
        let hi = node_high - tile_low;
        let closest = max(max(lo, vec2<f32>(0.0)), -hi);
        let support = max(coc_max, 0.5) + 0.01;
        if (!potential && node.weighted_valid <= 0.0) || dot(closest, closest) >= support * support {
            reference = node.subtree_end;
            continue;
        }
        let farthest = max(abs(lo), abs(hi));
        let extent = node.bounds.zw - node.bounds.xy;
        if groups.enabled && coc_min > 0.5 && dot(farthest, farthest) < coc_min * coc_min && extent.x == extent.y && extent.x <= (1u << GROUP_LEVELS) && countOneBits(extent.x) == 1u {
            var radius = potential_radius * scale;
            if !potential { radius = clamp(sqrt(node.occupied_area / node.weighted_valid) * scale, coc_min, coc_max); }
            let texels = resolution / (2.0 * radius);
            let node_center = 0.5 * (node_low + node_high);
            let offset = node_center - tile_center;
            let skew = length(offset) * (coc_max - coc_min) / coc_min;
            let deviation = image_weight_deviation(
                vec2<f32>(0.5) + turn * offset / (2.0 * radius), f32(extent.x),
                skew, texels, groups.last_lod,
            );
            if skew <= GROUP_MAX_SKEW && deviation >= 0.0 && (extent.x == 2u || deviation <= GROUP_MAX_DEVIATION * groups.mean_weight) {
                let area = f32(extent.x * extent.y);
                var spread: f32;
                if potential {
                    spread = sqrt(max(node.occupied_area * (area - node.occupied_area), 0.0));
                } else {
                    // Bhatia-Davis bound of the validity weights.
                    let mean = node.weighted_valid / area;
                    let high = 1.0 / (node.coc_min * node.coc_min);
                    let covered = mean * node.coc_max * node.coc_max >= 0.9999;
                    let low = select(0.0, 1.0 / (node.coc_max * node.coc_max), covered);
                    spread = area * sqrt(max((high - mean) * (mean - low), 0.0)) + node_deviation(reference, near_tree) / groups.reference;
                }
                var dirt = vec4<f32>(1.0);
                if has_dirt() && !potential {
                    dirt = dirt_node(node.bounds, destination, node.coc_min, node.coc_max, sign_value, node_spread(node, reference, near_tree));
                }
                if deviation * spread <= share && dirt.w > 0.0 {
                    let middle = node_center - vec2<f32>(destination);
                    let weight = image_mean_weight(vec2<f32>(0.5) + turn * middle / (2.0 * radius), extent.x, radius, texels) * channels;
                    if potential {
                        let inverse = 1.0 / (radius * radius);
                        result.premul += node.occupied_area * inverse * weight;
                        result.valid += area * inverse * weight;
                    } else {
                        result.premul += node.weighted_premul * weight * inverse_scale * dirt;
                        result.valid += node.weighted_valid * weight * inverse_scale;
                        result.presence = max(result.presence, select(vec4<f32>(0.0), vec4<f32>(node.coc_max), weight > vec4<f32>(0.0)));
                    }
                    reference = node.subtree_end;
                    continue;
                }
            }
        }
        if groups.enabled && is_image_edge(node, reference, near_tree, potential_radius, scale) {
            var radius = potential_radius * scale;
            if !potential { radius = clamp(sqrt(node.occupied_area / node.weighted_valid) * scale, coc_min, coc_max); }
            let middle = 0.5 * (node_low + node_high) - vec2<f32>(destination);
            let weight = image_edge_weight(middle, extent.x, radius, resolution / (2.0 * radius), turn) * channels;
            if potential {
                let inverse = 1.0 / (radius * radius);
                result.premul += node.occupied_area * inverse * weight;
                result.valid += f32(extent.x * extent.y) * inverse * weight;
            } else {
                result.premul += node.weighted_premul * weight * inverse_scale
                    * dirt_even_node(node, vec2<u32>(0u), destination, sign_value);
                result.valid += node.weighted_valid * weight * inverse_scale;
                result.presence = max(result.presence, select(vec4<f32>(0.0), vec4<f32>(node.coc_max), weight > vec4<f32>(0.0)));
            }
            reference = node.subtree_end;
            continue;
        }
        for (var child = 0u; child < 4u; child++) {
            if has_leaf(node, child) {
                let leaf = image_leaf(leaf_position(node, child), destination, sign_value, near_tree, potential_radius, scale, mask);
                result.premul += leaf.premul;
                result.valid += leaf.valid;
                result.presence = max(result.presence, leaf.presence);
            }
        }
        reference += 1u;
    }
    return result;
}

// `origin` and `extent` place the bound tree and layer textures in the
// coordinates of `destination`: the whole frame for a block gather, one source
// chunk for a streamed one.
fn integrate_disk(destination: vec2<u32>, sign_value: f32, search_radius: f32, near_tree: bool, origin: vec2<u32>, extent: vec2<u32>) -> LensIntegral {
    var result = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    let frame = extent;
    if frame.x == 0u || frame.y == 0u { return result; }
    if PLAIN_CIRCLE || (!STREAMED && (lens_flags() & (GLOBAL_SIMPLE_DISC | GLOBAL_AXIAL_ABERRATION)) == GLOBAL_SIMPLE_DISC && (frame.x > 1u || frame.y > 1u)) {
        return circle_tree(destination, sign_value, near_tree, 0.0);
    }
    if frame.x == 1u && frame.y == 1u {
        return disk_leaf(vec2<u32>(0u), origin, destination, sign_value, search_radius, near_tree, CHANNEL_MASK);
    }
    if !STREAMED && walks_image(sign_value) { return image_channels(destination, sign_value, near_tree, 0.0); }
    // Stackless preorder walk: `skip` holds, per channel, the end of the
    // subtree that channel has already settled. A private stack costs every
    // pixel of the gather its register budget.
    let node_count = tree_length();
    var skip = vec4<u32>(0u);
    var reference = 0u;
    while reference < node_count {
        let node = load_node(reference, near_tree);
        let subtree_end = node.subtree_end;
        if node.weighted_valid <= 0.0 {
            reference = subtree_end;
            continue;
        }
        let active_mask = active_channels(reference, skip);
        var classification = aperture_node_class_for(node.bounds + vec4<u32>(origin, origin), destination, node.coc_min, node.coc_max, sign_value, search_radius, CHANNEL_MASK, node_spread(node, reference, near_tree));
        var dirt = vec4<f32>(1.0);
        if has_dirt() && classification.accept_mask != 0u {
            dirt = dirt_node(node.bounds + vec4<u32>(origin, origin), destination, node.coc_min, node.coc_max, sign_value, node_spread(node, reference, near_tree));
            if dirt.w <= 0.0 { classification.accept_mask = 0u; }
        }
        let active_after_empty = active_mask & ~classification.empty_mask;
        let descend = active_after_empty & ~classification.accept_mask;
        let accepted = active_after_empty & classification.accept_mask;
        let accepted_weights = classification.coefficient * channel_mask_vec(accepted);
        result.premul += node.weighted_premul * accepted_weights * dirt;
        result.valid += vec4<f32>(node.weighted_valid) * accepted_weights;
        result.presence = max(result.presence, select(vec4<f32>(0.0), vec4<f32>(node.coc_max), accepted_weights > vec4<f32>(0.0)));
        if descend == 0u {
            reference = subtree_end;
            continue;
        }
        if is_edge_disk(node, reference, near_tree) {
            let coc = edge_coc(node);
            let weights = edge_weights(node, coc, sign_value, destination, descend);
            if weights.x >= 0.0 {
                result.premul += node.weighted_premul * weights * dirt_even_node(node, origin, destination, sign_value);
                result.valid += node.weighted_valid * weights;
                result.presence = max(result.presence, select(vec4<f32>(0.0), vec4<f32>(node.coc_max), weights > vec4<f32>(0.0)));
                reference = subtree_end;
                continue;
            }
        }
        skip = settle_channels(skip, active_mask & ~descend, subtree_end);
        if is_quad(node) {
            let block = quad_disk_channels(load_quad(node, destination, near_tree), node, near_tree, sign_value, destination, descend);
            result.premul += block.premul;
            result.valid += block.valid;
            result.presence = max(result.presence, block.presence);
            reference += 1u;
            continue;
        }
        for (var child = 0u; child < 4u; child++) {
            if has_leaf(node, child) {
                let leaf_result = disk_leaf(leaf_position(node, child), origin, destination, sign_value, search_radius, near_tree, descend);
                result.premul += leaf_result.premul;
                result.valid += leaf_result.valid;
                result.presence = max(result.presence, leaf_result.presence);
            }
        }
        reference += 1u;
    }
    return result;
}

// Channels of `active_mask` order that have not settled the subtree holding
// the preorder node `reference`; see `settle_channels`.
fn active_channels(reference: u32, skip: vec4<u32>) -> u32 {
    let open = vec4<u32>(reference) >= skip;
    return channel_bits(open);
}

// Returns `skip` with the channels of `settled` skipping to `subtree_end`.
fn settle_channels(skip: vec4<u32>, settled: u32, subtree_end: u32) -> vec4<u32> {
    return select(skip, vec4<u32>(subtree_end), channel_mask_vec(settled) > vec4<f32>(0.0));
}

// Contribution of the prepared pixel at `position` of the tree at `origin` to the channels of
// `active_mask` of the disk integral around `destination`.
fn disk_leaf(position: vec2<u32>, origin: vec2<u32>, destination: vec2<u32>, sign_value: f32, search_radius: f32, near_tree: bool, active_mask: u32) -> LensIntegral {
    var result = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    let pixel = load_integral_pixel(position, near_tree);
    if pixel.valid > 0.0 && pixel.coc > 0.5 {
        let weights = aperture_weight(destination, vec2<f32>(position + origin) - vec2<f32>(destination), sign_value * pixel.coc, search_radius);
        let active_weights = weights * channel_mask_vec(active_mask);
        result.premul = pixel.premul * pixel.valid * active_weights
            * dirt_light(destination, vec2<f32>(position + origin) - vec2<f32>(destination), sign_value * pixel.coc, 1.0);
        result.valid = vec4<f32>(pixel.valid) * active_weights;
        result.presence = select(vec4<f32>(0.0), vec4<f32>(pixel.coc), active_weights > vec4<f32>(0.0));
    }
    return result;
}

// Largest CoC of the front sources that reach a pixel, in any channel: the radius of its potential disc. Axial
// aberration lets each colour reach other sources, but one radius serves them all: a disc per colour took up to four
// times as long, for a difference on single pixels where a foreground edge comes into reach.
fn potential_radius_of(front: LensIntegral) -> f32 {
    return max(max(front.presence.x, front.presence.y), max(front.presence.z, front.presence.w));
}

// Occupied (`premul`) and total weight (`valid`) of the near pixels in a disc of CoC `radius` around `destination`.
fn integrate_potential(destination: vec2<u32>, radius: f32, sign_value: f32, origin: vec2<u32>, extent: vec2<u32>) -> LensIntegral {
    var result = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    if extent.x == 0u || extent.y == 0u || radius <= 0.5 { return result; }
    let single = extent.x == 1u && extent.y == 1u;
    if PLAIN_CIRCLE || (!STREAMED && !single && (lens_flags() & (GLOBAL_SIMPLE_DISC | GLOBAL_AXIAL_ABERRATION)) == GLOBAL_SIMPLE_DISC) {
        return circle_tree(destination, sign_value, true, radius);
    }
    if single { return potential_leaf(vec2<u32>(0u), origin, destination, radius, sign_value, CHANNEL_MASK); }
    if !STREAMED && walks_image(sign_value) { return image_channels(destination, sign_value, true, radius); }
    // Stackless like `integrate_disk`.
    let inverse_area = 1.0 / (radius * radius);
    let node_count = tree_length();
    var skip = vec4<u32>(0u);
    var reference = 0u;
    while reference < node_count {
        let node = load_node(reference, true);
        let subtree_end = node.subtree_end;
        let active_mask = active_channels(reference, skip);
        let area = f32((node.bounds.z - node.bounds.x) * (node.bounds.w - node.bounds.y));
        let classification = aperture_node_class_for(node.bounds + vec4<u32>(origin, origin), destination, radius, radius, sign_value, 1.0, CHANNEL_MASK, potential_spread(node));
        let reached = active_mask & ~classification.empty_mask;
        let accepted = classification.coefficient * inverse_area * channel_mask_vec(reached & classification.accept_mask);
        result.premul += node.occupied_area * accepted;
        result.valid += area * accepted;
        let descend = reached & ~classification.accept_mask;
        if descend == 0u {
            reference = subtree_end;
            continue;
        }
        if is_edge_potential(node, radius) {
            let weights = edge_weights(node, radius, sign_value, destination, descend) * inverse_area;
            if weights.x >= 0.0 {
                result.premul += node.occupied_area * weights;
                result.valid += area * weights;
                reference = subtree_end;
                continue;
            }
        }
        skip = settle_channels(skip, active_mask & ~descend, subtree_end);
        if is_quad(node) {
            let quad = load_quad(node, destination, true);
            for (var channel = 0u; channel < 4u; channel++) {
                if (descend & (1u << channel)) != 0u {
                    let weights = quad_potential_channel(quad, radius, channel, sign_value, destination);
                    result.premul = with_added_component(result.premul, channel, weights.x);
                    result.valid = with_added_component(result.valid, channel, weights.y);
                }
            }
            reference += 1u;
            continue;
        }
        for (var child = 0u; child < 4u; child++) {
            if has_leaf(node, child) {
                let leaf_result = potential_leaf(leaf_position(node, child), origin, destination, radius, sign_value, descend);
                result.premul += leaf_result.premul;
                result.valid += leaf_result.valid;
            }
        }
        reference += 1u;
    }
    return result;
}

// Whether every near pixel that the potential disc of `radius` weighs is fully
// occupied, so that its occupancy is one whatever the weights. Walks the near
// tree without lens weights: occupied nodes and nodes outside the disc end
// their subtree; any other node it would weigh ends the walk.
fn potential_fully_occupied(destination: vec2<u32>, radius: f32) -> bool {
    let count = tree_length();
    var reference = 0u;
    while reference < count {
        let node = load_node(reference, true);
        let area = f32((node.bounds.z - node.bounds.x) * (node.bounds.w - node.bounds.y));
        if node.occupied_area >= area {
            reference = node.subtree_end;
            continue;
        }
        let classification = aperture_node_class(node.bounds, destination, radius, radius, 1.0, 1.0);
        if classification.empty_mask == CHANNEL_MASK {
            reference = node.subtree_end;
        } else if classification.accept_mask == CHANNEL_MASK || is_quad(node) || (node.leaves >> 28u) != 0u {
            return false;
        } else {
            reference += 1u;
        }
    }
    return true;
}

// Potential-disc terms of the near pixel at `position` for the channels of
// `active_mask`: occupancy-weighted and plain aperture weight.
fn potential_leaf(position: vec2<u32>, origin: vec2<u32>, destination: vec2<u32>, radius: f32, sign_value: f32, active_mask: u32) -> LensIntegral {
    let distance = vec2<f32>(position + origin) - vec2<f32>(destination);
    let weights = aperture_weight(destination, distance, sign_value * radius, 1.0) * channel_mask_vec(active_mask);
    return LensIntegral(weights * load_integral_pixel(position, true).valid, weights, vec4<f32>(0.0));
}

fn integrate_local(destination: vec2<u32>, origin: vec2<u32>, extent: vec2<u32>) -> LocalIntegral {
    var result = LocalIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec2<f32>(0.0));
    let frame = extent;
    if frame.x == 0u || frame.y == 0u { return result; }
    // Effects that only clip a simple disc keep its support, which the distance
    // test bounds; astigmatism and axial aberration move sources.
    let clips_only = (lens_flags() & (GLOBAL_SIMPLE_DISC | GLOBAL_AXIAL_ABERRATION)) == GLOBAL_SIMPLE_DISC
        && (non_uniform_flags() & 0x10u) == 0u;
    let full_traversal = (lens_flags() & (GLOBAL_USE_NON_UNIFORM | GLOBAL_AXIAL_ABERRATION)) != 0u && !clips_only;
    var local_support_radius = 2.5;
    if PLAIN_CIRCLE || (lens_flags() & GLOBAL_SIMPLE_DISC) != 0u {
        if (lens_flags() & GLOBAL_INVERSE_FOREGROUND) != 0u &&
           lens.filter_resolution.x > 0u && lens.filter_resolution.y > 0u {
            local_support_radius += length(4.0 / vec2<f32>(lens.filter_resolution));
        } else {
            local_support_radius += length(settings.radius.zw * 2.0);
        }
    }
    if frame.x == 1u && frame.y == 1u { return local_leaf(vec2<u32>(0u), destination, origin); }
    let node_count = tree_length();
    var reference = 0u;
    while reference < node_count {
        let node = load_node(reference, true);
        let bounds = node.bounds + vec4<u32>(origin, origin);
        var include = full_traversal;
        if full_traversal {
            let support = aperture_node_class(bounds, destination, 0.5, 2.0, 1.0, 1.0);
            include = support.empty_mask != CHANNEL_MASK;
        } else {
            let min_x = max(max(f32(bounds.x) - f32(destination.x), 0.0), f32(destination.x) - f32(bounds.z - 1u));
            let min_y = max(max(f32(bounds.y) - f32(destination.y), 0.0), f32(destination.y) - f32(bounds.w - 1u));
            include = dot(vec2<f32>(min_x, min_y), vec2<f32>(min_x, min_y)) <= local_support_radius * local_support_radius;
        }
        if !include {
            reference = node.subtree_end;
            continue;
        }
        for (var child = 0u; child < 4u; child++) {
            if has_leaf(node, child) {
                let leaf = local_leaf(leaf_position(node, child), destination, origin);
                result.premul += leaf.premul;
                result.local_weight += leaf.local_weight;
                result.support_weight += leaf.support_weight;
                result.occupied_support += leaf.occupied_support;
                result.split_front += leaf.split_front;
            }
        }
        reference += 1u;
    }
    return result;
}

// Local-layer terms of the near pixel at `position` of the tree at `origin`.
fn local_leaf(position: vec2<u32>, destination: vec2<u32>, origin: vec2<u32>) -> LocalIntegral {
    var result = LocalIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec2<f32>(0.0));
    let metadata = textureLoad(near_metadata, vec2<i32>(position), 0);
    let valid = clamp(metadata.y, 0.0, 1.0);
    let distance = vec2<f32>(position + origin) - vec2<f32>(destination);
    let support = aperture_weight(destination, distance, 2.0, 1.0);
    result.support_weight += support;
    result.occupied_support += support * valid;
    if valid > 0.0 {
        let coc = metadata.x / valid;
        if coc > 0.5 {
            let t = clamp((coc - 1.0), 0.0, 1.0);
            let local_fraction = 1.0 - t * t * (3.0 - 2.0 * t);
            if local_fraction > 0.0 {
                let color = textureLoad(near_color, vec2<i32>(position), 0) / valid;
                let whole = aperture_weight(destination, distance, coc, 1.0) * valid;
                let weight = whole * local_fraction;
                result.premul += color * weight;
                result.local_weight += weight;
                result.split_front = vec2<f32>(color.w, 1.0) * (whole.w * (1.0 - local_fraction));
            }
        }
    }
    return result;
}

fn tile_radius(x: u32, y: u32, offset: u32) -> f32 {
    let tile_position = (vec2<f32>(f32(x), f32(y)) + vec2<f32>(settings.tile_origin)) / 16.0 - vec2<f32>(0.46875);
    let base = floor(tile_position);
    let fraction = tile_position - base;
    let tile_max = vec2<f32>(settings.frame.zw) - vec2<f32>(1.0);
    let p00 = vec2<u32>(clamp(base, vec2<f32>(0.0), tile_max));
    let p10 = vec2<u32>(clamp(base + vec2<f32>(1.0, 0.0), vec2<f32>(0.0), tile_max));
    let p01 = vec2<u32>(clamp(base + vec2<f32>(0.0, 1.0), vec2<f32>(0.0), tile_max));
    let p11 = vec2<u32>(clamp(base + vec2<f32>(1.0), vec2<f32>(0.0), tile_max));
    let tiles_x = settings.frame.z;
    let r00 = near_search_radii[p00.y * tiles_x + p00.x + offset];
    let r10 = near_search_radii[p10.y * tiles_x + p10.x + offset];
    let r01 = near_search_radii[p01.y * tiles_x + p01.x + offset];
    let r11 = near_search_radii[p11.y * tiles_x + p11.x + offset];
    let top = mix(r00, r10, fraction.x);
    let bottom = mix(r01, r11, fraction.x);
    return mix(top, bottom, fraction.y);
}

// Gathers skip source pixels with |CoC| <= GATHER_MIN_COC, so such a centre is
// present only through its source value; a far centre hands its source to the
// far gather only above that radius, by FAR_CENTER_BLURRED_COC.
const GATHER_MIN_COC: f32 = 0.5;
const FAR_CENTER_BLURRED_COC: f32 = 1.0;
// Far CoC from which the background under a near surface shows only its gather.
const FAR_COVERED_BLURRED_COC: f32 = 2.0;
// A near centre is part of the opaque surface until it becomes a front pixel
// (the smoothstep(1, 2) front occupancy). Below that its own source, not the
// far continuation it occludes, lies under the local layer; the sampled local
// estimate is not exact enough to hide that far colour, which otherwise shows
// as a line where a receding surface crosses the focal plane.
const FRONT_MIN_COC: f32 = 1.0;
const FRONT_FULL_COC: f32 = 2.0;

// The front layer is normalised by the potential disc area at its silhouette,
// which gives its coverage, and by its own gathered validity inside the
// surface, where that coverage estimate is biased by front pixels whose CoC is
// below the potential radius. The hand-over ramps over the potential occupancy
// from FRONT_INTERIOR_FROM to one, which is the outer quarter of the potential
// radius, so it is as wide as the blur itself. A narrow ramp switches between
// two denominators that differ by several percent and draws a ring inside the
// blurred foreground.
const FRONT_INTERIOR_FROM: f32 = 0.9;

// Weight of the front layer's own validity in its normaliser at potential
// `occupancy`; see FRONT_INTERIOR_FROM.
fn front_interior_blend(occupancy: vec4<f32>) -> vec4<f32> {
    return smoothstep(vec4<f32>(FRONT_INTERIOR_FROM), vec4<f32>(1.0), occupancy);
}

// Share of the local layer's cover that comes from lying inside an opaque surface, at the near occupancy `occupancy` of
// its support. A centre below GATHER_MIN_COC is no part of that layer: filled, its neighbours' colour replaced its own
// where a surface crosses the focus, and a channel whose axial radius reaches no neighbour turned zero. A channel that
// gathered nothing, with the local `weight` zero, has no colour to fill with either.
fn local_interior_fill(occupancy: vec4<f32>, weight: vec4<f32>, center_near: LayerSample) -> vec4<f32> {
    if center_near.coc <= GATHER_MIN_COC { return vec4<f32>(0.0); }
    return select(vec4<f32>(0.0), smoothstep(vec4<f32>(0.99), vec4<f32>(1.0), occupancy), weight > vec4<f32>(0.0));
}

// Background under a near surface: the far surface's own colour while that is sharp, its `gathered` colour once it is
// blurred. Far pixels up to GATHER_MIN_COC are not gathered, so beside them the gather lacks the nearest surface and is
// left with what shows past it, which drew a dark line where the far surface goes out of focus.
fn far_under_near(gathered: vec4<f32>, center_near: LayerSample, center_far: LayerSample) -> vec4<f32> {
    if center_near.valid <= 0.0 || center_far.valid <= 0.0 { return gathered; }
    return mix(center_far.color, gathered, smoothstep(GATHER_MIN_COC, FAR_COVERED_BLURRED_COC, abs(center_far.coc)));
}

fn center_blur_weight(center_near: LayerSample, center_far: LayerSample) -> f32 {
    let near_blur = smoothstep(FRONT_MIN_COC, FRONT_FULL_COC, abs(center_near.coc));
    let far_blur = smoothstep(GATHER_MIN_COC, FAR_CENTER_BLURRED_COC, abs(center_far.coc));
    return far_blur + (near_blur - far_blur) * clamp(center_near.valid, 0.0, 1.0);
}

// The far layer is one normalized gather, so a strongly blurred background
// would otherwise bleed through a less blurred far surface in front of it. A
// ray that reaches the destination from a far source of CoC r crosses the
// depth of CoC t at offset (t / r) * (source - destination). The model probes
// the far layer on a disc of radius FAR_PROBE_SCALE times the destination's own
// far CoC: pixels up to FAR_BLOCKED_SCALE times that radius block, and their
// blocking fades out at the radius (`far_blocking_weight`). Sources above the
// radius are partly, and above FAR_BEHIND_SCALE times it wholly, behind the
// surface (`far_behind_weight`); the gap between the two ramps keeps the
// farther part of a receding surface off the blocked side. Sources behind the
// surface remain visible only where their ray crosses the probe
// disc outside the blocking surface, which the probe tests at the depth of the
// probe CoC: the farther part of a receding plane or of a curved rim lies on
// the open side of that disc and keeps its reach. Every weight is continuous
// in the source CoC and the destination's own CoC, so the occlusion never
// switches on at a contour inside a far surface. A one-sided open area (a
// straight silhouette) is fitted by a half-plane, which hides exactly the
// sources whose ray crosses the blocked side. Open area spread around the
// destination (holes, interleaved detail) gives no direction; it lets the open fraction of every behind source
// through. The two are blended by how one-sided the open area is. A separate
// pass integrates the hidden behind sources and the exact gather subtracts
// them from its ordinary far gather.
const FAR_PROBE_SCALE: f32 = 2.0;
const FAR_BEHIND_SCALE: f32 = 1.25;
const FAR_BLOCKED_SCALE: f32 = 0.8;
// A pixel within the probe disc that is more blurred than the probe is open, but may be a second surface that the ray
// meets later. Where such pixels fill part of the disc, a second probe, this many times deeper, decides over the
// sources behind it. Without it, a step in depth on a dark surface (CoC 2 beside 9) let a bright background (CoC 60)
// through as a crack along the step. The two occluders are walked one after the other: carrying both through one walk
// cost 20 % of a frame, also where no pixel had a second surface.
const FAR_DEEPER_SCALE: f32 = 4.0;
// Share of the probe disc from which such pixels start to hand over to the deeper probe, and from which they do so
// entirely.
const FAR_DEEPER_START: f32 = 0.02;
const FAR_DEEPER_FULL: f32 = 0.04;
// The deeper probe takes over only where it is less open than the first one: from this part less, and entirely from
// that part less. Near the outline of the surface it reaches past it and hides less than the first one, which drew a
// bright streak there; on receding ground both are equally open, and a second walk would only cost time.
const FAR_DEEPER_GAIN_START: f32 = 0.25;
const FAR_DEEPER_GAIN_FULL: f32 = 0.5;

// The fitted occluder edge is softened by up to one pixel on its covered side,
// scaled down as the open fraction falls to FAR_SOFT_OPEN so that visibility
// vanishes continuously with the open area.
const FAR_SOFT_OPEN: f32 = 0.05;
// Visible fraction of the gathered far validity below which the remainder of
// the far gather is cancellation residue and the far surface's own colour is
// used; above FAR_HIDDEN_TRUSTED the remainder is used as gathered.
const FAR_HIDDEN_RESIDUE: f32 = 0.01;
const FAR_HIDDEN_TRUSTED: f32 = 0.05;
// Bisection steps that invert the circular-segment area to 2^-20 of the radius.
const CAP_HEIGHT_STEPS: u32 = 20u;
const PI: f32 = 3.14159265358979;
// Relative tolerance when a node's validity sums prove it holds no in-focus
// pixel; such pixels count as occupancy but are absent from the CoC range.
const FAR_COVER_TOLERANCE: f32 = 1.0e-4;
const FAR_UNOCCLUDED: u32 = 0u;
const FAR_HIDDEN: u32 = 1u;
const FAR_PARTIAL: u32 = 2u;

fn far_unoccluded() -> FarOcclusion {
    return FarOcclusion(FAR_UNOCCLUDED, 0.0, 0.0, 0.0, vec2<f32>(0.0), 0.0, 0.0, 0.0, 0.0, 1.0, false, vec2<f32>(0.0));
}

// Smallest far CoC the probe is scaled from. A ray from a far source of CoC r
// crosses the depth of CoC t within t pixels of the destination, so a focused
// far surface decides alone; a floor of GATHER_MIN_COC made the probe reach
// the neighbouring pixel, where a focused surface of the near layer leaves the
// far layer open, and drew the far surface behind it as a sharp line along
// the side of a blurred foreground.
const FAR_PROBE_MIN_COC: f32 = 0.25;

fn far_probe_radius(center_far: LayerSample) -> f32 {
    return FAR_PROBE_SCALE * max(abs(center_far.coc), FAR_PROBE_MIN_COC);
}

// Whether a far source behind the probed surface can reach a pixel whose far
// sources reach at most `reach` pixels: only sources above the probe CoC have
// a behind weight.
fn far_behind_reachable(reach: f32, probe: f32) -> bool {
    return reach > probe;
}

// Part of a far pixel of CoC `coc` that lies behind the surface probed with
// `probe`: zero up to the probe CoC, one from FAR_BEHIND_SCALE times it.
fn far_behind_weight(coc: f32, probe: f32) -> f32 {
    return smoothstep(probe, probe * FAR_BEHIND_SCALE, coc);
}

// Part of a valid far pixel of CoC `coc` that blocks the probe disc of radius
// `probe`: one up to FAR_BLOCKED_SCALE times the radius, zero from the radius.
fn far_blocking_weight(coc: f32, probe: f32) -> f32 {
    return 1.0 - smoothstep(probe * FAR_BLOCKED_SCALE, probe, coc);
}

// Height, as a fraction of the radius, of the chord that cuts `fraction` of a
// disc's area off on its far side.
fn cap_height(fraction: f32) -> f32 {
    var low = -1.0;
    var high = 1.0;
    for (var step = 0u; step < CAP_HEIGHT_STEPS; step++) {
        let middle = 0.5 * (low + high);
        let area = (acos(middle) - middle * sqrt(1.0 - middle * middle)) / PI;
        if area > fraction { low = middle; } else { high = middle; }
    }
    return 0.5 * (low + high);
}

// Occluder fitted to the `cover` of the probe disc of radius `probe`: its
// blocked area, total area and the first moment of its open area about the
// destination. A disc without blocked area hides nothing, the limit of a
// partial occluder whose open fraction reaches one.
fn far_occlusion_from_cover(probe: f32, cover: vec4<f32>) -> FarOcclusion {
    if cover.y <= 0.0 || cover.x <= 0.0 { return far_unoccluded(); }
    let behind = probe * FAR_BEHIND_SCALE;
    let open = 1.0 - clamp(cover.x / cover.y, 0.0, 1.0);
    if open <= 0.0 {
        return FarOcclusion(FAR_HIDDEN, probe, behind, 0.0, vec2<f32>(0.0), 0.0, 0.0, 0.0, probe, 1.0, false, vec2<f32>(0.0));
    }
    let edge = cap_height(open);
    let moment = cover.zw / (cover.y * probe);
    let cap_moment = 2.0 / (3.0 * PI) * pow(1.0 - edge * edge, 1.5);
    let moment_length = length(moment);
    var one_sided = 0.0;
    var normal = vec2<f32>(0.0);
    if moment_length > 0.0 && cap_moment > 0.0 {
        one_sided = clamp(moment_length / cap_moment, 0.0, 1.0);
        normal = moment / moment_length;
    }
    let softness = min(open / FAR_SOFT_OPEN, 1.0);
    return FarOcclusion(FAR_PARTIAL, probe, behind, softness, normal, edge, one_sided, open, probe, 1.0, false, vec2<f32>(0.0));
}

// Hidden fraction of a wholly behind source whose half-plane part is
// `edge_hidden` (one when the half-plane blocks its ray).
fn far_hidden_fraction(edge_hidden: f32, occlusion: FarOcclusion) -> f32 {
    let spread_hidden = 1.0 - occlusion.open;
    return mix(spread_hidden, edge_hidden, occlusion.one_sided);
}

// Half-plane part of the hidden fraction for a ray crossing the probe disc
// `along_normal` probe radii along the fitted normal.
fn far_edge_hidden(along_normal: f32, occlusion: FarOcclusion) -> f32 {
    return 1.0 - clamp((along_normal - occlusion.edge) * occlusion.probe + occlusion.softness, 0.0, 1.0);
}

// Whether the area `second` that a second surface may fill is enough of the first probe disc to look deeper.
fn far_deeper_needed(cover: vec4<f32>, second: f32) -> bool {
    return second > FAR_DEEPER_START * cover.y;
}

// Part of the sources that hands over to the deeper probe, from the covers of both probe discs and the area `second`
// of the first one that a second surface may fill.
fn far_deeper_share(cover: vec4<f32>, second: f32, deeper: vec4<f32>) -> f32 {
    if deeper.y <= 0.0 || !far_deeper_needed(cover, second) { return 0.0; }
    let filled = (second / cover.y - FAR_DEEPER_START) / (FAR_DEEPER_FULL - FAR_DEEPER_START);
    let open = 1.0 - cover.x / cover.y;
    let gain = (open - (1.0 - deeper.x / deeper.y)) / max(open, 1.0e-6);
    return min(filled, 1.0) * clamp((gain - FAR_DEEPER_GAIN_START) / (FAR_DEEPER_GAIN_FULL - FAR_DEEPER_GAIN_START), 0.0, 1.0);
}

// The occluder of a surface, of which the part `share` hands over to one with the probe `deeper`.
fn far_shallow_occlusion(occlusion: FarOcclusion, deeper: f32, share: f32) -> FarOcclusion {
    var shallow = occlusion;
    shallow.until = deeper;
    shallow.left = 1.0 - share;
    return shallow;
}

// The occluder that takes over the part `share`. All it hides lies behind its own probe.
fn far_deeper_occlusion(occlusion: FarOcclusion, share: f32) -> FarOcclusion {
    var deeper = occlusion;
    deeper.until = 0.5 * occlusion.probe;
    deeper.left = share;
    deeper.again = true;
    return deeper;
}

// Hidden fraction of one far source of CoC `coc` at `offset` from the destination.
fn far_pixel_hidden(coc: f32, offset: vec2<f32>, occlusion: FarOcclusion) -> f32 {
    if occlusion.state == FAR_UNOCCLUDED || coc <= occlusion.probe { return 0.0; }
    let behind = far_behind_weight(coc, occlusion.probe) * mix(1.0, occlusion.left, far_behind_weight(coc, occlusion.until));
    if occlusion.state == FAR_HIDDEN { return behind; }
    return behind * far_hidden_fraction(far_edge_hidden(dot(occlusion.normal, offset / coc), occlusion), occlusion);
}

fn scale_interval(value: Interval, factor: f32) -> Interval {
    return Interval(min(value.lo * factor, value.hi * factor), max(value.lo * factor, value.hi * factor));
}

// Hidden fraction shared by every source of a far node whose bounds are in
// full-frame coordinates, or -1 when the node must be descended. Only nodes
// wholly behind share a behind weight (one).
fn far_node_hidden(node: IntegralNode, bounds: vec4<u32>, destination: vec2<u32>, occlusion: FarOcclusion) -> f32 {
    if occlusion.state == FAR_UNOCCLUDED || node.coc_max <= occlusion.probe { return 0.0; }
    if node.coc_min < occlusion.behind { return -1.0; }
    var left = 1.0;
    if occlusion.left < 1.0 && node.coc_max > occlusion.until {
        if node.coc_min < occlusion.until * FAR_BEHIND_SCALE { return -1.0; }
        left = occlusion.left;
    }
    if occlusion.state == FAR_HIDDEN { return left; }
    let radius = Interval(node.coc_min, node.coc_max);
    let crossing_x = ratio_interval(Interval(f32(bounds.x) - f32(destination.x), f32(bounds.z - 1u) - f32(destination.x)), radius);
    let crossing_y = ratio_interval(Interval(f32(bounds.y) - f32(destination.y), f32(bounds.w - 1u) - f32(destination.y)), radius);
    let along_x = scale_interval(crossing_x, occlusion.normal.x);
    let along_y = scale_interval(crossing_y, occlusion.normal.y);
    let most_hidden = far_edge_hidden(along_x.lo + along_y.lo, occlusion);
    let least_hidden = far_edge_hidden(along_x.hi + along_y.hi, occlusion);
    if most_hidden == least_hidden || occlusion.one_sided == 0.0 {
        return left * far_hidden_fraction(most_hidden, occlusion);
    }
    return -1.0;
}

// Blocked area of a fully contained far node in the probe disc of radius
// `probe`, or -1 when its pixels must be visited. In-focus pixels block but
// are missing from the CoC range; an open node whose validity exceeds
// what its blurred pixels can hold contains them and is visited.
fn far_node_blocked(node: IntegralNode, probe: f32) -> f32 {
    if node.coc_max <= probe * FAR_BLOCKED_SCALE { return node.occupied_area; }
    let blurred_valid_bound = node.weighted_valid * node.coc_max * node.coc_max;
    if node.coc_min >= probe && node.occupied_area <= blurred_valid_bound * (1.0 + FAR_COVER_TOLERANCE) {
        return 0.0;
    }
    return -1.0;
}

// Eclipsed bokeh. The front layer covers the far gather with one blended
// coverage, which dims the bokeh of a far source but keeps its shape. A lens
// cuts that bokeh: a ray that reaches the destination p from a far source at
// offset d of CoC b left the aperture at -d / b and crosses the depth of a
// near surface of CoC f at p - d * f / b, so the source is hidden exactly where
// the near map holds a surface of CoC f there. The surface's CoC is not known
// up front; a few fixed-point steps read it from the map. Hidden sources join
// the far sources that the far surface hides, and the gather that remains is
// normalised by the visible ones, so that the front coverage alone dims it.
//
// The near map holds, per texel of the frame and of its mips, the mean front
// occupancy, the mean CoC times occupancy, and the smallest and largest CoC of
// the occupied pixels (the smallest above the largest without any).

// Fixed-point steps of one ray search, and the relative CoC difference between
// a step and the surface it finds up to which they agree, and from which the
// ray passes that surface.
const ECLIPSE_STEPS: u32 = 3u;
const ECLIPSE_AGREE_FULL: f32 = 0.1;
const ECLIPSE_AGREE_NONE: f32 = 0.3;
// Largest ratio of the near CoC range of a pixel that is searched from its ends only.
const ECLIPSE_NARROW_RANGE: f32 = 1.25;
const ECLIPSE_MIN_OCCUPANCY: f32 = 1.0e-3;
// Largest size in pixels of the near map of a source node that one ray stands
// for, the same for a node of one colour, and the largest ratio of its CoCs.
const ECLIPSE_NODE_FOOTPRINT: f32 = 1.0;
const ECLIPSE_SMOOTH_FOOTPRINT: f32 = 2.0;
const ECLIPSE_NODE_COC_RANGE: f32 = 1.1;
// Near map texels across the reach of a pixel that are tested against it.
const NEAR_REACH_TEXELS: u32 = 6u;
// Part of the expected visible validity below which the eclipse is not shown, and from which it is shown whole.
const ECLIPSE_FOUND_FROM: f32 = 0.1;
const ECLIPSE_FOUND_FULL: f32 = 0.5;

// Smallest occupancy, smallest CoC where occupied and largest CoC of the near
// map over the pixel positions from `lower` to `upper`, widened by the
// bilinear filter. The last component is zero when the box is larger than a
// texel of the coarsest mip and the others are unknown.
fn near_map_range(lower: vec2<f32>, upper: vec2<f32>, layer: u32) -> vec4<f32> {
    let last = vec2<f32>(textureDimensions(near_map)) - vec2<f32>(1.0);
    let start = vec2<u32>(clamp(floor(lower), vec2<f32>(0.0), last));
    let end = vec2<u32>(clamp(ceil(upper), vec2<f32>(0.0), last));
    let level = ceil_log2(max(max(end.x - start.x, end.y - start.y), 1u));
    if level >= textureNumLevels(near_map) { return vec4<f32>(0.0); }
    let first = start >> vec2<u32>(level);
    let second = end >> vec2<u32>(level);
    var range = vec4<f32>(1.0, 1.0e9, -1.0e9, 1.0);
    for (var corner = 0u; corner < 4u; corner++) {
        let texel = select(first, second, vec2<bool>((corner & 1u) != 0u, (corner & 2u) != 0u));
        let value = textureLoad(near_map, texel, layer, level);
        range.x = min(range.x, value.x);
        if value.z <= value.w {
            range.y = min(range.y, value.z);
            range.z = max(range.z, value.w);
        }
    }
    return range;
}

// Most picture layers that can lie in front of another (`MAX_LAYERS` less one).
const MAX_FRONT_LAYERS: u32 = 7u;
// With LAYERED: the CoC range of every layer in front that can eclipse far sources at the pixel of this invocation.
var<private> front_ranges: array<vec2<f32>, MAX_FRONT_LAYERS>;

// Whether `range`, a CoC range of eclipsing surfaces, holds any.
fn has_eclipse(range: vec2<f32>) -> bool { return range.x != 0.0 || range.y != 0.0; }

// Finds the CoC range of every layer in front, up to `reach`, that can eclipse far sources at the full-frame pixel
// `position`, and returns the range over all of them. A gather is normalised by what is left, so it can skip the layers
// that cover the pixel whole (`skip_covered`); the separate light of a disc cannot.
fn front_layer_ranges(position: vec2<f32>, reach: f32, skip_covered: bool) -> vec2<f32> {
    var all_layers = vec2<f32>(0.0);
    for (var layer = 0u; layer < min(textureNumLayers(near_map), MAX_FRONT_LAYERS); layer++) {
        let range = near_reaching_range(position, vec2<f32>(-reach, reach), layer, skip_covered);
        front_ranges[layer] = range;
        if has_eclipse(range) { all_layers = vec2<f32>(min(all_layers.x, range.x), max(all_layers.y, range.y)); }
    }
    return all_layers;
}

// Smallest and largest CoC of the near surfaces that can eclipse far sources at
// the full-frame pixel `position`, or zero when none can. A pixel that every
// ray reaches through a near surface needs no search either: the front layer
// covers it whatever lies behind.
fn near_eclipse_range(position: vec2<u32>) -> vec2<f32> {
    let none = vec2<f32>(0.0);
    let tile_count = settings.frame.z * settings.frame.w;
    if LAYERED { return front_layer_ranges(vec2<f32>(position), settings.radius.x, true); }
    if !ECLIPSED || arrayLength(&near_search_radii) < tile_count * 3u { return none; }
    let largest = min(tile_radius(position.x, position.y, 0u), settings.radius.x);
    if largest <= FRONT_MIN_COC { return none; }
    let smallest = clamp(tile_radius(position.x, position.y, 2u * tile_count), FRONT_MIN_COC, largest);
    return near_reaching_range(vec2<f32>(position), vec2<f32>(smallest, largest), 0u, true);
}

// Smallest and largest CoC within `range` of the near surfaces whose blur
// reaches the full-frame pixel `center`, or zero without any. With `skip_covered`
// it is also zero when they cover the whole reach.
fn near_reaching_range(center: vec2<f32>, range: vec2<f32>, layer: u32, skip_covered: bool) -> vec2<f32> {
    let last = vec2<f32>(textureDimensions(near_map)) - vec2<f32>(1.0);
    let start = vec2<u32>(clamp(floor(center - vec2<f32>(range.y)), vec2<f32>(0.0), last));
    let end = vec2<u32>(clamp(ceil(center + vec2<f32>(range.y)), vec2<f32>(0.0), last));
    let side = max(end.x - start.x, end.y - start.y) + 1u;
    let level = ceil_log2(max((side + NEAR_REACH_TEXELS - 2u) / (NEAR_REACH_TEXELS - 1u), 1u));
    if level >= textureNumLevels(near_map) { return range; }
    let first = start >> vec2<u32>(level);
    let final_texel = end >> vec2<u32>(level);
    let texel_size = f32(1u << level);
    var found = vec2<f32>(1.0e9, -1.0e9);
    var occupancy = 1.0;
    for (var y = first.y; y <= final_texel.y; y++) {
        for (var x = first.x; x <= final_texel.x; x++) {
            let value = textureLoad(near_map, vec2<u32>(x, y), layer, level);
            let lower = vec2<f32>(f32(x), f32(y)) * texel_size - vec2<f32>(0.5);
            let offset = max(max(lower - center, center - lower - vec2<f32>(texel_size)), vec2<f32>(0.0));
            // The bilinear filter widens the texels by a pixel.
            let distance = length(offset) - 1.0;
            if distance >= range.y { continue; }
            occupancy = min(occupancy, value.x);
            if value.z <= value.w && max(value.w, -value.z) > max(distance, 0.0) {
                let nearest = select(value.z, max(value.z, distance), value.z >= 0.0);
                let farthest = select(value.w, min(value.w, -distance), value.w < 0.0);
                found = vec2<f32>(min(found.x, nearest), max(found.y, farthest));
            }
        }
    }
    if found.x > found.y || (skip_covered && occupancy >= 1.0) { return vec2<f32>(0.0); }
    let largest = min(found.y, range.y);
    return vec2<f32>(min(max(found.x, range.x), largest), largest);
}

// Part of the ray from `center` along `ray` (pixels per unit of CoC) that the
// near surface found from the CoC `start` hides, in mip `level` of the map.
fn near_eclipse_search(center: vec2<f32>, ray: vec2<f32>, start: f32, level: f32, layer: u32) -> f32 {
    let size = vec2<f32>(textureDimensions(near_map));
    var coc = start;
    for (var step = 1u; ; step++) {
        let value = textureSampleLevel(near_map, linear_sampler, (center + ray * coc) / size, layer, level);
        if value.x <= ECLIPSE_MIN_OCCUPANCY { return 0.0; }
        let found = value.y / value.x;
        if step >= ECLIPSE_STEPS || found == coc {
            return value.x * (1.0 - smoothstep(ECLIPSE_AGREE_FULL, ECLIPSE_AGREE_NONE, abs(found - coc) / max(abs(coc), 1.0)));
        }
        coc = found;
    }
    return 0.0;
}

// Part of the ray from `center` along `ray` that the surfaces of CoC `range` in `layer` hide, in mip `level` of the map.
fn surface_eclipse(center: vec2<f32>, ray: vec2<f32>, range: vec2<f32>, level: f32, layer: u32) -> f32 {
    var hidden = near_eclipse_search(center, ray, range.y, level, layer);
    if hidden >= 1.0 || range.x == range.y { return hidden; }
    hidden = max(hidden, near_eclipse_search(center, ray, range.x, level, layer));
    if hidden >= 1.0 || (range.x > 0.0 && range.y <= range.x * ECLIPSE_NARROW_RANGE) { return hidden; }
    let middle = select(0.5 * (range.x + range.y), sqrt(max(range.x * range.y, 0.0)), range.x > 0.0);
    return max(hidden, near_eclipse_search(center, ray, middle, level, layer));
}

// Part of a far source of CoC `coc` at `offset` from the full-frame pixel
// `destination` that the near surfaces of CoC `range` hide. With LAYERED those are the layers of `front_ranges`,
// and the source is `width` pixels wide.
fn near_eclipse(destination: vec2<u32>, offset: vec2<f32>, coc: f32, range: vec2<f32>, width: f32) -> f32 {
    if !ECLIPSED || !has_eclipse(range) { return 0.0; }
    let center = vec2<f32>(destination) + vec2<f32>(0.5);
    // Lens effects draw sources from beyond the disc; no ray leaves the aperture.
    let ray = -offset / max(coc, length(offset));
    if !LAYERED { return surface_eclipse(center, ray, range, 0.0, 0u); }
    var open = 1.0;
    for (var layer = 0u; layer < min(textureNumLayers(near_map), MAX_FRONT_LAYERS) && open > 0.0; layer++) {
        let surfaces = front_ranges[layer];
        if !has_eclipse(surfaces) { continue; }
        // The source covers this many texels of the layer. Without the mip the discs that make up a wide light each
        // had a sharp cut of their own, a comb of lines in front of a layer more blurred than the light.
        let footprint = width * max(abs(surfaces.x), abs(surfaces.y)) / max(coc, length(offset));
        open *= 1.0 - surface_eclipse(center, ray, surfaces, log2(max(footprint, 1.0)), layer);
    }
    return 1.0 - open;
}

// Part of every source of a node that the near surfaces hide, or -1 when
// it differs within the node. The node is one of the near tree with `near_tree`, whose rays run the other way. One ray through the centre, filtered over the
// footprint of the node, stands for small nodes and for those of one colour.
fn near_eclipse_node(node: IntegralNode, index: u32, bounds: vec4<u32>, destination: vec2<u32>, range: vec2<f32>, near_tree: bool) -> f32 {
    if !ECLIPSED || !has_eclipse(range) { return 0.0; }
    if !LAYERED { return surface_eclipse_node(node, index, bounds, destination, range, 0u, near_tree); }
    var hidden = 0.0;
    for (var layer = 0u; layer < min(textureNumLayers(near_map), MAX_FRONT_LAYERS) && hidden < 1.0; layer++) {
        if has_eclipse(front_ranges[layer]) {
            hidden = combine_hidden(hidden, surface_eclipse_node(node, index, bounds, destination, front_ranges[layer], layer, near_tree));
        }
    }
    return hidden;
}

// `near_eclipse_node` for the surfaces of CoC `range` in one `layer`.
fn surface_eclipse_node(node: IntegralNode, index: u32, bounds: vec4<u32>, destination: vec2<u32>, range: vec2<f32>, layer: u32, near_tree: bool) -> f32 {
    let center = vec2<f32>(destination);
    let radius = Interval(max(node.coc_min, GATHER_MIN_COC), max(node.coc_max, GATHER_MIN_COC));
    var span_x = Interval(f32(destination.x) - f32(bounds.z - 1u), f32(destination.x) - f32(bounds.x));
    var span_y = Interval(f32(destination.y) - f32(bounds.w - 1u), f32(destination.y) - f32(bounds.y));
    if near_tree {
        span_x = Interval(-span_x.hi, -span_x.lo);
        span_y = Interval(-span_y.hi, -span_y.lo);
    }
    let ray_x = ratio_interval(span_x, radius);
    let ray_y = ratio_interval(span_y, radius);
    let first = vec2<f32>(ray_x.lo, ray_y.lo);
    let last = vec2<f32>(ray_x.hi, ray_y.hi);
    // `near_eclipse` shortens rays to the aperture, by at most the longest one.
    let shorten = 1.0 / max(length(max(abs(first), abs(last))), 1.0);
    let low = select(range.x, range.x * shorten, range.x > 0.0);
    let high = select(range.y, range.y * shorten, range.y < 0.0);
    let lower = min(min(first * low, first * high), min(last * low, last * high));
    let upper = max(max(first * low, first * high), max(last * low, last * high));
    let surface = near_map_range(center + lower, center + upper, layer);
    if surface.w <= 0.0 { return -1.0; }
    if surface.y > surface.z { return 0.0; }
    if surface.x >= 1.0 && surface.z - surface.y <= max(abs(surface.y), 1.0) * ECLIPSE_AGREE_FULL { return 1.0; }
    if radius.hi > radius.lo * ECLIPSE_NODE_COC_RANGE { return -1.0; }
    let footprint = node_side(node) * max(abs(range.x), abs(range.y)) / radius.lo;
    if footprint > ECLIPSE_NODE_FOOTPRINT && (footprint > ECLIPSE_SMOOTH_FOOTPRINT || !is_smooth(node, index, near_tree)) { return -1.0; }
    let offset = 0.5 * vec2<f32>(bounds.xy + bounds.zw - vec2<u32>(1u)) - center;
    let ray = select(-offset, offset, near_tree) / max(0.5 * (radius.lo + radius.hi), length(offset));
    return surface_eclipse(center + vec2<f32>(0.5), ray, range, max(log2(footprint) - 1.0, 0.0), layer);
}

// Whether the pixels of a node are valid and have nearly one colour, in a
// frame whose trees carry deviations. Black nodes are not, as in `is_edge_disk`.
fn is_smooth(node: IntegralNode, index: u32, near_tree: bool) -> bool {
    if STREAMED || arrayLength(&far_nodes) <= tree_length() { return false; }
    if node.occupied_area < EDGE_MIN_VALID * node_side(node) * node_side(node) { return false; }
    let color = node.weighted_premul.xyz;
    return node_deviation(index, near_tree) < EDGE_MAX_VARIATION * max(max(color.x, color.y), color.z);
}

// Hidden fraction of a far source hidden in part by a far and by a near
// surface, or -1 when one of them is unknown.
fn combine_hidden(far: f32, near: f32) -> f32 {
    if far >= 1.0 || near >= 1.0 { return 1.0; }
    if far < 0.0 || near < 0.0 { return -1.0; }
    return 1.0 - (1.0 - far) * (1.0 - near);
}

// What the occluder `far` adds to the fraction that `near` hides, which the first occluder counts already.
fn combine_hidden_again(far: f32, near: f32) -> f32 {
    if far == 0.0 || near >= 1.0 { return 0.0; }
    if far < 0.0 || near < 0.0 { return -1.0; }
    return far * (1.0 - near);
}

// Hidden fraction of one far source of CoC `coc` at `offset` from `destination`,
// and that of the far surface alone.
fn far_source_hidden(destination: vec2<u32>, offset: vec2<f32>, coc: f32, occlusion: FarOcclusion) -> vec2<f32> {
    let far = far_pixel_hidden(coc, offset, occlusion);
    if !ECLIPSED || (far >= 1.0 && !occlusion.again) { return vec2<f32>(far); }
    let near = near_eclipse(destination, offset, coc, occlusion.eclipse, 1.0);
    return vec2<f32>(select(combine_hidden(far, near), combine_hidden_again(far, near), occlusion.again), far);
}

// Distances from `destination` to the nearest and farthest pixel centre of a
// node whose bounds are in full-frame coordinates.
fn node_distance_range(bounds: vec4<u32>, destination: vec2<u32>) -> vec2<f32> {
    let lower = vec2<f32>(bounds.xy) - vec2<f32>(destination);
    let upper = vec2<f32>(bounds.zw - vec2<u32>(1u)) - vec2<f32>(destination);
    let closest = max(max(lower, vec2<f32>(0.0)), -upper);
    let farthest = max(abs(lower), abs(upper));
    return vec2<f32>(length(closest), length(farthest));
}

// Leaf pixels of the far tree are visited at their parent; a one-pixel frame
// has no node and its single pixel is the only leaf.
fn far_tree_is_single_pixel(extent: vec2<u32>) -> bool {
    return all(extent == vec2<u32>(1u));
}

// Sums of a walk of the far tree: the probe `cover` (blocked area, total area
// and the first moment of the open area about the destination) or the hidden
// far sources (`premul` and per-channel `valid`, and with ECLIPSED in the first
// cover component the alpha validity that the far surface hides alone),
// depending on its mode.
struct FarWalk {
    cover: vec4<f32>,
    premul: vec4<f32>,
    valid: vec4<f32>,
};

// What a walk of the far tree does at one node: add `sums` and skip its
// subtree, or visit its leaf children and descend.
struct FarStep {
    descend: bool,
    // Fractions of every leaf child that any surface and that the far surface
    // alone hides. The first is -1 when the leaves differ.
    leaf_hidden: f32,
    leaf_far: f32,
    sums: FarWalk,
};

// Modes of `far_walk`: the probe cover, or the hidden far sources.
const FAR_WALK_COVER: u32 = 0u;
const FAR_WALK_HIDDEN: u32 = 1u;

fn far_walk_empty() -> FarWalk {
    return FarWalk(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
}

fn far_walk_add(a: FarWalk, b: FarWalk) -> FarWalk {
    return FarWalk(a.cover + b.cover, a.premul + b.premul, a.valid + b.valid);
}

// Walks the far tree around `destination` in `mode`, with the probe radius of
// `occlusion` for the cover and its occluder for the hidden sources. Walks of
// the far tree are stackless preorder walks: a private stack would cost every
// pixel of the gather occupancy. `origin` and `extent` place the bound far
// tree and textures in full-frame coordinates.
fn far_walk(mode: u32, destination: vec2<u32>, occlusion: FarOcclusion, origin: vec2<u32>, extent: vec2<u32>) -> FarWalk {
    var sums = far_walk_empty();
    if any(extent == vec2<u32>(0u)) { return sums; }
    if far_tree_is_single_pixel(extent) { return far_walk_leaf(mode, vec2<u32>(0u), vec2<f32>(-1.0), destination, occlusion, origin); }
    let count = tree_length();
    var reference = 0u;
    while reference < count {
        let node = load_node(reference, false);
        let bounds = node.bounds + vec4<u32>(origin, origin);
        var step: FarStep;
        if mode == FAR_WALK_COVER {
            step = far_cover_step(node, bounds, destination, occlusion.probe);
        } else {
            step = far_hidden_step(node, reference, bounds, destination, occlusion);
        }
        if !step.descend {
            sums = far_walk_add(sums, step.sums);
            reference = node.subtree_end;
            continue;
        }
        for (var child = 0u; child < 4u; child++) {
            if has_leaf(node, child) {
                sums = far_walk_add(sums, far_walk_leaf(mode, leaf_position(node, child), vec2<f32>(step.leaf_hidden, step.leaf_far), destination, occlusion, origin));
            }
        }
        reference += 1u;
    }
    return sums;
}

// Sums of the far leaf at `local` in `mode`; see `far_walk`. `known` holds its
// `leaf_hidden` and `leaf_far`.
fn far_walk_leaf(mode: u32, local: vec2<u32>, known: vec2<f32>, destination: vec2<u32>, occlusion: FarOcclusion, origin: vec2<u32>) -> FarWalk {
    if mode == FAR_WALK_COVER {
        return far_leaf_cover(local, destination, occlusion.probe, origin);
    }
    return far_leaf_hidden(local, known, destination, occlusion, origin);
}

// Cover step of a far node for the probe disc of `radius`: nodes outside the
// disc are skipped, fully contained nodes with a known blocked area add it
// with their open part placed at their centre, others descend.
fn far_cover_step(node: IntegralNode, bounds: vec4<u32>, destination: vec2<u32>, radius: f32) -> FarStep {
    var step = FarStep(false, -1.0, -1.0, far_walk_empty());
    let distances = node_distance_range(bounds, destination);
    if distances.x >= radius + 0.5 { return step; }
    let blocked = far_node_blocked(node, radius);
    if distances.y <= radius - 0.5 && blocked >= 0.0 {
        let area = f32((node.bounds.z - node.bounds.x) * (node.bounds.w - node.bounds.y));
        let center = 0.5 * (vec2<f32>(bounds.xy) + vec2<f32>(bounds.zw - vec2<u32>(1u))) - vec2<f32>(destination);
        step.sums.cover = vec4<f32>(blocked, area, center * (area - blocked));
        step.sums.premul.x = far_second_surface(area - blocked, node.coc_min, radius);
        return step;
    }
    step.descend = true;
    return step;
}

// Hidden step of a far node: nodes that hide nothing or lie outside the
// gather are skipped, nodes that every channel accepts with one hidden
// fraction add their weighted sums, others descend to exact leaves.
fn far_hidden_step(node: IntegralNode, index: u32, bounds: vec4<u32>, destination: vec2<u32>, occlusion: FarOcclusion) -> FarStep {
    var step = FarStep(false, -1.0, -1.0, far_walk_empty());
    let far = far_node_hidden(node, bounds, destination, occlusion);
    var hidden = far;
    if ECLIPSED && (far < 1.0 || occlusion.again) {
        let near = near_eclipse_node(node, index, bounds, destination, occlusion.eclipse, false);
        hidden = select(combine_hidden(far, near), combine_hidden_again(far, near), occlusion.again);
    }
    if node.weighted_valid <= 0.0 || hidden == 0.0 { return step; }
    let classification = far_hidden_node_class(bounds, destination, node, index);
    if classification.empty_mask == CHANNEL_MASK { return step; }
    var dirt = vec4<f32>(1.0);
    if has_dirt() && classification.accept_mask == CHANNEL_MASK && hidden > 0.0 {
        dirt = dirt_node(bounds, destination, node.coc_min, node.coc_max, -1.0, node_spread(node, index, false));
    }
    if classification.accept_mask == CHANNEL_MASK && hidden > 0.0 && dirt.w > 0.0 {
        let weights = classification.coefficient * hidden;
        step.sums.premul = node.weighted_premul * weights * dirt;
        step.sums.valid = vec4<f32>(node.weighted_valid) * weights;
        if ECLIPSED { step.sums.cover.x = node.weighted_valid * classification.coefficient.w * max(far, 0.0); }
        return step;
    }
    if ECLIPSED && hidden > 0.0 && is_edge_disk(node, index, false) {
        let coc = edge_coc(node);
        let weights = edge_weights(node, coc, -1.0, destination, CHANNEL_MASK);
        if weights.x >= 0.0 {
            step.sums.premul = node.weighted_premul * weights * hidden * dirt_even_node(node, bounds.xy - node.bounds.xy, destination, -1.0);
            step.sums.valid = node.weighted_valid * weights * hidden;
            step.sums.cover.x = node.weighted_valid * weights.w * max(far, 0.0);
            return step;
        }
    }
    step.leaf_hidden = select(-1.0, hidden, ECLIPSED);
    step.leaf_far = far;
    step.descend = true;
    return step;
}

// The part of the `open` area of far pixels of CoC `coc` in the probe disc of `radius` that blocks the deeper probe as
// a second surface.
fn far_second_surface(open: f32, coc: f32, radius: f32) -> f32 {
    return open * far_blocking_weight(coc, FAR_DEEPER_SCALE * radius);
}

// Cover of the plain probe disc of `radius` around `destination`: blocked
// area, total area and the first moment of the open area. Valid far pixels
// block with `far_blocking_weight`; invalid pixels are open. The first
// component of `premul` is the open area of a second surface.
fn far_cover(destination: vec2<u32>, radius: f32, origin: vec2<u32>, extent: vec2<u32>) -> FarWalk {
    var probe = far_unoccluded();
    probe.probe = radius;
    return far_walk(FAR_WALK_COVER, destination, probe, origin, extent);
}

fn far_leaf_cover(local: vec2<u32>, destination: vec2<u32>, radius: f32, origin: vec2<u32>) -> FarWalk {
    var sums = far_walk_empty();
    let offset = vec2<f32>(local + origin) - vec2<f32>(destination);
    let weight = clamp(radius - length(offset) + 0.5, 0.0, 1.0);
    if weight <= 0.0 { return sums; }
    let pixel = load_integral_pixel(local, false);
    let blocked = select(0.0, weight * pixel.valid * far_blocking_weight(pixel.coc, radius), pixel.valid > 0.0);
    sums.cover = vec4<f32>(blocked, weight, offset * (weight - blocked));
    if pixel.valid > 0.0 { sums.premul.x = far_second_surface(weight - blocked, pixel.coc, radius); }
    return sums;
}

// Weighted far sources behind the probed surface that the occluder hides, in
// the units of the ordinary far gather and with each channel's own aperture
// weights, so that subtracting it from that gather leaves the visible sources.
// A node is accepted only when every channel is; mixed channels descend to
// exact leaves.
fn far_hidden_integral(destination: vec2<u32>, occlusion: FarOcclusion, origin: vec2<u32>, extent: vec2<u32>) -> LensIntegral {
    if occlusion.state == FAR_UNOCCLUDED && !has_eclipse(occlusion.eclipse) { return LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0)); }
    let sums = far_walk(FAR_WALK_HIDDEN, destination, occlusion, origin, extent);
    return LensIntegral(sums.premul, sums.valid, sums.cover);
}

// Rays over the aperture that tell how much of it the picture layers in front leave open.
const OPEN_RAYS: u32 = 256u;
// Angle in radians between two rays of the spiral, which spreads them evenly.
const GOLDEN_ANGLE: f32 = 2.39996323;

// Ray `index` of `OPEN_RAYS`, as its place in the unit disc.
fn open_ray(index: u32) -> vec2<f32> {
    let angle = f32(index) * GOLDEN_ANGLE;
    return sqrt((f32(index) + 0.5) / f32(OPEN_RAYS)) * vec2<f32>(cos(angle), sin(angle));
}

// Part of the aperture at `destination` that the picture layers of CoC `eclipse` in front leave open.
fn open_aperture(destination: vec2<u32>, eclipse: vec2<f32>) -> f32 {
    let radius = max(settings.radius.x, 1.0);
    var open = vec2<f32>(0.0);
    for (var index = 0u; index < OPEN_RAYS; index++) {
        let offset = open_ray(index) * radius;
        let weight = aperture_weight(destination, offset, radius, 1.0).w;
        if weight > 0.0 { open += weight * vec2<f32>(1.0 - near_eclipse(destination, -offset, radius, eclipse, 1.0), 1.0); }
    }
    return open.x / max(open.y, 1.0e-9);
}

// Weighted front sources that the picture layers of CoC `eclipse` in front hide, in the units of the front gather.
// Walks the near tree as `far_hidden_integral` walks the far one.
fn front_hidden_integral(destination: vec2<u32>, eclipse: vec2<f32>, origin: vec2<u32>, extent: vec2<u32>) -> LensIntegral {
    var result = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    if extent.x == 0u || extent.y == 0u { return result; }
    let single = extent.x == 1u && extent.y == 1u;
    let count = select(tree_length(), 0u, single);
    if single { result = front_leaf_hidden(vec2<u32>(0u), -1.0, destination, eclipse, origin); }
    var reference = 0u;
    while reference < count {
        let node = load_node(reference, true);
        let bounds = node.bounds + vec4<u32>(origin, origin);
        var spread = 1.0;
        if !PLAIN_CIRCLE { spread = node_spread(node, reference, true); }
        let reached = aperture_node_class_for(bounds, destination, node.coc_min, node.coc_max, 1.0, 1.0, CHANNEL_MASK, spread);
        var hidden = 0.0;
        if node.weighted_valid > 0.0 && reached.empty_mask != CHANNEL_MASK {
            hidden = near_eclipse_node(node, reference, bounds, destination, eclipse, true);
        }
        if hidden == 0.0 {
            reference = node.subtree_end;
            continue;
        }
        if reached.accept_mask == CHANNEL_MASK && hidden > 0.0 {
            var dirt = vec4<f32>(1.0);
            if has_dirt() { dirt = dirt_node(bounds, destination, node.coc_min, node.coc_max, 1.0, spread); }
            if dirt.w > 0.0 {
                result.premul += node.weighted_premul * reached.coefficient * hidden * dirt;
                result.valid += node.weighted_valid * reached.coefficient * hidden;
                reference = node.subtree_end;
                continue;
            }
        }
        if hidden > 0.0 && is_edge_disk(node, reference, true) {
            let weights = edge_weights(node, edge_coc(node), 1.0, destination, CHANNEL_MASK);
            if weights.x >= 0.0 {
                result.premul += node.weighted_premul * weights * hidden * dirt_even_node(node, origin, destination, 1.0);
                result.valid += node.weighted_valid * weights * hidden;
                reference = node.subtree_end;
                continue;
            }
        }
        for (var child = 0u; child < 4u; child++) {
            if has_leaf(node, child) {
                result = add_integrals(result, front_leaf_hidden(leaf_position(node, child), hidden, destination, eclipse, origin));
            }
        }
        reference += 1u;
    }
    return result;
}

// Hidden part of the front leaf at `local`; `known` is the hidden fraction of its node, or -1.
fn front_leaf_hidden(local: vec2<u32>, known: f32, destination: vec2<u32>, eclipse: vec2<f32>, origin: vec2<u32>) -> LensIntegral {
    let leaf = disk_leaf(local, origin, destination, 1.0, 1.0, true, CHANNEL_MASK);
    if all(leaf.valid <= vec4<f32>(0.0)) { return leaf; }
    var hidden = known;
    if hidden < 0.0 {
        // A source in front of focus has its light cross over, so its rays run the other way than those from behind.
        let offset = vec2<f32>(local + origin) - vec2<f32>(destination);
        hidden = near_eclipse(destination, -offset, load_integral_pixel(local, true).coc, eclipse, 1.0);
    }
    return LensIntegral(leaf.premul * hidden, leaf.valid * hidden, vec4<f32>(0.0));
}

// The front sources that the picture layers in front leave visible, and the part of the aperture that they leave open.
struct SeenFront {
    front: LensIntegral,
    open: f32,
};

// Takes the `hidden` sources out of the `front` ones, with `open` of the aperture left. Where next to nothing is left
// the difference is noise, and nothing of it shows either, so the front stays as it is.
fn seen_front(front: LensIntegral, hidden: LensIntegral, open: f32) -> SeenFront {
    let trust = smoothstep(FAR_HIDDEN_RESIDUE, FAR_HIDDEN_TRUSTED, open);
    return SeenFront(
        LensIntegral(front.premul - trust * hidden.premul, max(front.valid - trust * hidden.valid, vec4<f32>(0.0)), front.presence),
        mix(1.0, open, trust),
    );
}

// `seen_front` of the `front` sources that the tree at `origin` holds for `destination`. With `filled` they fill the
// aperture, and what is left of them tells how much of it is open.
fn cut_front(front: LensIntegral, destination: vec2<u32>, origin: vec2<u32>, extent: vec2<u32>, filled: bool) -> SeenFront {
    let eclipse = near_eclipse_range(destination);
    if !has_eclipse(eclipse) { return SeenFront(front, 1.0); }
    let hidden = front_hidden_integral(destination, eclipse, origin, extent);
    if filled { return seen_front(front, hidden, 1.0 - hidden.valid.w / max(front.valid.w, 1.0e-6)); }
    return seen_front(front, hidden, open_aperture(destination, eclipse));
}

fn add_integrals(a: LensIntegral, b: LensIntegral) -> LensIntegral {
    return LensIntegral(a.premul + b.premul, a.valid + b.valid, a.presence + b.presence);
}

// Far node classification for the hidden integral. A plain circle needs only
// the disc test (far sources carry no aperture phase shift), which keeps the
// general aperture classifier out of the plain-circle pipeline.
fn far_hidden_node_class(bounds: vec4<u32>, destination: vec2<u32>, node: IntegralNode, index: u32) -> NodeClass {
    if !PLAIN_CIRCLE {
        var spread = 1.0;
        // Spherical aberration accepts no node of an image aperture, so the spread is not read for one.
        if has_shimmer() || (has_spherical() && (lens_flags() & GLOBAL_SIMPLE_DISC) != 0u) { spread = node_spread(node, index, false); }
        return aperture_node_class_for(bounds, destination, node.coc_min, node.coc_max, -1.0, 1.0, CHANNEL_MASK, spread);
    }
    var result = NodeClass(0u, 0u, vec4<f32>(0.0));
    let distances = node_distance_range(bounds, destination);
    if distances.x >= max(node.coc_max, GATHER_MIN_COC) + 0.5 {
        result.empty_mask = CHANNEL_MASK;
    } else if distances.y <= max(node.coc_min - 0.5, 0.0) && node.coc_min >= GATHER_MIN_COC {
        result.accept_mask = CHANNEL_MASK;
        result.coefficient = vec4<f32>(1.0);
    }
    return result;
}

// Hidden sums of the far leaf at `local`; see `far_walk_leaf`.
fn far_leaf_hidden(local: vec2<u32>, known: vec2<f32>, destination: vec2<u32>, occlusion: FarOcclusion, origin: vec2<u32>) -> FarWalk {
    var sums = far_walk_empty();
    let pixel = load_integral_pixel(local, false);
    if pixel.valid <= 0.0 || pixel.coc <= GATHER_MIN_COC { return sums; }
    let offset = vec2<f32>(local + origin) - vec2<f32>(destination);
    var hidden = known.x;
    var far = known.y;
    if hidden < 0.0 {
        let fractions = far_source_hidden(destination, offset, pixel.coc, occlusion);
        hidden = fractions.x;
        far = fractions.y;
    }
    if hidden <= 0.0 { return sums; }
    let weights = aperture_weight(destination, offset, -pixel.coc, 1.0) * (pixel.valid * hidden);
    sums.premul = pixel.premul * weights * dirt_light(destination, offset, -pixel.coc, 1.0);
    sums.valid = weights;
    if ECLIPSED { sums.cover.x = weights.w / hidden * max(far, 0.0); }
    return sums;
}

// Colour of the far gather whose hidden sources were already removed, leaving
// `premul` and `valid`; `hidden` is the removed validity of the alpha channel,
// whose visible part decides for every channel. When nearly everything was
// hidden the remainder is the difference of nearly equal sums, so the colour
// blends to the far surface's own colour `surface` rather than to noise or to
// the hidden background. The exact and streamed gathers share this rule;
// streaming applies it to the sums over all source chunks.
fn far_visible_color(premul: vec4<f32>, valid: vec4<f32>, hidden: f32, surface: vec4<f32>) -> vec4<f32> {
    let remainder = premul / max(valid, vec4<f32>(1.0e-6));
    if hidden <= 0.0 { return remainder; }
    let visible = valid.w / max(valid.w + hidden, 1.0e-6);
    let trust = smoothstep(FAR_HIDDEN_RESIDUE, FAR_HIDDEN_TRUSTED, visible);
    if trust <= 0.0 { return surface; }
    return mix(surface, remainder, trust);
}

// Colour of the far gather under a front layer of coverage `front`: the
// visible colour `color`, or `unhidden` without the eclipse. `visible` is the
// part of each channel's validity that the eclipse leaves. The sources that a
// lens sees past a near surface lie behind that surface in the image, where the
// far layer is a continuation of bounded width. Where less is visible than the
// front layer leaves open, in any channel, the continuation ended, and the
// eclipse fades out rather than showing the few sources that are left. Behind a picture layer nothing is a continuation.
fn eclipsed_far_color(color: vec4<f32>, unhidden: vec4<f32>, visible: vec4<f32>, front: f32) -> vec4<f32> {
    if front <= 0.0 || LAYERED { return color; }
    let found = min(min(visible.x, visible.y), min(visible.z, visible.w)) / max(1.0 - front, 1.0e-3);
    let trust = smoothstep(ECLIPSE_FOUND_FROM, ECLIPSE_FOUND_FULL, found);
    return mix(unhidden, color, trust);
}

// `eclipsed_far_color` of the gathered sums `premul` and `valid`, of which the
// sources that no surface hides sum to `remainder`, the part `hidden` of that
// validity which any surface hides and the part `far` of its alpha which the
// far surface hides alone, whose colour is `surface`. Where nearly every source
// is hidden, the colour falls back to the gather without the eclipse rather
// than to `surface`: behind a near surface the far surface is the continuation,
// which carries highlights from beside the near surface as sharp streaks.
fn eclipsed_gather_color(remainder: vec4<f32>, premul: vec4<f32>, valid: vec4<f32>, hidden: vec4<f32>, far: f32, surface: vec4<f32>, front: f32) -> vec4<f32> {
    let whole = premul / max(valid, vec4<f32>(1.0e-6));
    let open = 1.0 - far / max(valid.w, 1.0e-6);
    let unhidden = mix(surface, whole, smoothstep(FAR_HIDDEN_RESIDUE, FAR_HIDDEN_TRUSTED, open));
    let color = far_visible_color(remainder, valid - hidden, hidden.w, unhidden);
    let visible = (valid - hidden) / max(valid * open, vec4<f32>(1.0e-6));
    return eclipsed_far_color(color, unhidden, visible, front);
}

// Conservative far reach of the tile holding the pixel, without the bilinear
// tile blend: sources behind the far surface can only reach the pixel when it
// exceeds the behind CoC.
fn far_tile_reach(x: u32, y: u32) -> f32 {
    let tile_count = settings.frame.z * settings.frame.w;
    if arrayLength(&near_search_radii) < tile_count * 2u { return settings.radius.x; }
    let tile = (vec2<u32>(x, y) + settings.tile_origin) / 16u;
    let clamped = min(tile, settings.frame.zw - vec2<u32>(1u));
    return near_search_radii[tile_count + clamped.y * settings.frame.z + clamped.x];
}

// The tile radii ignore the aperture phase, which shifts a near source by its
// radius times this scale.
fn near_phase_scale() -> f32 {
    var scale = length(settings.radius.zw);
    if lens.filter_resolution.x > 0u && lens.filter_resolution.y > 0u {
        scale = max(scale, length(2.0 / vec2<f32>(lens.filter_resolution)));
    }
    return scale;
}

// Largest phase shift in pixels for which the tiles next to a pixel's own tile
// still account for every near source that can reach it: a source that the
// tile radii place one tile short reaches at most a tile further.
const NEAR_PHASE_TILE_MARGIN: f32 = 15.0;

// Whether a near source of a plain disc can reach the tile holding the pixel.
// The tile radii are conservative without the bilinear tile blend; where they
// are zero for the tile and its neighbours, the front, potential and local
// walks gather nothing. Lens effects that displace or enlarge sources beyond
// what the tile radii know (astigmatism, axial aberration) must not use it.
fn near_reachable(x: u32, y: u32) -> bool {
    if settings.radius.x * near_phase_scale() > NEAR_PHASE_TILE_MARGIN { return true; }
    let tile = vec2<i32>((vec2<u32>(x, y) + settings.tile_origin) / 16u);
    let last = vec2<i32>(settings.frame.zw) - vec2<i32>(1);
    let lower = max(tile - vec2<i32>(1), vec2<i32>(0));
    let upper = min(tile + vec2<i32>(1), last);
    for (var tile_y = lower.y; tile_y <= upper.y; tile_y++) {
        for (var tile_x = lower.x; tile_x <= upper.x; tile_x++) {
            if near_search_radii[u32(tile_y) * settings.frame.z + u32(tile_x)] > 0.0 { return true; }
        }
    }
    return false;
}

// What the far walk needs to know of the destination's own pixel.
struct FarCenter {
    near: LayerSample,
    far: LayerSample,
    blur: f32,
};

// Colour of the far layer behind the destination at `position`, whose far
// sources `hidden` are hidden; `front_alpha` is the front's coverage, which
// only an eclipsed gather reads.
fn far_background_at(position: vec2<u32>, center: FarCenter, hidden: LensIntegral, front_alpha: f32) -> vec4<f32> {
    let center_near = center.near;
    let center_far = center.far;
    var far = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    if center.blur > 0.0 {
        far = integrate_disk(position, -1.0, 1.0, false, vec2<u32>(0u), settings.frame.xy);
    }
    var far_color_value = far_visible_color(far.premul - hidden.premul, far.valid - hidden.valid, hidden.valid.w, center_far.color);
    if ECLIPSED && hidden.valid.w > 0.0 {
        far_color_value = eclipsed_gather_color(
            far.premul - hidden.premul, far.premul, far.valid, hidden.valid, hidden.presence.x, center_far.color, front_alpha,
        );
    }
    var far_background = vec4<f32>(0.0);
    for (var channel = 0u; channel < 4u; channel++) {
        if component(far.presence, channel) > 0.0 {
            set_component(&far_background, channel, component(far_color_value, channel));
        } else if center_near.valid > 0.0 && center_far.valid > 0.0 {
            set_component(&far_background, channel, component(center_far.color, channel));
        }
    }
    return far_under_near(far_background, center_near, center_far);
}

fn exact_pixel(position: vec2<u32>) -> vec4<f32> {
    let center = vec2<f32>(position) + vec2<f32>(0.5);
    let uv = texture_uv(center);
    let source_value = textureSampleLevel(source, linear_sampler, uv, 0.0);
    if settings.radius.x <= 0.0 { return source_value; }
    let center_near = sample_layer(center, 1.0, settings.samples.x, true);
    let center_far = sample_layer(center, 1.0, 1u, false);
    let center_blur = center_blur_weight(center_near, center_far);
    let near_radius = clamp(tile_radius(position.x, position.y, 0u), 0.0, settings.radius.x);
    let tile_count = settings.frame.z * settings.frame.w;
    var far_radius = abs(center_far.coc);
    if arrayLength(&near_search_radii) >= tile_count * 2u {
        far_radius = max(tile_radius(position.x, position.y, tile_count), far_radius);
    }
    far_radius = clamp(far_radius, 0.0, settings.radius.x);

    var front = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    var fused_potential = vec2<f32>(0.0);
    // The fused walk integrates its potential disc whether or not a front
    // source is in reach, so it is skipped where none is: most of a frame
    // behind the focal plane, and 6% to 12% of its time. The other walks
    // leave such regions at their first nodes; the same test gained them
    // nothing and cost the catseye gather 2.5%.
    let near_reach = !FUSED_CAPPED_CIRCLE || near_reachable(position.x, position.y);
    if !near_reach {
        // Both front terms are empty.
    } else if FUSED_CAPPED_CIRCLE {
        let fused = integrate_fused_capped_circle(position);
        front = fused.front;
        fused_potential = fused.potential;
    } else {
        front = integrate_disk(position, 1.0, 1.0, true, vec2<u32>(0u), settings.frame.xy);
    }
    var potential = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    let potential_radius = potential_radius_of(front);
    if max(max(front.valid.x, front.valid.y), max(front.valid.z, front.valid.w)) > 0.0 && potential_radius > 0.5 {
        if FUSED_CAPPED_CIRCLE && potential_radius == settings.radius.x {
            potential = LensIntegral(
                vec4<f32>(fused_potential.x), vec4<f32>(fused_potential.y), vec4<f32>(0.0),
            );
        } else if potential_fully_occupied(position, potential_radius) {
            // Inside a foreground surface the occupancy is one, which selects the
            // front's own validity as its normaliser; the walk would only confirm it.
            potential = LensIntegral(vec4<f32>(1.0), vec4<f32>(1.0), vec4<f32>(0.0));
        } else {
            potential = integrate_potential(position, potential_radius, 1.0, vec2<u32>(0u), settings.frame.xy);
        }
    }
    let occupancy = potential.premul / max(potential.valid, vec4<f32>(1.0e-6));
    let blend = front_interior_blend(occupancy);
    var open = 1.0;
    if LAYERED && front.valid.w > 0.0 {
        let seen = cut_front(front, position, vec2<u32>(0u), settings.frame.xy, all(blend >= vec4<f32>(1.0)));
        front = seen.front;
        open = seen.open;
    }
    let denominator = potential.valid * open * (vec4<f32>(1.0) - blend) + front.valid * blend;
    var front_result = front.premul / max(denominator, vec4<f32>(1.0e-6));
    let front_alpha = channel_alpha(front_result.w, front.valid / max(denominator, vec4<f32>(1.0e-6)));
    let front_alpha_sum = front_result.w;
    front_result /= max(front_alpha, vec4<f32>(1.0));
    front_result.w = clamp(front_result.w, 0.0, 1.0);

    var local = LocalIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec2<f32>(0.0));
    if near_reach { local = integrate_local(position, vec2<u32>(0u), settings.frame.xy); }
    let local_color = local.premul / max(local.local_weight, vec4<f32>(1.0e-6));
    let local_coverage = clamp(local.local_weight / max(local.support_weight, vec4<f32>(1.0e-6)), vec4<f32>(0.0), vec4<f32>(1.0));
    let local_occupancy = clamp(local.occupied_support / max(local.support_weight, vec4<f32>(1.0e-6)), vec4<f32>(0.0), vec4<f32>(1.0));
    let local_fill = local_interior_fill(local_occupancy, local.local_weight, center_near);
    let local_denominator = local_coverage * (vec4<f32>(1.0) - local_fill) + local_fill;
    var local_result = local_color * local_denominator;
    let local_alpha = channel_alpha(local_result.w, local_denominator);
    local_result /= max(local_alpha, vec4<f32>(1.0));
    local_result.w = clamp(local_result.w, 0.0, 1.0);
    let local_share = local_share_beside_front(local.split_front * open, denominator.w, front_alpha_sum);
    local_result *= local_share;

    var far_background: vec4<f32>;
    if ECLIPSED {
        var hidden = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
        if center_blur > 0.0 { hidden = read_far_hidden(position); }
        far_background = far_background_at(position, FarCenter(center_near, center_far, center_blur), hidden, front_result.w);
    } else {
        let index = exact_output_index(position);
        far_background = vec4<f32>(output[index], output[index + 1u], output[index + 2u], output[index + 3u]);
    }
    // As in `sampled_gather`: a centre that the local layer gathers fills only that layer's geometric gap with its own source.
    let local_hides = clamp(local_alpha, vec4<f32>(0.0), vec4<f32>(1.0)) * local_share;
    var source_gap = vec4<f32>(1.0) - local_hides;
    if center_near.valid > 0.0 && abs(center_near.coc) > GATHER_MIN_COC && local.local_weight.w > 0.0 { source_gap = vec4<f32>(1.0) - clamp(local_denominator, vec4<f32>(0.0), vec4<f32>(1.0)); }
    let under = local_result + source_value * ((1.0 - center_blur) * source_gap) + far_background * (center_blur * (vec4<f32>(1.0) - local_hides));
    return preserve_source_alpha_coverage(
        front_result + under * (vec4<f32>(1.0) - clamp(front_alpha, vec4<f32>(0.0), vec4<f32>(1.0))), source_value,
    );
}

// Bits 26 to 29 of a tile class mark the 8 px quadrants of the tile (row-major) that the gather leaves unwritten.
// Fast sets them to gather only its hard regions exactly; see `SKIPPED_QUADRANTS_SHIFT` in the runner.
const SKIPPED_QUADRANTS_SHIFT: u32 = 26u;
// Bit 30 of a tile class has the exact gather write only the tile's pixels at even coordinates of the tile grid;
// Fast interpolates the others where it fades the exact render out. See `SPARSE_TILE` in the runner.
const SPARSE_TILE_BIT: u32 = 30u;

// Returns the pixel of invocation `gid`: a gather runs in bands of rows, each its own dispatch.
fn band_position(gid: vec2<u32>) -> vec2<u32> {
    return gid + vec2<u32>(0u, settings.first_row);
}

// Returns the pixel that the exact gather's invocation `gid` writes, and whether it writes one. In a sparse tile the
// invocations of its first quadrant take the tile's even pixels and the others idle: every SIMD group that works is
// full, where skipping the odd pixels in place left three of four lanes idle at the same cost.
fn exact_position(gid: vec2<u32>) -> vec3<u32> {
    let grid = gid + settings.tile_origin;
    let tile = grid / 16u;
    if any(tile >= settings.frame.zw) || (tile_classes[tile.y * settings.frame.z + tile.x] & (1u << SPARSE_TILE_BIT)) == 0u {
        return vec3<u32>(gid, 1u);
    }
    let local = grid % 16u;
    let even = tile * 16u + local * 2u;
    if any(local >= vec2<u32>(8u)) || any(even < settings.tile_origin) { return vec3<u32>(gid, 0u); }
    return vec3<u32>(even - settings.tile_origin, 1u);
}

// Keep the complete source hierarchy but gather only the requested output.
// An empty region preserves the full-frame low-level diagnostic convention.
fn output_requested(position: vec2<u32>) -> bool {
    let cell = (position + settings.tile_origin) / 8u;
    let tile = cell / 2u;
    let quadrant = (cell.y % 2u) * 2u + cell.x % 2u;
    if (tile_classes[tile.y * settings.frame.z + tile.x] & (1u << (SKIPPED_QUADRANTS_SHIFT + quadrant))) != 0u { return false; }
    if any(lens.process_region.zw <= lens.process_region.xy) { return true; }
    let absolute = lens.full_region.xy + vec2<i32>(position);
    return all(absolute >= lens.process_region.xy) && all(absolute < lens.process_region.zw);
}

// Alpha of each channel of a layer whose alpha is `alpha` and whose channels' kernels cover `coverage`: the colour
// channels have alpha's density over their own coverage. Axial aberration gives the colour channels smaller kernels
// than alpha. Renormalising every channel by alpha's overshoot and hiding every channel behind the layer by alpha
// darkened those channels and tinted a uniform surface in front of the focal plane. Equal coverages, as without axial
// aberration, give every channel `alpha` exactly.
fn channel_alpha(alpha: f32, coverage: vec4<f32>) -> vec4<f32> {
    if all(coverage == vec4<f32>(coverage.w)) || coverage.w <= 0.0 { return vec4<f32>(alpha); }
    var alphas = alpha * coverage / coverage.w;
    alphas.w = alpha;
    return alphas;
}

// Share of the local layer that remains beside the front layer's part of the same pixels. A pixel of CoC 1 to 2 is
// split between the two layers. The local result is normalised by its own share and so carries the whole pixel; under
// `over` the front then added its share again wherever the pixel is transparent. `split_front` holds the alpha and the
// weight of the front's part, equal when opaque, `denominator` the front's normaliser and `front_alpha` its alpha
// before clamping.
fn local_share_beside_front(split_front: vec2<f32>, denominator: f32, front_alpha: f32) -> f32 {
    let scale = 1.0 / (max(denominator, 1.0e-6) * max(front_alpha, 1.0));
    let split_cover = clamp(split_front.y * scale, 0.0, 1.0);
    let split_alpha = clamp(split_front.x * scale, 0.0, split_cover);
    return (1.0 - split_cover) / max(1.0 - split_alpha, 1.0e-3);
}

fn preserve_source_alpha_coverage(result: vec4<f32>, source_value: vec4<f32>) -> vec4<f32> {
    // Convolution cannot make a fully opaque source partially transparent.
    // Non-uniform aperture masks can otherwise create coverage holes, including
    // at a one-pixel focal crossing. Preserve the input surface in that case.
    if settings.source_opaque != 0u && source_value.w >= 1.0 - 1.0e-6 {
        if result.w > 1.0e-6 {
            return vec4<f32>(result.xyz / result.w, 1.0);
        }
        return source_value;
    }
    if result.w <= 1.0e-6 && source_value.w > 0.0 {
        return source_value;
    }
    // The layers add up to one only up to rounding.
    return vec4<f32>(result.xyz, min(result.w, 1.0));
}

// The block gather buffer ends with one completion mark per workgroup for the
// far occlusion pass and one for the gather. A workgroup sets its mark after
// every invocation finished, so work the system aborts leaves a mark at zero:
// Metal reports an aborted command buffer to wgpu as completed.
const COMPLETION_PASSES: u32 = 2u;
const COMPLETION_FAR_OCCLUSION: u32 = 0u;
const COMPLETION_GATHER: u32 = 1u;
const COMPLETION_GROUP_SIDE: u32 = 8u;

// Workgroups per row and in total of a dispatch over the frame.
fn completion_groups() -> vec2<u32> {
    let columns = (settings.frame.x + COMPLETION_GROUP_SIDE - 1u) / COMPLETION_GROUP_SIDE;
    return vec2<u32>(columns, columns * ((settings.frame.y + COMPLETION_GROUP_SIDE - 1u) / COMPLETION_GROUP_SIDE));
}

// Length of the output buffer without its completion marks.
fn output_layout_length() -> u32 {
    return arrayLength(&output) - COMPLETION_PASSES * completion_groups().y;
}

// Sets the completion mark of workgroup `group` for `stage` once all its
// invocations arrive; call it in uniform control flow at the end of an entry point.
fn mark_completed(group: vec2<u32>, local_index: u32, stage: u32) {
    workgroupBarrier();
    if local_index != 0u { return; }
    let groups = completion_groups();
    let row = group.y + settings.first_row / COMPLETION_GROUP_SIDE;
    output[output_layout_length() + stage * groups.y + row * groups.x + group.x] = 1.0;
}

@compute @workgroup_size(8, 8, 1)
fn adaptive_convolution_high(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) local_index: u32,
) {
    let pixel = exact_position(band_position(gid.xy));
    if pixel.z != 0u { exact_gather_pixel(pixel.xy); }
    mark_completed(group.xy, local_index, COMPLETION_GATHER);
}

fn exact_gather_pixel(position: vec2<u32>) {
    if position.x >= settings.frame.x || position.y >= settings.frame.y || !output_requested(position) { return; }
    let color = exact_pixel(position);
    let index = exact_output_index(position);
    output[index] = color.x;
    output[index + 1u] = color.y;
    output[index + 2u] = color.z;
    output[index + 3u] = color.w;
    output[index + 4u] = color.w;
}

fn exact_output_index(position: vec2<u32>) -> u32 {
    return (position.y * settings.frame.x + position.x) * 5u;
}

// The far occlusion pass runs before the exact gather. It also walks the far
// layer and leaves each pixel's far background in the first four of that
// pixel's output slots; in the gather, the far walk shared the register budget
// of the front walks and cost up to a fifth of the frame more. An eclipsed
// gather needs the front's coverage for its far colour, so there the pass
// leaves the hidden far sources instead: the premultiplied sum and the
// alpha-channel validity. Apertures whose channels weigh differently (custom
// images, axial aberration) then get three more floats per pixel after the
// five-float layout for the red, green and blue validity; a plain disc weighs
// every channel alike and uses the alpha validity. The gather reads the slots
// before it overwrites them with its colour.
const FAR_HIDDEN_CHANNEL_FLOATS: u32 = 3u;
// Channel index of a buffer without the per-channel hidden validity.
const FAR_HIDDEN_CHANNEL_NONE: u32 = 0xffffffffu;

// Index of the red, green and blue hidden validity of `position` after the
// five-float layout, or FAR_HIDDEN_CHANNEL_NONE when the buffer has no room
// for them.
fn far_hidden_channel_index(position: vec2<u32>) -> u32 {
    // A plain disc weighs every channel alike; keeping the check out of its
    // pipelines measured about 4% of the exact gather.
    if PLAIN_CIRCLE { return FAR_HIDDEN_CHANNEL_NONE; }
    let pixels = settings.frame.x * settings.frame.y;
    if output_layout_length() < pixels * (5u + FAR_HIDDEN_CHANNEL_FLOATS) { return FAR_HIDDEN_CHANNEL_NONE; }
    return pixels * 5u + (position.y * settings.frame.x + position.x) * FAR_HIDDEN_CHANNEL_FLOATS;
}

// Index of the hidden validity of `position` that the far surface hides alone,
// in the last float per pixel of the buffer of an eclipsed gather.
fn far_only_index(position: vec2<u32>) -> u32 {
    return output_layout_length() - settings.frame.x * settings.frame.y + position.y * settings.frame.x + position.x;
}

fn read_far_hidden(position: vec2<u32>) -> LensIntegral {
    let index = exact_output_index(position);
    let premul = vec4<f32>(output[index], output[index + 1u], output[index + 2u], output[index + 3u]);
    var valid = vec4<f32>(output[index + 4u]);
    let channels = far_hidden_channel_index(position);
    if channels != FAR_HIDDEN_CHANNEL_NONE {
        valid = vec4<f32>(output[channels], output[channels + 1u], output[channels + 2u], valid.w);
    }
    var far_only = 0.0;
    if ECLIPSED { far_only = output[far_only_index(position)]; }
    return LensIntegral(premul, valid, vec4<f32>(far_only));
}

// Far sources hidden at `position` by the far surface in front of them, or
// zero when no far source at the pixel lies behind a less blurred far surface.
fn far_hidden_at(position: vec2<u32>) -> LensIntegral {
    let none = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    if settings.radius.x <= 0.0 { return none; }
    let center = vec2<f32>(position) + vec2<f32>(0.5);
    let center_far = sample_layer(center, 1.0, 1u, false);
    let probe = far_probe_radius(center_far);
    let reach = far_tile_reach(position.x, position.y);
    let behind = far_behind_reachable(reach, probe);
    let eclipse = near_eclipse_range(position);
    if !behind && !has_eclipse(eclipse) { return none; }
    let center_near = sample_layer(center, 1.0, settings.samples.x, true);
    if center_blur_weight(center_near, center_far) <= 0.0 { return none; }
    var occlusion = far_unoccluded();
    let deeper = FAR_DEEPER_SCALE * probe;
    var share = 0.0;
    var deeper_cover = vec4<f32>(0.0);
    if behind {
        let own = far_cover(position, probe, vec2<u32>(0u), settings.frame.xy);
        occlusion = far_occlusion_from_cover(probe, own.cover);
        if far_deeper_needed(own.cover, own.premul.x) && far_behind_reachable(reach, deeper) {
            deeper_cover = far_cover(position, deeper, vec2<u32>(0u), settings.frame.xy).cover;
            share = far_deeper_share(own.cover, own.premul.x, deeper_cover);
        }
        occlusion = far_shallow_occlusion(occlusion, deeper, share);
    }
    occlusion.eclipse = eclipse;
    var hidden = far_hidden_integral(position, occlusion, vec2<u32>(0u), settings.frame.xy);
    if share > 0.0 {
        occlusion = far_deeper_occlusion(far_occlusion_from_cover(deeper, deeper_cover), share);
        if occlusion.state != FAR_UNOCCLUDED {
            occlusion.eclipse = eclipse;
            hidden = add_integrals(hidden, far_hidden_integral(position, occlusion, vec2<u32>(0u), settings.frame.xy));
        }
    }
    return hidden;
}

@compute @workgroup_size(8, 8, 1)
fn adaptive_far_occlusion(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) local_index: u32,
) {
    let pixel = exact_position(band_position(gid.xy));
    if pixel.z != 0u { far_occlusion_pixel(pixel.xy); }
    mark_completed(group.xy, local_index, COMPLETION_FAR_OCCLUSION);
}

fn far_occlusion_pixel(position: vec2<u32>) {
    if position.x >= settings.frame.x || position.y >= settings.frame.y || !output_requested(position) { return; }
    let hidden = far_hidden_at(position);
    let index = exact_output_index(position);
    if !ECLIPSED {
        // The far walk runs here rather than in the gather, whose register
        // budget it shared with the front walks.
        var background = vec4<f32>(0.0);
        if settings.radius.x > 0.0 {
            let center = vec2<f32>(position) + vec2<f32>(0.5);
            let center_near = sample_layer(center, 1.0, settings.samples.x, true);
            let center_far = sample_layer(center, 1.0, 1u, false);
            background = far_background_at(position, FarCenter(center_near, center_far, center_blur_weight(center_near, center_far)), hidden, 0.0);
        }
        output[index] = background.x;
        output[index + 1u] = background.y;
        output[index + 2u] = background.z;
        output[index + 3u] = background.w;
        return;
    }
    output[index] = hidden.premul.x;
    output[index + 1u] = hidden.premul.y;
    output[index + 2u] = hidden.premul.z;
    output[index + 3u] = hidden.premul.w;
    output[index + 4u] = hidden.valid.w;
    if ECLIPSED { output[far_only_index(position)] = hidden.presence.x; }
    let channels = far_hidden_channel_index(position);
    if channels != FAR_HIDDEN_CHANNEL_NONE {
        output[channels] = hidden.valid.x;
        output[channels + 1u] = hidden.valid.y;
        output[channels + 2u] = hidden.valid.z;
    }
}

// `sampled_weight`, or with `warped` below the largest float the weight of a lens disc at the astigmatic distance
// `warped` that `astigmatic_offset` gave: the same weight without warping the distance again.
fn astigmatic_disc_weight(warped: vec2<f32>, coc: f32, search_radius: f32, footprint: f32, destination: vec2<u32>, distance: vec2<f32>) -> vec4<f32> {
    if warped.x < 3.0e38 {
        let radius = abs(coc);
        return aperture_sample(coc, warped, footprint) * search_radius * search_radius / max(radius * radius, 0.25);
    }
    return sampled_weight(destination, distance, coc, search_radius, footprint);
}
fn sampled_weight(destination: vec2<u32>, distance: vec2<f32>, coc: f32, search_radius: f32, footprint: f32) -> vec4<f32> {
    let lens_active = (lens_flags() & (GLOBAL_USE_NON_UNIFORM | GLOBAL_AXIAL_ABERRATION)) != 0u;
    if !lens_active && (lens_flags() & GLOBAL_SIMPLE_DISC) != 0u {
        let radius = abs(coc);
        let shifted = distance * pixel_aspect_scale() + select(vec2<f32>(0.0), settings.radius.zw * radius, coc > 0.0);
        let coverage = clamp((radius - length(shifted)) / footprint + 0.5, 0.0, 1.0);
        return vec4<f32>(search_radius * search_radius / max(radius * radius, 0.25) * coverage);
    }
    return aperture_weight_with_footprint(destination, distance, coc, search_radius, footprint);
}
// Sampled counterpart of `far_cover` over the smooth pattern of the budget:
// each in-frame sample of the far layer inside the probe disc counts once.
fn sampled_far_cover(center: vec2<f32>, radius: f32) -> FarWalk {
    var sums = far_walk_empty();
    for (var i = 0u; i < settings.samples.x; i++) {
        let offset_index = settings.samples.z + i * 2u;
        let offset = vec2<f32>(sample_offsets[offset_index], sample_offsets[offset_index + 1u]) * radius;
        let position = center + offset;
        if inside_frame(position) {
            let sample = sample_layer(position, radius, settings.samples.x, false);
            let blocked = max(sample.valid, 0.0) * far_blocking_weight(abs(sample.coc), radius);
            sums.cover += vec4<f32>(blocked, 1.0, offset * (1.0 - blocked));
            if sample.valid > 0.0 { sums.premul.x += far_second_surface(1.0 - blocked, abs(sample.coc), radius); }
        }
    }
    return sums;
}
// Weighted colour and weight sums of sampled far sources, and with ECLIPSED the
// same sums without the eclipse.
struct FarSum {
    sum: vec4<f32>,
    weight: vec4<f32>,
    unhidden_sum: vec4<f32>,
    unhidden_weight: vec4<f32>,
};

// Far sources sampled with the area-distributed pattern of `count` offsets at
// `offset_base`, scaled to the disc of `radius` around `destination` and
// squeezed into the bokeh footprint (`footprint_extent`), without the offsets
// inside `inner`, which a denser pass covers. Hidden sources are weighted out
// with `occlusion`; a second occluder (`again`) gives only what it hides, below zero. Each sample stands for the disc
// area over `count`, so passes with different counts add up.
fn sampled_far_disc(destination: vec2<u32>, count: u32, offset_base: u32, radius: f32, inner: f32, occlusion: FarOcclusion) -> FarSum {
    let center = vec2<f32>(destination) + vec2<f32>(0.5);
    let axis_count = select(1.0, select(8.0, 16.0, count >= 256u), count >= 64u);
    let sample_area = 1.0 / f32(max(count, 1u));
    let extent = footprint_extent();
    let whole = select(1.0, 0.0, occlusion.again);
    var result = FarSum(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    for (var i = 0u; i < count; i++) {
        let offset_index = offset_base + i * 2u;
        let pattern_offset = vec2<f32>(sample_offsets[offset_index], sample_offsets[offset_index + 1u]) * radius;
        if length(pattern_offset) < inner { continue; }
        let far_offset = pattern_offset * extent;
        let sample = sample_layer(center + far_offset, radius, count, false);
        if sample.valid > 0.0 && abs(sample.coc) > GATHER_MIN_COC {
            let weight = sampled_weight(destination, far_offset, sample.coc, radius, max(radius / axis_count, 1.0))
                * (sample_area * sample.valid);
            let hidden = far_source_hidden(destination, far_offset, abs(sample.coc), occlusion);
            let seen = weight * (whole - hidden.x);
            let color = sample.color * dirt_light(destination, far_offset, sample.coc, max(radius / axis_count, 1.0));
            result.sum += color * seen;
            result.weight += seen;
            if ECLIPSED {
                let unhidden = weight * (whole - hidden.y);
                result.unhidden_sum += color * unhidden;
                result.unhidden_weight += unhidden;
            }
        }
    }
    return result;
}

// The far gather weights a source by the inverse square of its CoC, so the
// least blurred sources, which only reach the destination from close by,
// dominate near the destination. An area-distributed pattern over a wide far
// disc gives that close region a few filtered samples: a thin far band blurred
// by a few pixels lost its colour to the strongly blurred surfaces around it,
// and a less blurred silhouette drew ribs over the wide blur beside it. The
// disc of the probe radius, at most FAR_INNER_FRACTION of the far radius, is
// therefore sampled separately with the smooth pattern and excluded from the
// wide pass. Both passes estimate the same area integral, so the split adds
// no seam.
const FAR_INNER_FRACTION: f32 = 0.25;

fn sampled_far_gather(destination: vec2<u32>, count: u32, offset_base: u32, far_radius: f32, probe: f32, occlusion: FarOcclusion) -> FarSum {
    let inner_radius = min(probe, FAR_INNER_FRACTION * far_radius);
    let outer = sampled_far_disc(destination, count, offset_base, far_radius, inner_radius, occlusion);
    let inner = sampled_far_disc(destination, settings.samples.x, settings.samples.z, inner_radius, 0.0, occlusion);
    return FarSum(outer.sum + inner.sum, outer.weight + inner.weight, outer.unhidden_sum + inner.unhidden_sum, outer.unhidden_weight + inner.unhidden_weight);
}

// A sampled pixel and the transmittance of its front layer, the blurred
// foreground: the part of everything under it that stays visible.
struct SampledColor {
    color: vec4<f32>,
    front_transmittance: f32,
};

// Pixels from the destination, in aspect-corrected distance, beyond which the support disc of CoC 2 weighs nothing:
// its radius, half the footprint of 1 and the inverse-foreground phase, far below a pixel. Only astigmatism moves
// sources further; weighing every sample against it cost 4 % of a catseye frame.
const SUPPORT_REACH: f32 = 4.0;

fn sampled_gather(destination: vec2<u32>, count: u32, offset_base: u32, near_radius: f32, far_radius: f32, source_value: vec4<f32>, center_near: LayerSample, center_far: LayerSample) -> SampledColor {
    let center = vec2<f32>(destination) + vec2<f32>(0.5);
    let lens_active = (lens_flags() & (GLOBAL_USE_NON_UNIFORM | GLOBAL_AXIAL_ABERRATION)) != 0u || (lens_flags() & GLOBAL_SIMPLE_DISC) == 0u;
    var local_sum = vec4<f32>(0.0);
    var local_weight = vec4<f32>(0.0);
    var support_weight = vec4<f32>(0.0);
    var occupied_support = vec4<f32>(0.0);
    var front_sum = vec4<f32>(0.0);
    var front_weight = vec4<f32>(0.0);
    var split_front = vec2<f32>(0.0);
    var occupied_area = vec4<f32>(0.0);
    var available_area = vec4<f32>(0.0);
    let axis_count = select(1.0, select(8.0, 16.0, count >= 256u), count >= 64u);
    let extent = footprint_extent();
    let center_blur = center_blur_weight(center_near, center_far);
    var occlusion = far_unoccluded();
    var deeper_share = 0.0;
    var deeper_cover = vec4<f32>(0.0);
    let probe = far_probe_radius(center_far);
    if center_blur > 0.0 && far_behind_reachable(far_radius, probe) {
        let own = sampled_far_cover(center, probe);
        occlusion = far_occlusion_from_cover(probe, own.cover);
        let deeper = FAR_DEEPER_SCALE * probe;
        if far_deeper_needed(own.cover, own.premul.x) && far_behind_reachable(far_radius, deeper) {
            deeper_cover = sampled_far_cover(center, deeper).cover;
            deeper_share = far_deeper_share(own.cover, own.premul.x, deeper_cover);
        }
        occlusion = far_shallow_occlusion(occlusion, deeper, deeper_share);
    }
    if center_blur > 0.0 || LAYERED { occlusion.eclipse = near_eclipse_range(destination); }
    let cuts_front = LAYERED && has_eclipse(occlusion.eclipse);
    var hidden_front = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    var open_area = 0.0;
    // A foreground disc lies shifted by its phase (`disc_phase`); a pattern centred on the destination left part of
    // it unsampled and drew the near blur up to a pixel off Accurate's.
    let near_phase = disc_phase(1.0) * near_radius / pixel_aspect_scale();
    let astigmatic = !PLAIN_CIRCLE && (lens_flags() & GLOBAL_USE_NON_UNIFORM) != 0u && (non_uniform_flags() & 0x10u) != 0u;
    // Astigmatism alone on a lens disc: one warp per sample serves its three weights.
    let astigmatic_disc = astigmatic && non_uniform_flags() == 0x10u
        && (lens_flags() & (GLOBAL_SIMPLE_DISC | GLOBAL_AXIAL_ABERRATION)) == GLOBAL_SIMPLE_DISC;
    for (var i = 0u; i < count; i++) {
        let offset_index = offset_base + i * 2u;
        let offset = vec2<f32>(sample_offsets[offset_index], sample_offsets[offset_index + 1u]);
        if near_radius > 0.5 {
            let pattern_radius = length(offset);
            let area_weight = 2.0 * pattern_radius * pattern_radius;
            let near_offset = offset * (near_radius * pattern_radius) * extent - near_phase;
            let position = center + near_offset;
            let sample_radius = near_radius * pattern_radius * 1.41421356237;
            let footprint = sample_radius / axis_count;
            let sample = sample_layer(position, sample_radius, count, true);
            var warped = vec2<f32>(3.402823e38);
            if astigmatic_disc { warped = near_offset + astigmatic_offset(destination, near_offset, true); }
            let optical_radius = abs(sample.coc);
            let front_fraction = smoothstep(1.0, 2.0, optical_radius);
            if inside_frame(position) {
                let potential = astigmatic_disc_weight(warped, near_radius, near_radius, footprint, destination, near_offset) * area_weight;
                available_area += potential;
                occupied_area += potential * (sample.valid * front_fraction);
                if cuts_front { open_area += potential.w * (1.0 - near_eclipse(destination, -near_offset, near_radius, occlusion.eclipse, 1.0)); }
                if astigmatic || length(near_offset * pixel_aspect_scale()) <= SUPPORT_REACH {
                    let support = astigmatic_disc_weight(warped, 2.0, near_radius, 1.0, destination, near_offset) * area_weight;
                    support_weight += support;
                    occupied_support += support * sample.valid;
                }
            }
            if sample.valid > 0.0 && optical_radius > 0.5 {
                let weight = astigmatic_disc_weight(warped, sample.coc, near_radius, footprint, destination, near_offset) * (sample.valid * area_weight);
                let local = weight * (1.0 - front_fraction);
                let front = weight * front_fraction;
                let color = sample.color * dirt_light(destination, near_offset, sample.coc, footprint);
                local_sum += color * local;
                local_weight += local;
                front_sum += color * front;
                front_weight += front;
                if cuts_front && front_fraction > 0.0 {
                    let hidden = near_eclipse(destination, -near_offset, optical_radius, occlusion.eclipse, 1.0);
                    hidden_front.premul += color * front * hidden;
                    hidden_front.valid += front * hidden;
                }
                if front_fraction < 1.0 { split_front += vec2<f32>(sample.color.w, 1.0) * front.w; }
            }
        }
    }
    var far = sampled_far_gather(destination, count, offset_base, far_radius, probe, occlusion);
    if deeper_share > 0.0 {
        let deeper = FAR_DEEPER_SCALE * probe;
        var second = far_deeper_occlusion(far_occlusion_from_cover(deeper, deeper_cover), deeper_share);
        second.eclipse = occlusion.eclipse;
        let hidden = sampled_far_gather(destination, count, offset_base, far_radius, probe, second);
        far.sum += hidden.sum;
        far.weight += hidden.weight;
        far.unhidden_sum += hidden.unhidden_sum;
        far.unhidden_weight += hidden.unhidden_weight;
    }
    let far_sum = far.sum;
    var far_weight = far.weight;
    if !lens_active {
        local_weight = vec4<f32>(local_weight.w);
        support_weight = vec4<f32>(support_weight.w);
        occupied_support = vec4<f32>(occupied_support.w);
        front_weight = vec4<f32>(front_weight.w);
        occupied_area = vec4<f32>(occupied_area.w);
        available_area = vec4<f32>(available_area.w);
        far_weight = vec4<f32>(far_weight.w);
    }
    var local_result = vec4<f32>(0.0);
    var local_cover = vec4<f32>(0.0);
    var local_hides = vec4<f32>(0.0);
    if local_weight.w > 0.0 && support_weight.w > 0.0 {
        let coverage = clamp(local_weight / max(support_weight, vec4<f32>(1.0e-6)), vec4<f32>(0.0), vec4<f32>(1.0));
        let occupancy = clamp(occupied_support / max(support_weight, vec4<f32>(1.0e-6)), vec4<f32>(0.0), vec4<f32>(1.0));
        let fill = local_interior_fill(occupancy, local_weight, center_near);
        local_cover = coverage * (vec4<f32>(1.0) - fill) + fill;
        local_result = local_sum / max(local_weight, vec4<f32>(1.0e-6)) * local_cover;
        let local_alpha = channel_alpha(local_result.w, local_cover);
        local_result /= max(local_alpha, vec4<f32>(1.0));
        local_result.w = clamp(local_result.w, 0.0, 1.0);
        local_hides = clamp(local_alpha, vec4<f32>(0.0), vec4<f32>(1.0));
    }
    var front_result = vec4<f32>(0.0);
    var front_hides = vec4<f32>(0.0);
    if front_weight.w > 0.0 && available_area.w > 0.0 {
        let occupancy = occupied_area / max(available_area, vec4<f32>(1.0e-6));
        let fill = front_interior_blend(occupancy);
        if cuts_front {
            let seen = seen_front(LensIntegral(front_sum, front_weight, vec4<f32>(0.0)), hidden_front, open_area / available_area.w);
            front_sum = seen.front.premul;
            front_weight = seen.front.valid;
            available_area *= seen.open;
            split_front *= seen.open;
        }
        let denominator = available_area * (vec4<f32>(1.0) - fill) + front_weight * fill;
        front_result = front_sum / max(denominator, vec4<f32>(1.0e-6));
        let front_alpha_sum = front_result.w;
        let front_alpha = channel_alpha(front_result.w, front_weight / max(denominator, vec4<f32>(1.0e-6)));
        front_result /= max(front_alpha, vec4<f32>(1.0));
        front_result.w = clamp(front_result.w, 0.0, 1.0);
        front_hides = clamp(front_alpha, vec4<f32>(0.0), vec4<f32>(1.0));
        let split = local_share_beside_front(split_front, denominator.w, front_alpha_sum);
        local_result *= split;
        local_hides *= split;
    }
    var far_background = vec4<f32>(0.0);
    if far_weight.w > 0.0 { far_background = far_sum / max(far_weight, vec4<f32>(1.0e-6)); }
    else if center_near.valid > 0.0 && center_far.valid > 0.0 { far_background = center_far.color; }
    if ECLIPSED && far_weight.w < far.unhidden_weight.w {
        let unhidden = far.unhidden_sum / max(far.unhidden_weight, vec4<f32>(1.0e-6));
        far_background = eclipsed_far_color(far_background, unhidden, far_weight / max(far.unhidden_weight, vec4<f32>(1.0e-6)), front_result.w);
    }
    far_background = far_under_near(far_background, center_near, center_far);
    // A centre that the local layer gathers is in it already: its own source fills only the local layer's geometric
    // gap, not the gap its transparency leaves, which counted a transparent pixel twice. Opaque content is unchanged.
    var source_gap = vec4<f32>(1.0) - local_hides;
    if center_near.valid > 0.0 && abs(center_near.coc) > GATHER_MIN_COC { source_gap = vec4<f32>(1.0) - local_cover; }
    let under = local_result + source_value * ((1.0 - center_blur) * source_gap) + far_background * (center_blur * (vec4<f32>(1.0) - local_hides));
    let color = preserve_source_alpha_coverage(
        front_result + under * (vec4<f32>(1.0) - front_hides), source_value,
    );
    return SampledColor(color, 1.0 - front_result.w);
}
fn sampled_pixel(position: vec2<u32>) -> SampledColor {
    let center = vec2<f32>(position) + vec2<f32>(0.5);
    let source_value = textureLoad(source, vec2<i32>(position), 0);
    let class_position = (position + settings.tile_origin) / 16u;
    let tile_class = tile_classes[class_position.y * settings.frame.z + class_position.x];
    if settings.radius.x <= 0.0 || ((lens_flags() & (GLOBAL_SIMPLE_DISC | GLOBAL_USE_NON_UNIFORM | GLOBAL_AXIAL_ABERRATION)) == GLOBAL_SIMPLE_DISC && tile_class == 0u) { return SampledColor(source_value, 1.0); }
    let center_near = sample_layer(center, 1.0, settings.samples.x, true);
    let center_far = sample_layer(center, 1.0, 1u, false);
    var near_radius = clamp(tile_radius(position.x, position.y, 0u), 0.0, settings.radius.x);
    var far_radius = abs(center_far.coc);
    let tile_count = settings.frame.z * settings.frame.w;
    if arrayLength(&near_search_radii) >= tile_count * 2u { far_radius = max(tile_radius(position.x, position.y, tile_count), far_radius); }
    far_radius = clamp(far_radius, 0.0, settings.radius.x);
    if (lens_flags() & GLOBAL_USE_NON_UNIFORM) != 0u && (non_uniform_flags() & 0x10u) != 0u {
        // The search radii reach as far as the warp lets each source (`astigmatic_reach` on the CPU); the samples
        // must cover that reach from here, within the largest radius.
        let real = vec2<f32>(lens.full_region.xy) + center;
        let reach = astigmatic_reach(real - settings.radius.x, real + settings.radius.x);
        near_radius = select(settings.radius.x, min(near_radius * reach, settings.radius.x), reach < 3.0e38);
        far_radius = select(max(settings.radius.x, 1.0), min(far_radius * reach, max(settings.radius.x, 1.0)), reach < 3.0e38);
    }
    if has_coma() {
        let reach = 1.0 + 2.0 * COMA_MAX * abs(lens.coma_amount);
        near_radius *= reach;
        far_radius *= reach;
    }
    // Every tile takes the detail pattern. Over a wide blur the smooth pattern's samples lie a fifth of the radius
    // apart, and texture the classifier calls smooth aliased into blotches up to 13 % off the exact render.
    return sampled_gather(position, settings.samples.y, settings.samples.w, near_radius, far_radius, source_value, center_near, center_far);
}
@compute @workgroup_size(8, 8, 1)
fn adaptive_convolution_sampled(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) local_index: u32,
) {
    sampled_gather_pixel(band_position(gid.xy));
    mark_completed(group.xy, local_index, COMPLETION_GATHER);
}

fn sampled_gather_pixel(position: vec2<u32>) {
    if position.x >= settings.frame.x || position.y >= settings.frame.y || !output_requested(position) { return; }
    let sampled = sampled_pixel(position);
    let index = (position.y * settings.frame.x + position.x) * 5u;
    output[index] = sampled.color.x;
    output[index + 1u] = sampled.color.y;
    output[index + 2u] = sampled.color.z;
    output[index + 3u] = sampled.color.w;
    // The fifth slot carries the front transmittance, which bounds how much
    // source detail the half-resolution Fast path adds back.
    output[index + 4u] = sampled.front_transmittance;
}

// Streaming uses source chunks in full-frame-local coordinates. Tree and
// texture indices remain chunk-local; origins are applied only for geometry.
struct AdaptiveStreamingSettings {
    source_origin: vec2<u32>,
    destination_origin: vec2<u32>,
    source_extent: vec2<u32>,
    output_extent: vec2<u32>,
    phase: u32,
    _padding0: u32,
    _padding1: u32,
    _padding2: u32,
};

@group(0) @binding(17) var<uniform> stream: AdaptiveStreamingSettings;

const STREAM_STRIDE: u32 = 79u;

fn stream_output_index(position: vec2<u32>) -> u32 {
    return (position.y * stream.output_extent.x + position.x) * STREAM_STRIDE;
}

fn stream_add_vec4(base: u32, offset: u32, value: vec4<f32>) {
    output[base + offset] += value.x;
    output[base + offset + 1u] += value.y;
    output[base + offset + 2u] += value.z;
    output[base + offset + 3u] += value.w;
}

fn stream_read_vec4(base: u32, offset: u32) -> vec4<f32> {
    return vec4<f32>(output[base + offset], output[base + offset + 1u], output[base + offset + 2u], output[base + offset + 3u]);
}

fn stream_write_vec4(base: u32, offset: u32, value: vec4<f32>) {
    output[base + offset] = value.x;
    output[base + offset + 1u] = value.y;
    output[base + offset + 2u] = value.z;
    output[base + offset + 3u] = value.w;
}

fn stream_center_phase(position: vec2<u32>, base: u32) {
    let source_local = stream.destination_origin - stream.source_origin + position;
    let center = vec2<f32>(source_local) + vec2<f32>(0.5);
    let source_value = textureSampleLevel(source, linear_sampler, texture_uv(center), 0.0);
    let center_near = sample_layer(center, 1.0, settings.samples.x, true);
    let center_far = sample_layer(center, 1.0, 1u, false);
    let global_position = stream.destination_origin + position;
    let far_reach = far_tile_reach(global_position.x, global_position.y);
    stream_write_vec4(base, 0u, source_value);
    stream_write_vec4(base, 4u, center_near.color);
    output[base + 8u] = center_near.coc;
    output[base + 9u] = center_near.valid;
    stream_write_vec4(base, 10u, center_far.color);
    output[base + 14u] = center_far.coc;
    output[base + 15u] = center_far.valid;
    stream_write_vec4(base, 16u, vec4<f32>(0.0, 0.0, far_reach, 0.0));
}

// Slot 64 holds the channels that far sources reach, as bits. With ECLIPSED
// slots 19 and 65 to 67 sum the colour of the hidden far sources, and slot 17
// the validity that the far surface hides alone.
//
// Probe radius of the far occluder at the accumulator `base`, or -1 when no
// source behind the far surface can reach the pixel. Slot 16 sums the hidden
// far validity over the source chunks for the final `far_visible_color` and
// slot 18 holds the far tile reach; the cover areas (blocked, total, open moment) accumulate in the result slots 68
// to 71, which only the final phase overwrites. Slots 72 and 73 hold `LocalIntegral.split_front`,
// 74 to 77 the cover of the deeper probe and 78 the area of a second surface.
fn stream_far_probe_radius(base: u32) -> f32 {
    let center_near = LayerSample(stream_read_vec4(base, 4u), output[base + 8u], output[base + 9u]);
    let center_far = LayerSample(stream_read_vec4(base, 10u), output[base + 14u], output[base + 15u]);
    if center_blur_weight(center_near, center_far) <= 0.0 { return -1.0; }
    let probe = far_probe_radius(center_far);
    if !far_behind_reachable(output[base + 18u], probe) { return -1.0; }
    return probe;
}

@compute @workgroup_size(8, 8, 1)
fn adaptive_convolution_stream_high(@builtin(global_invocation_id) gid: vec3<u32>) {
    let local = gid.xy;
    if local.x >= stream.output_extent.x || local.y >= stream.output_extent.y { return; }
    let base = stream_output_index(local);
    let destination = stream.destination_origin + local;
    if stream.phase == 0u {
        var front = integrate_disk(destination, 1.0, 1.0, true, stream.source_origin, stream.source_extent);
        if LAYERED && front.valid.w > 0.0 {
            front = cut_front(front, destination, stream.source_origin, stream.source_extent, false).front;
        }
        let probe = stream_far_probe_radius(base);
        if probe > 0.0 {
            let own = far_cover(destination, probe, stream.source_origin, stream.source_extent);
            stream_add_vec4(base, 68u, own.cover);
            let deeper = FAR_DEEPER_SCALE * probe;
            if far_behind_reachable(output[base + 18u], deeper) {
                output[base + 78u] += own.premul.x;
                stream_add_vec4(base, 74u, far_cover(destination, deeper, stream.source_origin, stream.source_extent).cover);
            }
        }
        stream_add_vec4(base, 20u, front.premul);
        stream_add_vec4(base, 24u, front.valid);
        output[base + 28u] = max(output[base + 28u], potential_radius_of(front));
    } else if stream.phase == 1u {
        let potential = integrate_potential(destination, output[base + 28u], 1.0, stream.source_origin, stream.source_extent);
        let local_integral = integrate_local(destination, stream.source_origin, stream.source_extent);
        let center_near = LayerSample(stream_read_vec4(base, 4u), output[base + 8u], output[base + 9u]);
        let center_far = LayerSample(stream_read_vec4(base, 10u), output[base + 14u], output[base + 15u]);
        let center_blur = center_blur_weight(center_near, center_far);
        var far = LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
        if center_blur > 0.0 {
            far = integrate_disk(destination, -1.0, 1.0, false, stream.source_origin, stream.source_extent);
            let probe = stream_far_probe_radius(base);
            let eclipse = near_eclipse_range(destination);
            if probe > 0.0 || has_eclipse(eclipse) {
                var occlusion = far_unoccluded();
                let deeper = FAR_DEEPER_SCALE * probe;
                var share = 0.0;
                if probe > 0.0 {
                    let cover = stream_read_vec4(base, 68u);
                    share = far_deeper_share(cover, output[base + 78u], stream_read_vec4(base, 74u));
                    occlusion = far_shallow_occlusion(far_occlusion_from_cover(probe, cover), deeper, share);
                }
                occlusion.eclipse = eclipse;
                var hidden = far_hidden_integral(destination, occlusion, stream.source_origin, stream.source_extent);
                if share > 0.0 {
                    occlusion = far_deeper_occlusion(far_occlusion_from_cover(deeper, stream_read_vec4(base, 74u)), share);
                    if occlusion.state != FAR_UNOCCLUDED {
                        occlusion.eclipse = eclipse;
                        hidden = add_integrals(hidden, far_hidden_integral(destination, occlusion, stream.source_origin, stream.source_extent));
                    }
                }
                far.premul -= hidden.premul;
                far.valid -= hidden.valid;
                output[base + 16u] += hidden.valid.w;
                if ECLIPSED {
                    output[base + 17u] += hidden.presence.x;
                    output[base + 19u] += hidden.premul.x;
                    output[base + 65u] += hidden.premul.y;
                    output[base + 66u] += hidden.premul.z;
                    output[base + 67u] += hidden.premul.w;
                }
            }
        }
        stream_add_vec4(base, 32u, potential.premul);
        stream_add_vec4(base, 36u, potential.valid);
        stream_add_vec4(base, 40u, local_integral.premul);
        stream_add_vec4(base, 44u, local_integral.local_weight);
        stream_add_vec4(base, 48u, local_integral.support_weight);
        stream_add_vec4(base, 52u, local_integral.occupied_support);
        output[base + 72u] += local_integral.split_front.x;
        output[base + 73u] += local_integral.split_front.y;
        stream_add_vec4(base, 56u, far.premul);
        stream_add_vec4(base, 60u, far.valid);
        output[base + 64u] = f32(u32(output[base + 64u]) | channel_bits(far.presence > vec4<f32>(0.0)));
    } else if stream.phase == 2u {
        stream_center_phase(local, base);
    } else {
        let source_value = stream_read_vec4(base, 0u);
        let center_near = LayerSample(stream_read_vec4(base, 4u), output[base + 8u], output[base + 9u]);
        let center_far = LayerSample(stream_read_vec4(base, 10u), output[base + 14u], output[base + 15u]);
        let front_premul = stream_read_vec4(base, 20u);
        let front_valid = stream_read_vec4(base, 24u);
        let potential_premul = stream_read_vec4(base, 32u);
        let potential_valid = stream_read_vec4(base, 36u);
        let occupancy = potential_premul / max(potential_valid, vec4<f32>(1.0e-6));
        let blend = front_interior_blend(occupancy);
        var open = 1.0;
        if LAYERED && potential_valid.w > 0.0 {
            open = cut_front(LensIntegral(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0)), destination, vec2<u32>(0u), vec2<u32>(0u), false).open;
        }
        let denominator = potential_valid * open * (vec4<f32>(1.0) - blend) + front_valid * blend;
        var front_result = front_premul / max(denominator, vec4<f32>(1.0e-6));
        let front_alpha = channel_alpha(front_result.w, front_valid / max(denominator, vec4<f32>(1.0e-6)));
        let front_alpha_sum = front_result.w;
        front_result /= max(front_alpha, vec4<f32>(1.0));
        front_result.w = clamp(front_result.w, 0.0, 1.0);
        let front_hides = clamp(front_alpha, vec4<f32>(0.0), vec4<f32>(1.0));

        let local_premul = stream_read_vec4(base, 40u);
        let local_weight = stream_read_vec4(base, 44u);
        let support_weight = stream_read_vec4(base, 48u);
        let occupied_support = stream_read_vec4(base, 52u);
        let local_color = local_premul / max(local_weight, vec4<f32>(1.0e-6));
        let local_coverage = clamp(local_weight / max(support_weight, vec4<f32>(1.0e-6)), vec4<f32>(0.0), vec4<f32>(1.0));
        let local_occupancy = clamp(occupied_support / max(support_weight, vec4<f32>(1.0e-6)), vec4<f32>(0.0), vec4<f32>(1.0));
        let local_fill = local_interior_fill(local_occupancy, local_weight, center_near);
        let local_denominator = local_coverage * (vec4<f32>(1.0) - local_fill) + local_fill;
        var local_result = local_color * local_denominator;
        let local_alpha = channel_alpha(local_result.w, local_denominator);
        local_result /= max(local_alpha, vec4<f32>(1.0));
        local_result.w = clamp(local_result.w, 0.0, 1.0);
        let split_front = vec2<f32>(output[base + 72u], output[base + 73u]) * open;
        let local_share = local_share_beside_front(split_front, denominator.w, front_alpha_sum);
        local_result *= local_share;

        let far_premul = stream_read_vec4(base, 56u);
        let far_valid = stream_read_vec4(base, 60u);
        let far_presence = u32(output[base + 64u]);
        let hidden_valid = output[base + 16u];
        var far_color_value = far_visible_color(far_premul, far_valid, hidden_valid, center_far.color);
        if ECLIPSED && hidden_valid > 0.0 {
            let hidden_premul = vec4<f32>(output[base + 19u], output[base + 65u], output[base + 66u], output[base + 67u]);
            // Channels of one lens hide nearly alike; the alpha validity stands for all of them.
            let hidden = vec4<f32>(hidden_valid);
            far_color_value = eclipsed_gather_color(
                far_premul, far_premul + hidden_premul, far_valid + hidden, hidden, output[base + 17u], center_far.color, front_result.w,
            );
        }
        var far_background = vec4<f32>(0.0);
        for (var channel = 0u; channel < 4u; channel++) {
            if (far_presence & (1u << channel)) != 0u { set_component(&far_background, channel, component(far_color_value, channel)); }
            else if center_near.valid > 0.0 && center_far.valid > 0.0 { set_component(&far_background, channel, component(center_far.color, channel)); }
        }
        far_background = far_under_near(far_background, center_near, center_far);
        let center_blur = center_blur_weight(center_near, center_far);
        let local_hides = clamp(local_alpha, vec4<f32>(0.0), vec4<f32>(1.0)) * local_share;
        var source_gap = vec4<f32>(1.0) - local_hides;
        if center_near.valid > 0.0 && abs(center_near.coc) > GATHER_MIN_COC && local_weight.w > 0.0 { source_gap = vec4<f32>(1.0) - clamp(local_denominator, vec4<f32>(0.0), vec4<f32>(1.0)); }
        let under = local_result + source_value * ((1.0 - center_blur) * source_gap) + far_background * (center_blur * (vec4<f32>(1.0) - local_hides));
        let result = preserve_source_alpha_coverage(
            vec4<f32>(
                front_result.x + under.x * (1.0 - front_hides.x),
                front_result.y + under.y * (1.0 - front_hides.y),
                front_result.z + under.z * (1.0 - front_hides.z),
                front_result.w + under.w * (1.0 - front_result.w),
            ),
            source_value,
        );
        stream_write_vec4(base, 68u, result);
    }
}

// This independent entry point compacts final pixels without changing the gather layout.
@group(0) @binding(18) var<storage, read_write> compact: array<f32>;

@compute @workgroup_size(64, 1, 1)
fn adaptive_stream_compact(@builtin(global_invocation_id) gid: vec3<u32>) {
    let pixel = gid.x;
    if pixel >= arrayLength(&compact) / 4u { return; }
    let source = pixel * STREAM_STRIDE + 68u;
    let destination = pixel * 4u;
    compact[destination] = output[source];
    compact[destination + 1u] = output[source + 1u];
    compact[destination + 2u] = output[source + 2u];
    compact[destination + 3u] = output[source + 3u];
}

// Bright discs of Unified (`scatter.rs`): small pixels much brighter than their surroundings are drawn as exact discs
// with the weights of the gather, because a sampled gather only hits them with a few samples and shows spiral ribs.
// `measure_discs` sums the weights of each disc, and `draw_discs` adds up, per pixel, the discs of its tile.

struct Disc {
    // Frame pixel (x, y) of the light.
    source: vec2<f32>,
    // Signed radius of the disc and signed CoC of the light, in pixels.
    radius: f32,
    coc: f32,
    // Light to spread over the disc; `measure_discs` divides it by the sum of the disc's weights.
    light: vec3<f32>,
    // Pixels that the disc reaches from the light.
    reach: f32,
    // Smallest and largest foreground CoC that can cut the disc, zero without any.
    front: vec2<f32>,
    // Width in pixels of the light that the disc stands for.
    width: f32,
    padding: f32,
};

struct DiscParams {
    // First frame pixel (x, y) of the band, and its size.
    band: vec4<u32>,
    // Tile columns, and the index of the band's first tile or of the first disc to measure.
    tiles_x: u32,
    first: u32,
    // Largest CoC of the picture layers in front.
    front_reach: f32,
    // Size of a pixel of the sampled gather in the discs' pixels: the thresholds of its occlusion are in its pixels.
    unit: f32,
    // CoC between two depths at which surfaces can hide lights.
    depth_step: f32,
};

@group(0) @binding(22) var<uniform> disc_params: DiscParams;
@group(0) @binding(23) var<storage, read_write> discs: array<Disc>;
// Where the list of each tile starts, and of one more, so that each ends where the next one starts; then the lists,
// and one mask per tile of the depths at which a surface behind the focus can hide a light.
@group(0) @binding(24) var<storage, read> disc_tiles: array<u32>;
@group(0) @binding(25) var disc_coc: texture_2d<f32>;
@group(0) @binding(26) var<storage, read> disc_transmittance: array<f32>;
@group(0) @binding(27) var<storage, read_write> disc_layer: array<f32>;

// Added to frame pixels, and taken from the lens's frame region by the host, so that a disc can be weighed where it
// leaves the frame.
const DISC_MARGIN: f32 = 65536.0;
// Side in pixels of the tiles that list their discs.
const DISC_TILE: u32 = 32u;
// Samples across a disc whose weights are summed; smaller discs are summed pixel by pixel.
const DISC_SAMPLES: i32 = 256;
// Share of a sample by which each row is shifted from the one before, so that a line of light is not missed.
const DISC_ROW_SHIFT: f32 = 0.61803399;
const DISC_MEASURERS: u32 = 64u;
// Background CoC of the gather at which a surface is too blurred to hide a light, and the range over which it stops.
const DISC_BLUR_LIMIT: f32 = 2.0;
const DISC_BLUR_RAMP: f32 = 1.5;
// CoC difference of the gather from which a nearer surface hides a light, and the range over which it does so.
const DISC_OCCLUDE_FROM: f32 = 1.0;
const DISC_OCCLUDE_RAMP: f32 = 2.0;

// Weights of `disc` for the pixel at `distance` from its light, over a square of `footprint` pixels.
fn disc_weight(disc: Disc, distance: vec2<f32>, footprint: f32) -> vec3<f32> {
    let pixel = vec2<u32>(disc.source - distance + vec2<f32>(DISC_MARGIN));
    return aperture_weight_with_footprint(pixel, distance, disc.radius, 1.0, footprint).xyz;
}

var<workgroup> disc_sums: array<vec3<f32>, 64>;

// The weights outside the frame count too: a disc that the frame edge cuts is no brighter inside.
@compute @workgroup_size(64)
fn measure_discs(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) part: u32) {
    let index = disc_params.first + group.x;
    let disc = discs[index];
    let side = 2 * i32(disc.reach) + 1;
    let step = (side + DISC_SAMPLES - 1) / DISC_SAMPLES;
    let samples = (side + step - 1) / step;
    let first = -(samples - 1) * step / 2;
    var sum = vec3<f32>(0.0);
    for (var at = i32(part); at < samples * samples; at += i32(DISC_MEASURERS)) {
        let row = at / samples;
        let offset = vec2<f32>(vec2<i32>(at % samples, row) * step + first);
        let shift = (fract(f32(row) * DISC_ROW_SHIFT) - 0.5) * f32(step - 1);
        sum += disc_weight(disc, offset + vec2<f32>(shift, 0.0), f32(step));
    }
    disc_sums[part] = sum * f32(step * step);
    workgroupBarrier();
    if part != 0u { return; }
    var total = vec3<f32>(0.0);
    for (var measurer = 0u; measurer < DISC_MEASURERS; measurer++) { total += disc_sums[measurer]; }
    // A channel without weight gets no light.
    discs[index].light = select(vec3<f32>(0.0), discs[index].light / max(total, vec3<f32>(1.0e-20)), total > vec3<f32>(0.0));
}

fn disc_coc_at(pixel: vec2<i32>) -> f32 {
    return textureLoad(disc_coc, clamp(pixel, vec2<i32>(0), vec2<i32>(textureDimensions(disc_coc)) - 1), 0).x;
}

// Whether a surface of CoC `here` can hide a background light by itself (`disc_sharp_hidden`).
fn disc_surface_hides(here: f32) -> bool {
    return here > -DISC_BLUR_LIMIT * disc_params.unit && here < FRONT_FULL_COC * disc_params.unit;
}

// How much of a background light of CoC `coc` the surfaces at `pixel` hide that are in focus or in front of it. A
// blurred foreground surface belongs to the front layer and is left to its transmittance or the eclipse: hiding the
// light there drew a hard cut through its disc along the silhouette. The hiding is averaged over 3x3 pixels to soften
// the silhouette; averaging the CoC instead made the seam between a near and a far surface read as in focus and drew a
// dark line through discs behind it.
fn disc_sharp_hidden(pixel: vec2<i32>, coc: f32) -> f32 {
    let unit = disc_params.unit;
    let size = vec2<i32>(textureDimensions(disc_coc));
    var sum = 0.0;
    var count = 0.0;
    for (var y = max(pixel.y - 1, 0); y <= min(pixel.y + 1, size.y - 1); y++) {
        for (var x = max(pixel.x - 1, 0); x <= min(pixel.x + 1, size.x - 1); x++) {
            count += 1.0;
            let here = textureLoad(disc_coc, vec2<i32>(x, y), 0).x;
            let sharp = saturate((here + DISC_BLUR_LIMIT * unit) / (DISC_BLUR_RAMP * unit));
            let nearer = saturate((here - coc - DISC_OCCLUDE_FROM * unit) / (DISC_OCCLUDE_RAMP * unit));
            sum += nearer * sharp * (1.0 - smoothstep(FRONT_MIN_COC * unit, FRONT_FULL_COC * unit, here));
        }
    }
    return sum / count;
}

// How much a surface of background CoC `here` blocks rays at the depth of CoC `depth`, of lights in front of which surfaces
// lie up to the CoC `deepest`: one over the depth's own range of CoCs, and zero half a range away.
fn disc_depth_blocks(here: f32, depth: f32, deepest: f32) -> f32 {
    return saturate(2.0 - 2.0 * abs(here - depth) / disc_params.depth_step) * far_blocking_weight(here, deepest);
}

// Largest difference in position, in pixels, and in CoC of two discs that share one ray: a lamp is drawn as a disc for each
// block of its pixels, and following all their rays took most of the time.
const DISC_SAME_LIGHT: vec3<f32> = vec3<f32>(4.0, 2.0, 1.0);

// Side in pixels of the cells whose depths `disc_tiles` holds before the masks of the tiles: `CELL` on the host.
const DEPTH_CELL: i32 = 16;

// Distance in pixels at which the surface behind a narrow one is looked up. At most half a cell, so that one of both sides lies
// in the cell of the ray.
const DISC_BEHIND_REACH: i32 = 8;

// How much the surface at the depth of CoC `depth` blocks behind a nearer one that hides it at `pixel`: as much as on both
// sides of it. Without this, light came through a reed along the stem of another one in front.
fn disc_blocked_behind(pixel: vec2<i32>, depth: f32, deepest: f32) -> f32 {
    var most = 0.0;
    for (var axis = 0; axis < 2; axis++) {
        let away = vec2<i32>(1 - axis, axis) * DISC_BEHIND_REACH;
        let side = disc_depth_blocks(-disc_coc_at(pixel - away), depth, deepest);
        if side > most { most = max(most, min(side, disc_depth_blocks(-disc_coc_at(pixel + away), depth, deepest))); }
    }
    return most;
}

// How much of a background light of CoC `coc` at `distance` the surfaces hide that lie between the focus and the light. The
// ray to the light crosses the depth of CoC `c` at `c / -coc` of the way, and a surface hides the light where its CoC is
// that of the depth. Only the `depths` of the tile's mask hold any surface. A ray that comes out from behind a surface has
// passed it, so nearer pixels do not count. Starting from the CoC of `pixel` itself cut the disc along the sharp outline of
// a blurred surface.
fn disc_far_hidden(pixel: vec2<i32>, distance: vec2<f32>, coc: f32, depths: u32) -> f32 {
    let deepest = -coc / FAR_BEHIND_SCALE;
    let step = disc_params.depth_step;
    let size = vec2<i32>(textureDimensions(disc_coc));
    let columns = (size.x + DEPTH_CELL - 1) / DEPTH_CELL;
    let first = arrayLength(&disc_tiles) + 1u - disc_tiles[0] - u32(columns * ((size.y + DEPTH_CELL - 1) / DEPTH_CELL));
    var hidden = 0.0;
    for (var left = depths; left != 0u && hidden < 1.0; left &= left - 1u) {
        let start = f32(firstTrailingBit(left)) * step;
        if start >= deepest { break; }
        let depth = start + 0.5 * step;
        let crossing = vec2<f32>(pixel) + distance * (depth / -coc);
        let corner = floor(crossing);
        // Most rays cross a depth where no surface is near.
        let cell = clamp(vec2<i32>(corner), vec2<i32>(0), size - 1) / DEPTH_CELL;
        if (disc_tiles[first + u32(cell.y * columns + cell.x)] & left & (~left + 1u)) == 0u { continue; }
        let share = crossing - corner;
        var blocked = vec4<f32>(0.0);
        var passed = vec4<bool>(false);
        for (var index = 0; index < 4; index++) {
            let here = -disc_coc_at(vec2<i32>(corner) + vec2<i32>(index & 1, index >> 1u));
            blocked[index] = disc_depth_blocks(here, depth, deepest);
            passed[index] = here < depth - step;
        }
        if any(passed) {
            blocked = select(blocked, vec4<f32>(disc_blocked_behind(vec2<i32>(crossing), depth, deepest)), passed);
        }
        hidden = max(hidden, mix(mix(blocked.x, blocked.y, share.x), mix(blocked.z, blocked.w, share.x), share.y));
    }
    return hidden;
}

// Whether a surface at or beside `pixel` can hide a background light by itself. Most of a disc lies on blurred
// background, where nothing needs testing.
fn disc_beside_sharp(pixel: vec2<i32>) -> bool {
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            if disc_surface_hides(disc_coc_at(pixel + vec2<i32>(x, y))) { return true; }
        }
    }
    return false;
}

// A foreground light belongs to the front layer, one normalised gather in which no near source hides another, so it is
// always seen, but for the rays that picture layers in front cut. A background light is hidden by nearer surfaces.
// Behind a blurred foreground it is dimmed by that foreground's transmittance, as the gather composites the front layer
// over the far one, unless the foreground eclipses its bokeh, which cuts its rays instead. Picture layers in front cut
// its rays too. They are composited over the result, so with them `disc_transmittance` holds a second value per pixel,
// after the first ones: one over what they leave open, by which every light gets brighter.
@compute @workgroup_size(8, 8)
fn draw_discs(@builtin(global_invocation_id) global: vec3<u32>) {
    let size = disc_params.band.zw;
    if any(global.xy >= size) { return; }
    let pixel = disc_params.band.xy + global.xy;
    let index = global.y * size.x + global.x;
    let tile = disc_params.first + (global.y / DISC_TILE) * disc_params.tiles_x + global.x / DISC_TILE;
    let sharp = disc_beside_sharp(vec2<i32>(pixel));
    let depths = disc_tiles[arrayLength(&disc_tiles) + 1u - disc_tiles[0] + tile];
    var front = select(saturate(disc_transmittance[index]), 1.0, ECLIPSED);
    var layers = vec2<f32>(0.0);
    var gain = 1.0;
    if LAYERED {
        gain = disc_transmittance[index + size.x * size.y];
        front = saturate(disc_transmittance[index]) * gain;
        layers = front_layer_ranges(vec2<f32>(pixel), disc_params.front_reach, false);
    }
    // Source and CoC of the light whose ray was followed last, and how much of it was hidden.
    var followed = vec3<f32>(0.0);
    var far_hidden = 0.0;
    var sum = vec3<f32>(0.0);
    for (var entry = disc_tiles[tile]; entry < disc_tiles[tile + 1u]; entry++) {
        let disc = discs[disc_tiles[entry]];
        let distance = disc.source - vec2<f32>(pixel);
        if dot(distance, distance) > disc.reach * disc.reach { continue; }
        let weight = disc_weight(disc, distance, 1.0);
        if all(weight <= vec3<f32>(0.0)) { continue; }
        var seen = 1.0;
        if disc.coc < 0.0 {
            seen = front;
            if sharp { seen *= 1.0 - disc_sharp_hidden(vec2<i32>(pixel), disc.coc); }
            if depths != 0u && seen > 0.0 {
                let light = vec3<f32>(disc.source, disc.coc);
                if any(abs(light - followed) > DISC_SAME_LIGHT) {
                    far_hidden = disc_far_hidden(vec2<i32>(pixel), distance, disc.coc, depths);
                    followed = light;
                }
                seen *= 1.0 - far_hidden;
            }
            if seen > 0.0 { seen *= 1.0 - near_eclipse(pixel, distance, abs(disc.radius), select(disc.front, layers, LAYERED), disc.width); }
        } else if LAYERED {
            seen = gain * (1.0 - near_eclipse(pixel, -distance, abs(disc.radius), layers, disc.width));
        }
        sum += disc.light * weight * seen * dirt_light(pixel + vec2<u32>(u32(DISC_MARGIN)), distance, disc.radius, 1.0).xyz;
    }
    disc_layer[index * 3u] = sum.x;
    disc_layer[index * 3u + 1u] = sum.y;
    disc_layer[index * 3u + 2u] = sum.z;
}
