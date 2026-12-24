// Water drops on glass in front of the lens. Every drop is a strong lens of its own, so close to its image that it
// shows all of the scene sharp: the source picture, small and upside down, out to the angle where water reflects all
// light back, which leaves its rim dark. fill and halve build a mip chain of the source, whose size is rounded up so
// that the levels of a part of the frame are those of the frame, refract writes what the drops show, with the share of
// each pixel that they cover as alpha.

struct Params {
    // Width and height of the window in pixels, seed of the drops, 0.
    window: vec4<u32>,
    // Full-frame pixel of the window's first texel, and the factors from pixels to physical pixels.
    place: vec4<f32>,
    // Radius of the largest drops in physical pixels, share of the places that hold a drop, how far a steep edge looks
    // in physical pixels, and the gain on the light in the drops.
    drops: vec4<f32>,
    // Time in frames at the speed of the drops, share of the columns of glass with a running drop, share of the fine
    // drops, and how irregular the outlines are.
    motion: vec4<f32>,
    // Direction in which the drops run, as the cosine and sine of its angle to the frame, and the point in physical
    // pixels that the glass turns about.
    fall: vec4<f32>,
    // Share by which blue bends more than green, how dark the rims are, what the map means (MAP_*), 0.
    look: vec4<f32>,
    // Full-frame pixel at which the map starts, and its size in pixels of the frame.
    map: vec4<f32>,
}

// The water at a point of the glass.
struct Surface {
    // Whether there is water.
    covered: bool,
    // How far from its place it looks, in physical pixels of the frame.
    bent: vec2<f32>,
    // Pixels of the picture per pixel of the water.
    shrink: f32,
    // How much of its light comes from the other side, as at the rim of a drop.
    edge: f32,
}

