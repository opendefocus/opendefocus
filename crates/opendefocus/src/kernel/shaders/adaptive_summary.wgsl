// What a gather needs to know about its prepared layers, so that the host does not have to read the layers themselves.
struct Params {
    width: u32,
    height: u32,
    tiles_x: u32,
    tiles_y: u32,
    // Position of the frame in its first tile.
    origin_x: u32,
    origin_y: u32,
    max_radius: f32,
    padding: u32,
};

// `TileSummary` of the runner.
struct Tile {
    far_coc: f32,
    near_coc: f32,
    capped: u32,
    near_pixels: u32,
    invalid: u32,
};

@group(0) @binding(0) var<uniform> params: Params;
// Every layer record of 12 floats, then the near edge distances.
@group(0) @binding(1) var<storage, read> layers: array<u32>;
@group(0) @binding(2) var<storage, read_write> tiles: array<Tile>;
@group(0) @binding(3) var<storage, read_write> crossings: array<u32>;
@group(0) @binding(4) var<storage, read_write> edge_distances: array<f32>;

const TILE_SIZE: u32 = 16u;
const LAYER_FLOATS: u32 = 12u;
const EXPONENT_BITS: u32 = 0x7f800000u;
// The constants below repeat those of `clear_flat_edges` in the runner.
const EDGE_DISTANCE_LIMIT: f32 = 8.0;
const FLAT_COVERAGE_GRADIENT: f32 = 1e-3;
const COVERAGE_NEIGHBORHOOD: i32 = 2;
const NO_EDGE: f32 = -1.0;
// The constants below repeat those of `focus_crossing_axes` in the runner.
const PIXELS_PER_WORD: u32 = 8u;
const BITS_PER_PIXEL: u32 = 4u;
const CROSSES_X: u32 = 1u;
const CROSSES_Y: u32 = 2u;
const NARROWER_Y: u32 = 4u;
const FOCUSED_COC: f32 = 0.25;
const FOCUSED_COVERAGE: f32 = 0.999;
const NARROW_BAND_COC: f32 = 1.5;
const REPAIR_REACH: u32 = 4u;

// Float `offset` of the layer record of `pixel`: 8 and 9 are the near and far CoC, 10 and 11 their coverage.
fn layer(pixel: u32, offset: u32) -> f32 { return bitcast<f32>(layers[pixel * LAYER_FLOATS + offset]); }

// Whether float `offset` of the record is infinite or no number. Compared as bits: a compiler may assume neither occurs.
fn is_unbounded(pixel: u32, offset: u32) -> bool {
    return (layers[pixel * LAYER_FLOATS + offset] & EXPONENT_BITS) == EXPONENT_BITS;
}

fn is_invalid(pixel: u32) -> bool {
    let coverage = vec2<f32>(layer(pixel, 10u), layer(pixel, 11u));
    return is_unbounded(pixel, 8u) || is_unbounded(pixel, 9u) || is_unbounded(pixel, 10u) || is_unbounded(pixel, 11u) ||
        any(coverage < vec2<f32>(0.0)) || any(coverage > vec2<f32>(1.0));
}

@compute @workgroup_size(1)
fn summarize_tiles(@builtin(global_invocation_id) tile: vec3<u32>) {
    if tile.x >= params.tiles_x || tile.y >= params.tiles_y { return; }
    let origin = vec2<u32>(params.origin_x, params.origin_y);
    let start = max(tile.xy * TILE_SIZE, origin) - origin;
    let end = min((tile.xy + vec2<u32>(1u)) * TILE_SIZE - origin, vec2<u32>(params.width, params.height));
    var summary = Tile(0.0, 0.0, 0u, 0u, 0u);
    for (var y = start.y; y < end.y; y++) {
        for (var x = start.x; x < end.x; x++) {
            let pixel = y * params.width + x;
            if is_invalid(pixel) { summary.invalid++; }
            if layer(pixel, 10u) > 0.0 {
                let near_coc = layer(pixel, 8u);
                summary.near_coc = max(summary.near_coc, near_coc);
                summary.near_pixels++;
                if near_coc == params.max_radius { summary.capped++; }
            }
            if layer(pixel, 11u) > 0.0 { summary.far_coc = min(summary.far_coc, layer(pixel, 9u)); }
        }
    }
    tiles[tile.y * params.tiles_x + tile.x] = summary;
}

