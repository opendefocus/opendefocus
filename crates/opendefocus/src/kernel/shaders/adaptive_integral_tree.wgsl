// Builds the near and far integral trees of prepared layers on the GPU, in the
// preorder layout of `build_integral_topology` that `adaptive_convolution.wgsl`
// walks. One dispatch sums the nodes of one block size from their children, from
// the smallest blocks up, so the children of a node are complete when it runs.

struct TreeParams {
    // Frame width in pixels.
    width: u32,
    // Nodes in each tree.
    count: u32,
    // Half the side of the blocks this dispatch sums.
    half_size: u32,
    // Floats per pixel of the prepared layers.
    stride: u32,
    // Nonzero when the deviation records follow the nodes.
    deviations: u32,
    // Nodes per row of the two-dimensional dispatch.
    row: u32,
    _padding: vec2<u32>,
};

// Node sums of one tree, as `Summary` in `adaptive_integral.rs`, with the sum
// of squared colour that the deviation of the node needs.
struct Summary {
    premul: vec4<f32>,
    square: vec4<f32>,
    valid: f32,
    coc_min: f32,
    coc_max: f32,
    occupied: f32,
};

@group(0) @binding(0) var<uniform> params: TreeParams;
@group(0) @binding(1) var<storage, read> layers: array<f32>;
@group(0) @binding(2) var<storage, read> topology: array<vec4<u32>>;
// Eight words per node, then a deviation per node in whole records of eight.
@group(0) @binding(3) var<storage, read_write> near_nodes: array<u32>;
@group(0) @binding(4) var<storage, read_write> far_nodes: array<u32>;
// Sums of squared colour per node, near and far interleaved.
@group(0) @binding(5) var<storage, read_write> squares: array<vec4<f32>>;

// Bit of the first leaf-child flag in the last topology word; the half size of the block is below it.
const LEAF_FLAG_SHIFT: u32 = 28u;
// Smallest CoC radius of a pixel that the trees sum up, exclusive.
const MIN_SUMMED_COC: f32 = 0.5;
// Smallest CoC of a node without contributing pixels: `f32::MAX`.
const EMPTY_COC: f32 = 0x1.fffffep+127f;
// Threads per workgroup.
const WORKGROUP_SIZE: u32 = 64u;

fn empty_summary() -> Summary {
    return Summary(vec4<f32>(0.0), vec4<f32>(0.0), 0.0, EMPTY_COC, 0.0, 0.0);
}

// Sums of the pixel at `position` in the near or far tree, as
// `gather_integral_pixel` and `Summary::from_pixel` make them on the host.
fn leaf_summary(position: vec2<u32>, near: bool) -> Summary {
    let base = (position.y * params.width + position.x) * params.stride;
    var premul = vec4<f32>(0.0);
    var coc: f32;
    var valid: f32;
    if near {
        let layer_valid = layers[base + 10u];
        coc = max(layers[base + 8u], 0.0);
        // The near layer fades in over the first pixel of CoC.
        let transition = clamp(coc - 1.0, 0.0, 1.0);
        valid = layer_valid * (transition * transition * (3.0 - 2.0 * transition));
        if layer_valid > 0.0 {
            premul = vec4<f32>(layers[base], layers[base + 1u], layers[base + 2u], layers[base + 3u]) / layer_valid;
        }
    } else {
        valid = layers[base + 11u];
        coc = abs(layers[base + 9u]);
        if valid > 0.0 {
            premul = vec4<f32>(layers[base + 4u], layers[base + 5u], layers[base + 6u], layers[base + 7u]) / valid;
        }
    }
    var summary = empty_summary();
    summary.occupied = max(valid, 0.0);
    let clamped = clamp(valid, 0.0, 1.0);
    if clamped <= 0.0 || coc <= MIN_SUMMED_COC { return summary; }
    let weighted = clamped / (coc * coc);
    summary.premul = premul * weighted;
    summary.square = summary.premul * summary.premul;
    summary.valid = weighted;
    summary.coc_min = coc;
    summary.coc_max = coc;
    return summary;
}