// A drop near a pixel.
struct Drop {
    // Middle in physical full-frame pixels.
    middle: vec2<f32>,
    // Factors from an offset to one where the outline is about a circle of radius one: along and across `turn`.
    scale: vec2<f32>,
    // Cosine and sine of the direction of `scale`.
    turn: vec2<f32>,
    // Height, which decides the drop that shows where two overlap, and the sine of the angle at which its surface
    // meets the glass.
    height: f32,
    steep: f32,
    // Phases and size of the waves of the outline.
    phases: vec2<f32>,
    waves: f32,
    // How much narrower the top is than the bottom.
    egg: f32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> frame: array<vec4<f32>>;
@group(0) @binding(2) var finer: texture_2d<f32>;
@group(0) @binding(3) var picture_sampler: sampler;
@group(0) @binding(4) var level: texture_storage_2d<rgba16float, write>;
@group(0) @binding(5) var<storage, read_write> layer: array<vec4<f32>>;
// Height of the water, its slopes per texel (x, y) and how much they change per texel, or placeholder.
@group(0) @binding(6) var water_map: texture_2d<f32>;

// Meanings of the map: the share of the drops that lie at every place, and the water itself.
const MAP_PLACEMENT: f32 = 1.0;
const MAP_HEIGHT: f32 = 2.0;
// Height up to which the glass of a map is dry.
const DRY: f32 = 0.001;
// Share of the drops that shrink as the map gets darker, before they are gone.
const MAP_SHRINKING: f32 = 0.2;

const LARGEST_HALF: f32 = 65504.0;
// Sizes of drops, each `SIZE_STEP` times the one before.
const SIZES: u32 = 5u;
const SIZE_STEP: f32 = 0.52;
// Edge of the cell that holds at most one drop, in radii of the largest drop of its size.
const CELL: f32 = 3.4;
// Share of the cell by which a drop strays from the middle, to either side.
const STRAY: f32 = 0.36;
// Largest distance of the outline from the middle of a drop, in radii: the waves times the stretch.
const LARGEST_OUTLINE: f32 = 2.7;
// Drops that a pixel can touch.
const MAX_NEAR: u32 = 12u;
// Width of a column of glass, distance between the drops that run down it, length of the trail that one leaves, and
// distance between the beads in it, in radii of the largest drops.
const COLUMN: f32 = 6.0;
const RUN_GAP: f32 = 32.0;
const TRAIL: f32 = 26.0;
const BEAD_GAP: f32 = 1.3;
// Radii that a drop runs in `RUN_FRAMES` frames, about one stop and go.
const RUN_LENGTH: f32 = 10.0;
const RUN_FRAMES: f32 = 40.0;
// How suddenly the surface goes over from one drop to another that touches it.
const JOIN: f32 = 3.0;
// Samples per pixel and axis.
const SAMPLES: u32 = 4u;
// Refractive index of water.
const WATER: f32 = 1.333;
// Sine of the tilt of the surface at which a drop looks as far as `Params.drops.z`, and the largest tilt that it looks
// through: just before all light reflects back.
const FULL_TILT: f32 = 0.72;
const LARGEST_TILT: f32 = 0.745;
// Range of the sine of the angle at which drops meet the glass, and that of drops that run.
const STEEP: vec2<f32> = vec2<f32>(0.62, 0.98);
const STEEP_RUNNING: f32 = 0.9;
// Power of the tilt with which the light through the surface fades to the dark rim.
const RIM: f32 = 14.0;
// Share of the light that the dark rim still shows, and how far it looks against the view.
const RIM_LIGHT: f32 = 0.35;
const REFLECTION_REACH: f32 = -0.6;
const TAU: f32 = 6.2831853;

@compute @workgroup_size(8, 8, 1)
fn fill(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(level);
    if id.x >= size.x || id.y >= size.y { return; }
    let texel = min(id.xy, params.window.xy - 1u);
    let color = frame[texel.y * params.window.x + texel.x].rgb;
    textureStore(level, id.xy, vec4<f32>(clamp(color, vec3<f32>(-LARGEST_HALF), vec3<f32>(LARGEST_HALF)), 1.0));
}

@compute @workgroup_size(8, 8, 1)
fn halve(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(level);
    if id.x >= size.x || id.y >= size.y { return; }
    let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(size);
    textureStore(level, id.xy, textureSampleLevel(finer, picture_sampler, uv, 0.0));
}

// Three even random numbers from zero up to one for a cell.
fn random(cell: vec2<i32>, size: u32, draw: u32) -> vec3<f32> {
    var v = vec3<u32>(bitcast<vec2<u32>>(cell), params.window.z * 64u + size * 8u + draw) * 1664525u + 1013904223u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    return vec3<f32>(v >> vec3<u32>(8u)) / 16777216.0;
}

// Where `offset` from the middle of `drop` lies: its direction and length in the drop's own round shape, one on the outline.
fn within(drop: Drop, offset: vec2<f32>) -> vec2<f32> {
    var along = vec2<f32>(dot(offset, drop.turn), dot(offset, vec2<f32>(-drop.turn.y, drop.turn.x))) * drop.scale;
    // The surface is smooth: the outline has less say towards the middle.
    let uneven = min(dot(along, along), 1.0);
    along.x *= 1.0 - drop.egg * clamp(along.y, -1.5, 1.0);
    let angle = atan2(along.y, along.x);
    let waves = 0.14 * cos(2.0 * angle + drop.phases.x) + 0.09 * cos(3.0 * angle + drop.phases.y)
        + 0.02 * cos(5.0 * angle + drop.phases.x + drop.phases.y);
    return along / (1.0 + drop.waves * waves * uneven);
}

// Direction on the glass in which the surface of `drop` falls away at `offset` from its middle, where it is `share` of
// the way to the outline: straight across the outline there, which is not away from the middle of an uneven drop.
fn downhill(drop: Drop, offset: vec2<f32>, share: f32) -> vec2<f32> {
    let step = 0.05 * drop.height;
    let slope = vec2<f32>(length(within(drop, offset + vec2<f32>(step, 0.0))), length(within(drop, offset + vec2<f32>(0.0, step)))) - share;
    return slope / max(length(slope), 1.0e-6);
}

// A column of glass, down which drops run one after the other.
struct Column {
    // Number of the column, and the phase of its winding path.
    index: i32,
    phase: f32,
    // How far its drops have run, in physical pixels, and how fast they run now, one on average.
    travel: f32,
    rate: f32,
}

// The column at `x` on the glass, `steps` columns to the right.
fn column_at(x: f32, steps: i32) -> Column {
    let index = i32(floor(x / (COLUMN * params.drops.x))) + steps;
    let own = random(vec2<i32>(index, 0), 5u, 0u);
    // A drop creeps, lets go and catches again: two waves that never line up slow it down and speed it up.
    let time = params.motion.x / RUN_FRAMES * mix(0.6, 1.5, own.x) + 50.0 * own.y;
    let slow = TAU * 0.37 * time + TAU * own.z;
    return Column(
        index,
        TAU * own.z,
        RUN_LENGTH * params.drops.x * (time - 0.1 * sin(TAU * time) - 0.3 / (TAU * 0.37) * sin(slow)) + own.y * 1000.0 * params.drops.x,
        1.0 - 0.63 * cos(TAU * time) - 0.3 * cos(slow),
    );
}

// Where the path of a column passes the height `y`.
fn path(column: Column, y: f32) -> f32 {
    let along = y / params.drops.x;
    let wind = 0.9 * sin(along / 7.0 + column.phase) + 0.5 * sin(along / 3.1 + 2.0 * column.phase);
    return params.drops.x * (COLUMN * (f32(column.index) + 0.5) + wind);
}

// `offset` on the glass as an offset in the frame, in physical pixels.
fn in_frame(offset: vec2<f32>) -> vec2<f32> {
    return offset.x * params.fall.xy + offset.y * vec2<f32>(-params.fall.y, params.fall.x);
}

// Share of the drops that the map leaves at `place` on the glass. Around the map its edge goes on: drops that hang into
// the frame have their middle outside.
fn allowed(place: vec2<f32>) -> f32 {
    if params.look.z != MAP_PLACEMENT { return 1.0; }
    let pixel = (in_frame(place) + params.fall.zw) / params.place.zw;
    return min(textureSampleLevel(water_map, picture_sampler, (pixel - params.map.xy) / params.map.zw, 0.0).x, 1.0);
}

// Radius of the drop with this `number` in a column, or zero where there is none.
fn running_radius(column: Column, number: f32) -> f32 {
    let own = random(vec2<i32>(column.index, i32(number)), 6u, 0u);
    if own.x >= params.motion.y { return 0.0; }
    let y = number * RUN_GAP * params.drops.x + column.travel;
    return params.drops.x * mix(0.75, 1.15, own.y) * sqrt(allowed(vec2<f32>(path(column, y), y)));
}

// How far the last drop that ran through a column is past the height `y`, and its radius, zero without one.
fn passed(column: Column, y: f32) -> vec2<f32> {
    let gap = RUN_GAP * params.drops.x;
    let place = (y - column.travel) / gap;
    let number = ceil(place);
    return vec2<f32>((number - place) * gap, running_radius(column, number));
}

// Share of its size that a drop at `middle` still has or has again after a running drop wiped the glass.
fn wiped(middle: vec2<f32>) -> f32 {
    if params.motion.y <= 0.0 { return 1.0; }
    let column = column_at(middle.x, 0);
    let last = passed(column, middle.y);
    let trail = TRAIL * params.drops.x;
    if last.x > trail || abs(middle.x - path(column, middle.y)) > 1.2 * last.y { return 1.0; }
    return smoothstep(0.6 * trail, trail, last.x);
}

// Adds the running drops near `place` on the glass, and the beads they leave behind.
fn running(place: vec2<f32>, found: ptr<function, array<Drop, MAX_NEAR>>) -> u32 {
    if params.motion.y <= 0.0 { return 0u; }
    var count = 0u;
    let unit = params.drops.x;
    let gap = RUN_GAP * unit;
    for (var steps = -1; steps <= 1; steps++) {
        let column = column_at(place.x, steps);
        let number = round((place.y - column.travel) / gap);
        let radius = running_radius(column, number);
        let y = number * gap + column.travel;
        let middle = vec2<f32>(path(column, y), y);
        if radius > 0.0 && distance(place, middle) < 2.2 * radius + 1.0 {
            let stretch = 1.05 + 0.25 * column.rate;
            (*found)[count] = Drop(middle, vec2<f32>(sqrt(stretch), 1.0 / stretch) / radius, vec2<f32>(1.0, 0.0), radius,
                STEEP_RUNNING, vec2<f32>(column.phase), 0.3 * params.motion.w, 0.35);
            count += 1u;
        }
        let nearest = i32(round(place.y / (BEAD_GAP * unit)));
        for (var bead = nearest - 1; bead <= nearest + 1; bead++) {
            let own = random(vec2<i32>(column.index, bead), 7u, 0u);
            let height = (f32(bead) + 0.5 * (own.x - 0.5)) * BEAD_GAP * unit;
            let last = passed(column, height);
            let left = 1.0 - last.x / (TRAIL * unit);
            if last.y <= 0.0 || left <= 0.0 || last.x < last.y || own.y > 0.8 { continue; }
            let at = vec2<f32>(path(column, height) + 0.5 * (own.y - 0.4) * unit, height);
            let size = last.y * mix(0.14, 0.42, own.z) * sqrt(left) * sqrt(allowed(at));
            if size <= 0.0 { continue; }
            if distance(place, at) > 2.2 * size + 1.0 { continue; }
            (*found)[count] = Drop(at, vec2<f32>(1.1, 0.9) / size, vec2<f32>(1.0, 0.0), size,
                mix(STEEP.x, STEEP.y, own.x), TAU * own.xz, params.motion.w, 0.0);
            count += 1u;
            if count == MAX_NEAR { return count; }
        }
    }
    return count;
}

// The drops that touch the pixel at `place` on the glass.
fn nearby(place: vec2<f32>, found: ptr<function, array<Drop, MAX_NEAR>>) -> u32 {
    var count = running(place, found);
    var largest = params.drops.x;
    for (var size = 0u; size < SIZES; size++) {
        let cell_side = CELL * largest;
        let home = vec2<i32>(floor(place / cell_side));
        for (var index = 0; index < 9; index++) {
            let cell = home + vec2<i32>(index % 3, index / 3) - 1;
            // A drop lands, dries up slowly, and another lands elsewhere in its cell.
            let life = random(cell, size, 3u);
            let age = params.motion.x / mix(900.0, 3000.0, life.x) + life.y;
            let born = cell + vec2<i32>(7919, 104729) * i32(floor(age));
            let first = random(born, size, 0u);
            // Drops come in groups: whole patches of glass stay nearly dry.
            let patch_place = (vec2<f32>(cell) + 0.5) * cell_side / (12.0 * params.drops.x);
            let patches = 0.5 + 0.5 * sin(patch_place.x + 2.1 * sin(patch_place.y * 0.8)) * sin(1.3 * patch_place.y + f32(params.window.z % 64u));
            let fine = select(2.0 * params.motion.z * (1.0 - 0.13 * f32(size)), 1.0, size == 0u);
            let most = params.drops.y * (0.35 + 1.3 * patches) * fine;
            if first.z >= most { continue; }
            let second = random(born, size, 1u);
            var full_radius = largest * mix(0.55, 1.0, second.x);
            let middle = (vec2<f32>(cell) + 0.5 + STRAY * (2.0 * first.xy - 1.0)) * cell_side;
            if distance(place, middle) > LARGEST_OUTLINE * full_radius + 1.0 { continue; }
            let share = allowed(middle);
            if first.z >= most * share { continue; }
            // A drop shrinks away under a map that turns dark, and does not vanish at once.
            if share < 1.0 { full_radius *= sqrt(min((most * share - first.z) / (most * min(1.0 - share, MAP_SHRINKING)), 1.0)); }
            let size_now = smoothstep(0.0, 0.01, fract(age)) * sqrt(1.0 - 0.95 * smoothstep(0.5, 1.0, fract(age)));
            let radius = full_radius * size_now * wiped(middle);
            if radius <= 0.0 { continue; }
            let third = random(born, size, 2u);
            // Gravity pulls some drops long; the others are about round.
            let stretch = 1.0 + 0.6 * pow(second.y, 3.0);
            let lean = 0.35 * (second.z - 0.5);
            if count == MAX_NEAR { return count; }
            (*found)[count] = Drop(
                middle,
                vec2<f32>(1.0 / stretch, stretch) / radius,
                vec2<f32>(sin(lean), cos(lean)),
                radius,
                mix(STEEP.x, STEEP.y, third.x),
                TAU * third.yz,
                // Surface tension pulls small drops round.
                1.6 * params.motion.w * pow(0.7, f32(size)),
                0.0,
            );
            count += 1u;
        }
        largest *= SIZE_STEP;
    }
    return count;
}

// The point of the glass in front of the physical position `place`.
fn on_glass(place: vec2<f32>) -> vec2<f32> {
    let offset = place - params.fall.zw;
    return vec2<f32>(dot(offset, params.fall.xy), dot(offset, vec2<f32>(-params.fall.y, params.fall.x)));
}

// How far a surface looks to the side where the sine of its tilt is `tilt`, one at FULL_TILT, and the change with it.
fn bend(tilt: f32) -> vec2<f32> {
    let sine = min(tilt, LARGEST_TILT);
    let angle = asin(WATER * sine) - asin(sine);
    let change = WATER / sqrt(1.0 - WATER * WATER * sine * sine) - 1.0 / sqrt(1.0 - sine * sine);
    let full = tan(asin(WATER * FULL_TILT) - asin(FULL_TILT));
    return vec2<f32>(tan(angle), change / (cos(angle) * cos(angle))) / full;
}

// `position` mirrored back into the window, whose sides are those of the frame wherever a drop looks past them.
fn mirrored(position: vec2<f32>) -> vec2<f32> {
    let size = vec2<f32>(params.window.xy);
    return size - abs(size - abs(position));
}

// The picture at `offset` physical pixels from the texel position `from_here`, its colours spread along the offset. Every
// sample of a pixel takes other wavelengths, so that a light becomes a smooth spectrum and not three lights.
fn view(from_here: vec2<f32>, offset: vec2<f32>, shrink: f32, sample: u32) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(finer));
    let taps = f32(SAMPLES * SAMPLES);
    let wavelength = 2.0 * (f32((7u * sample + 3u) % (SAMPLES * SAMPLES)) + 0.5) / taps - 1.0;
    let gap = 2.0 * params.look.x * length(offset) / taps;
    let lod = log2(max(max(shrink / f32(SAMPLES), gap), 1.0));
    var color = vec3<f32>(0.0);
    for (var channel = 0u; channel < 3u; channel++) {
        let part = 1.0 + params.look.x * (f32(channel) - 1.0 + wavelength);
        let uv = mirrored(from_here + part * offset / params.place.zw) / size;
        color[channel] = textureSampleLevel(finer, picture_sampler, uv, lod)[channel];
    }
    return color;
}