// Whether the coverage changes around the pixel at `position`.
fn has_coverage_edge(position: vec2<i32>) -> bool {
    let size = vec2<i32>(i32(params.width), i32(params.height));
    let center = layer(u32(position.y * size.x + position.x), 10u);
    let start = max(position - vec2<i32>(COVERAGE_NEIGHBORHOOD), vec2<i32>(0));
    let end = min(position + vec2<i32>(COVERAGE_NEIGHBORHOOD), size - vec2<i32>(1));
    for (var y = start.y; y <= end.y; y++) {
        for (var x = start.x; x <= end.x; x++) {
            if abs(center - layer(u32(y * size.x + x), 10u)) > FLAT_COVERAGE_GRADIENT { return true; }
        }
    }
    return false;
}

fn coc_at(pixel: u32) -> f32 {
    return select(layer(pixel, 9u), layer(pixel, 8u), layer(pixel, 10u) > 0.0);
}

// CoC beside `pixel`, on the side of the focus where it changes least, when the focus band that crosses it along the
// axis of index `stride` is too narrow to resolve; zero otherwise. `place` is its position on that axis of `length`.
fn narrow_band_coc(pixel: u32, stride: u32, place: u32, length: u32) -> f32 {
    if place < REPAIR_REACH || place + REPAIR_REACH >= length { return 0.0; }
    let before = coc_at(pixel - stride);
    let after = coc_at(pixel + stride);
    let center = abs(coc_at(pixel));
    let least = min(abs(before), abs(after));
    if before * after >= 0.0 || center >= least || least <= NARROW_BAND_COC { return 0.0; }
    for (var step = 2u; step <= REPAIR_REACH; step++) {
        if coc_at(pixel - step * stride) * before <= 0.0 || coc_at(pixel + step * stride) * after <= 0.0 { return 0.0; }
    }
    return least;
}

fn focus_crossing_axes(position: vec2<u32>) -> u32 {
    let pixel = position.y * params.width + position.x;
    if layer(pixel, 10u) < FOCUSED_COVERAGE || abs(layer(pixel, 8u)) > FOCUSED_COC { return 0u; }
    let along_x = narrow_band_coc(pixel, 1u, position.x, params.width);
    let along_y = narrow_band_coc(pixel, params.width, position.y, params.height);
    return select(0u, CROSSES_X, along_x > 0.0) | select(0u, CROSSES_Y, along_y > 0.0) |
        select(0u, NARROWER_Y, along_y > along_x);
}

// Handles the pixels of one word of `crossings`, so that no two invocations write the same word.
@compute @workgroup_size(4, 8)
fn summarize_pixels(@builtin(global_invocation_id) gid: vec3<u32>) {
    let words = (params.width + PIXELS_PER_WORD - 1u) / PIXELS_PER_WORD;
    if gid.x >= words || gid.y >= params.height { return; }
    let first_distance = params.width * params.height * LAYER_FLOATS;
    var word = 0u;
    for (var slot = 0u; slot < PIXELS_PER_WORD; slot++) {
        let position = vec2<u32>(gid.x * PIXELS_PER_WORD + slot, gid.y);
        if position.x >= params.width { break; }
        let pixel = position.y * params.width + position.x;
        var distance = bitcast<f32>(layers[first_distance + pixel]);
        if distance >= 0.0 && distance < EDGE_DISTANCE_LIMIT && !has_coverage_edge(vec2<i32>(position)) { distance = NO_EDGE; }
        edge_distances[pixel] = distance;
        word |= focus_crossing_axes(position) << (slot * BITS_PER_PIXEL);
    }
    crossings[gid.y * words + gid.x] = word;
}