fn add_summary(total: Summary, child: Summary) -> Summary {
    return Summary(
        total.premul + child.premul,
        total.square + child.square,
        total.valid + child.valid,
        min(total.coc_min, child.coc_min),
        max(total.coc_max, child.coc_max),
        total.occupied + child.occupied,
    );
}

fn node_word(index: u32, near: bool) -> u32 {
    if near { return near_nodes[index]; }
    return far_nodes[index];
}

fn set_node_word(index: u32, near: bool, value: u32) {
    if near { near_nodes[index] = value; } else { far_nodes[index] = value; }
}

// Sums of the finished node `index`.
fn load_summary(index: u32, near: bool) -> Summary {
    let base = index * 8u;
    var words: array<f32, 8>;
    for (var word = 0u; word < 8u; word++) { words[word] = bitcast<f32>(node_word(base + word, near)); }
    return Summary(
        vec4<f32>(words[0], words[1], words[2], words[3]),
        squares[index * 2u + select(1u, 0u, near)],
        words[6], words[4], words[5], words[7],
    );
}

// Writes the sums of node `index` over a block of `area` pixels, and its
// deviation as `append_node_deviations` defines it: the pixel count times the
// standard deviation of the summed colour, of its most varying channel, with
// alpha counted by the strongest colour channel for each unit of alpha.
fn store_summary(index: u32, near: bool, summary: Summary, area: f32) {
    let base = index * 8u;
    let words = array<f32, 8>(
        summary.premul.x, summary.premul.y, summary.premul.z, summary.premul.w,
        summary.coc_min, summary.coc_max, summary.valid, summary.occupied,
    );
    for (var word = 0u; word < 8u; word++) { set_node_word(base + word, near, bitcast<u32>(words[word])); }
    squares[index * 2u + select(1u, 0u, near)] = summary.square;
    if params.deviations == 0u { return; }
    let total = summary.premul;
    let spread = sqrt(max(summary.square * area - total * total, vec4<f32>(0.0)));
    var alpha_scale = 0.0;
    if total.w > 0.0 { alpha_scale = max(max(total.x, total.y), total.z) / total.w; }
    let deviation = max(max(max(spread.x, spread.y), spread.z), spread.w * alpha_scale);
    set_node_word(params.count * 8u + index, near, bitcast<u32>(deviation));
}

@compute @workgroup_size(WORKGROUP_SIZE)
fn build_tree_level(@builtin(global_invocation_id) id: vec3<u32>) {
    let index = id.y * params.row + id.x;
    if id.x >= params.row || index >= params.count { return; }
    let record = topology[index];
    let half_size = record.w & ((1u << LEAF_FLAG_SHIFT) - 1u);
    if half_size != params.half_size { return; }
    let lower = vec2<u32>(record.x & 0xffffu, record.x >> 16u);
    let upper = vec2<u32>(record.y & 0xffffu, record.y >> 16u);
    var near = empty_summary();
    var far = empty_summary();
    // Children follow their parent in preorder, each after the subtree of the one before.
    var child = index + 1u;
    for (var slot = 0u; slot < 4u; slot++) {
        let origin = lower + vec2<u32>(slot % 2u, slot / 2u) * half_size;
        if origin.x >= upper.x || origin.y >= upper.y { continue; }
        if ((record.w >> (LEAF_FLAG_SHIFT + slot)) & 1u) == 1u {
            near = add_summary(near, leaf_summary(origin, true));
            far = add_summary(far, leaf_summary(origin, false));
        } else {
            near = add_summary(near, load_summary(child, true));
            far = add_summary(far, load_summary(child, false));
            child = topology[child].z;
        }
    }
    let extent = upper - lower;
    let area = f32(extent.x * extent.y);
    store_summary(index, true, near, area);
    store_summary(index, false, far, area);
}