// The water of the first `count` drops of `near` at `place` on the glass.
fn drops_at(near: ptr<function, array<Drop, MAX_NEAR>>, count: u32, place: vec2<f32>) -> Surface {
    // Where drops touch, their water flows together: the surface follows the higher one, with a soft change between.
    var covered = false;
    var edge = 1.0;
    var glass = vec2<f32>(0.0);
    var shrink = 0.0;
    var weights = 0.0;
    for (var candidate = 0u; candidate < count; candidate++) {
        let drop = (*near)[candidate];
        let offset = place - drop.middle;
        let share = length(within(drop, offset));
        if share >= 1.0 { continue; }
        covered = true;
        let height = drop.height * (1.0 - share * share);
        let weight = pow(height + 1.0e-3 * drop.height, JOIN);
        let look = bend(share * drop.steep);
        // The view through the drop is upside down: its left side looks to the right.
        glass -= weight * params.drops.z * look.x * downhill(drop, offset, share);
        shrink += weight * params.drops.z * look.y * drop.steep * max(drop.scale.x, drop.scale.y);
        weights += weight;
        edge = min(edge, rim(share * drop.steep));
    }
    if !covered { return Surface(); }
    return Surface(true, in_frame(glass / weights), shrink / weights, edge);
}

// Share of the light that a surface reflects back, where the sine of its tilt is `tilt`.
fn rim(tilt: f32) -> f32 { return pow(min(tilt / LARGEST_TILT, 1.0), RIM); }

// The water that the map holds at the full-frame position `pixel`.
fn mapped_at(pixel: vec2<f32>) -> Surface {
    let uv = (pixel - params.map.xy) / params.map.zw;
    // The glass around the map is dry.
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) { return Surface(); }
    let texel = textureSampleLevel(water_map, picture_sampler, uv, 0.0);
    if texel.x <= DRY { return Surface(); }
    // From texels to physical pixels. White is as high as the radius of the largest drops.
    let scale = vec2<f32>(textureDimensions(water_map)) / (params.map.zw * params.place.zw);
    let slope = params.drops.x * scale * texel.yz;
    let steepness = length(slope);
    let slant = inverseSqrt(1.0 + steepness * steepness);
    let tilt = steepness * slant;
    let look = params.drops.z * bend(tilt);
    // The view through the water is upside down: where it falls away to the left, it looks to the right.
    let bent = look.x * slope / max(steepness, 1.0e-6);
    let turning = params.drops.x * max(scale.x, scale.y) * max(scale.x, scale.y) * texel.w * slant * slant * slant;
    return Surface(true, bent, look.y * turning, rim(tilt));
}

@compute @workgroup_size(8, 8, 1)
fn refract(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= params.window.x || id.y >= params.window.y { return; }
    let index = id.y * params.window.x + id.x;
    layer[index] = vec4<f32>(0.0);
    let aspect = params.place.zw;
    let corner = params.place.xy + vec2<f32>(id.xy);
    let mapped = params.look.z == MAP_HEIGHT;
    var near: array<Drop, MAX_NEAR>;
    var count = 0u;
    if !mapped {
        count = nearby(on_glass((corner + 0.5) * aspect), &near);
        if count == 0u { return; }
    }
    var sum = vec4<f32>(0.0);
    for (var sample = 0u; sample < SAMPLES * SAMPLES; sample++) {
        let inside = (vec2<f32>(vec2<u32>(sample % SAMPLES, sample / SAMPLES)) + 0.5) / f32(SAMPLES);
        var water: Surface;
        if mapped { water = mapped_at(corner + inside); } else { water = drops_at(&near, count, on_glass((corner + inside) * aspect)); }
        if !water.covered { continue; }
        let from_here = vec2<f32>(id.xy) + inside;
        var color = view(from_here, water.bent, water.shrink, sample);
        // Towards the rim the surface reflects ever more of the light back, and shows a faint view of the other side. Dark
        // edges only take light away, so a bright reflection shows without them too.
        if water.edge > 0.01 {
            let reflected = RIM_LIGHT * view(from_here, REFLECTION_REACH * water.bent, water.shrink, sample);
            let change = reflected - color;
            color += water.edge * (max(change, vec3<f32>(0.0)) + params.look.y * min(change, vec3<f32>(0.0)));
        }
        sum += vec4<f32>(params.drops.w * color, 1.0);
    }
    layer[index] = sum / f32(SAMPLES * SAMPLES);
}
