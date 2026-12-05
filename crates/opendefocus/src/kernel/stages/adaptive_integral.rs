//! Hierarchical integral trees of prepared pixels, packed into the 8-word GPU node layout that the exact Accurate gather walks.
use glam::{UVec2, Vec4};

use std::vec::Vec;

/// Bit of the first leaf-child flag in the last topology word; the block's half size is below it.
const LEAF_FLAG_SHIFT: u32 = 28;
/// Sums of one tree node in storage order. Where the node lies follows from its preorder index and is shared by the
/// trees of a frame; see [`build_integral_topology`].
#[derive(Clone, Copy, Debug)]
#[repr(C, align(16))]
pub struct IntegralNode {
    /// Sum over the node of premultiplied colour weighted by validity divided by CoC squared.
    pub weighted_premul: Vec4,
    /// Smallest CoC radius among the node's contributing pixels.
    pub coc_min: f32,
    /// Largest CoC radius among the node's contributing pixels.
    pub coc_max: f32,
    /// Sum over the node of validity divided by CoC squared.
    pub weighted_valid: f32,
    /// Sum over the node of front occupancy, used by the potential-coverage integral.
    pub occupied_area: f32,
}

impl IntegralNode {
    /// Pack into the 8-u32 storage-buffer layout used by the renderer.
    #[allow(
        clippy::inline_always,
        reason = "keeps the existing forced inlining of the packing path"
    )]
    #[inline(always)]
    pub fn pack(self) -> [u32; 8] {
        let premul = self.weighted_premul.to_array();
        [
            premul[0].to_bits(),
            premul[1].to_bits(),
            premul[2].to_bits(),
            premul[3].to_bits(),
            self.coc_min.to_bits(),
            self.coc_max.to_bits(),
            self.weighted_valid.to_bits(),
            self.occupied_area.to_bits(),
        ]
    }
}

/// Prepared source pixel. `premul` has geometric validity factored out;
/// `valid` carries that coverage, and `occupied` carries the chosen front
/// occupancy for the separate potential-disk integral.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IntegralPixel {
    /// Premultiplied linear colour with geometric validity removed.
    pub premul: Vec4,
    /// CoC radius of the pixel in pixels.
    pub coc: f32,
    /// Coverage weight of the pixel, in [0, 1].
    pub valid: f32,
    /// Geometric occupancy used by the potential-coverage integral.
    pub occupied: f32,
}

#[derive(Clone, Copy)]
/// Accumulated statistics of a subtree: weighted colour, validity, CoC range and occupancy.
struct Summary {
    /// Sum of premultiplied colour, weighted by validity over CoC squared.
    premul: Vec4,
    /// Sum of weighted validity.
    valid: f32,
    /// Smallest CoC in the subtree; `f32::MAX` while the subtree is empty.
    coc_min: f32,
    /// Largest CoC in the subtree.
    coc_max: f32,
    /// Sum of front occupancy.
    occupied: f32,
}

impl Summary {
    /// Identity for `add`: an empty subtree.
    const EMPTY: Self = Self {
        premul: Vec4::ZERO,
        valid: 0.0,
        coc_min: f32::MAX,
        coc_max: 0.0,
        occupied: 0.0,
    };

    /// Summarizes one pixel. Invisible pixels and pixels with a CoC of 0.5 or less contribute only occupancy; others contribute weighted colour and validity.
    fn from_pixel(pixel: IntegralPixel) -> Self {
        let valid = pixel.valid.clamp(0.0, 1.0);
        let radius = pixel.coc.max(0.0);
        let occupied = pixel.occupied.max(0.0);
        if valid <= 0.0 || radius <= 0.5 {
            return Self {
                occupied,
                ..Self::EMPTY
            };
        }
        let weighted_valid = valid / (radius * radius);
        Self {
            premul: pixel.premul * weighted_valid,
            valid: weighted_valid,
            coc_min: radius,
            coc_max: radius,
            occupied,
        }
    }

    /// Packs the summary into the storage layout of its node.
    fn pack(self) -> [u32; 8] {
        IntegralNode {
            weighted_premul: self.premul,
            coc_min: self.coc_min,
            coc_max: self.coc_max,
            weighted_valid: self.valid,
            occupied_area: self.occupied,
        }
        .pack()
    }

    /// Adds `child` into this summary.
    fn add(&mut self, child: Self) {
        self.premul += child.premul;
        self.valid += child.valid;
        self.coc_min = self.coc_min.min(child.coc_min);
        self.coc_max = self.coc_max.max(child.coc_max);
        self.occupied += child.occupied;
    }
}

/// Largest frame side the packed topology can hold: its bounds are 16-bit.
pub const MAX_INTEGRAL_SIDE: u32 = u16::MAX as u32;

/// Builds `K` preorder hierarchies over the same frame directly in the packed storage layout consumed by GPU gather,
/// without an intermediate node vector. `load_pixel` returns the pixel of each tree. The trees share their topology,
/// so one traversal reads every source pixel once instead of once per tree.
///
/// # Panics
/// Panics when a side is zero or above [`MAX_INTEGRAL_SIDE`].
pub fn build_integral_trees_packed<F, const K: usize>(
    width: u32,
    height: u32,
    load_pixel: F,
) -> [Vec<[u32; 8]>; K]
where
    F: Fn(UVec2) -> [IntegralPixel; K] + Sync,
{
    let root_size = integral_root_size(width, height);
    let extent = UVec2::new(width, height);
    let node_count = block_node_count(extent, UVec2::ZERO, root_size);
    let mut trees: [Vec<[u32; 8]>; K] = std::array::from_fn(|_| vec![[0; 8]; node_count]);
    let _ = build_block(
        trees.each_mut().map(Vec::as_mut_slice),
        &load_pixel,
        extent,
        UVec2::ZERO,
        root_size,
    );
    trees
}

/// Builds the topology shared by the trees of a `width` by `height` frame, one record per preorder node: the packed
/// lower corner (x, y in 16 bits each), the packed exclusive upper corner, the exclusive end of the node's subtree,
/// and the half size of its block with a flag per leaf child in the top four bits.
///
/// # Panics
/// Panics when a side is zero or above [`MAX_INTEGRAL_SIDE`].
pub fn build_integral_topology(width: u32, height: u32) -> Vec<[u32; 4]> {
    let root_size = integral_root_size(width, height);
    let mut topology = Vec::with_capacity(dyadic_node_count(width, height, root_size));
    let _ = build_topology(
        &mut topology,
        UVec2::new(width, height),
        UVec2::ZERO,
        root_size,
    );
    topology
}

/// Nodes in each tree of a `width` by `height` frame, as [`build_integral_topology`] lays them out.
///
/// # Panics
/// Panics when a side is zero or above [`MAX_INTEGRAL_SIDE`].
pub fn integral_node_count(width: u32, height: u32) -> usize {
    dyadic_node_count(width, height, integral_root_size(width, height))
}

/// Side of the root block of a `width` by `height` frame.
///
/// # Panics
/// Panics when a side is zero or above [`MAX_INTEGRAL_SIDE`].
pub fn integral_root_size(width: u32, height: u32) -> u32 {
    assert!(
        (1..=MAX_INTEGRAL_SIDE).contains(&width) && (1..=MAX_INTEGRAL_SIDE).contains(&height),
        "integral tree dimensions must be nonzero and 16-bit"
    );
    width.max(height).next_power_of_two()
}

/// Counts the nodes of the dyadic tree for a `width` by `height` frame with the given root size.
/// A block clipped to a single bottom-right pixel is a leaf and is not stored as a node.
fn dyadic_node_count(width: u32, height: u32, root_size: u32) -> usize {
    let mut count = 0usize;
    let mut block_size = root_size;
    while block_size > 1 {
        let columns = width.div_ceil(block_size);
        let rows = height.div_ceil(block_size);
        let last_width = width - (columns - 1) * block_size;
        let last_height = height - (rows - 1) * block_size;
        let leaf_corner = usize::from(last_width == 1 && last_height == 1);
        count += (columns as usize) * (rows as usize) - leaf_corner;
        block_size /= 2;
    }
    count
}

/// What a block of the hierarchy is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    /// Outside the frame.
    Empty,
    /// One pixel, visited at its parent.
    Leaf,
    /// A node with the exclusive upper corner of its part of the frame.
    Node(UVec2),
}

/// Classifies the block at `origin` with side `block_size` in a frame of `extent`.
fn classify_block(extent: UVec2, origin: UVec2, block_size: u32) -> Block {
    if origin.x >= extent.x || origin.y >= extent.y {
        return Block::Empty;
    }
    let upper = (origin + UVec2::splat(block_size)).min(extent);
    if upper - origin == UVec2::ONE {
        Block::Leaf
    } else {
        Block::Node(upper)
    }
}

/// Origin of child `slot` of the block at `origin` whose children have side `half_size`.
fn child_origin(origin: UVec2, slot: u32, half_size: u32) -> UVec2 {
    origin + UVec2::new(slot % 2, slot / 2) * half_size
}

/// Appends the topology of the block at `origin` in preorder and returns what the block is.
fn build_topology(
    topology: &mut Vec<[u32; 4]>,
    extent: UVec2,
    origin: UVec2,
    block_size: u32,
) -> Block {
    let block = classify_block(extent, origin, block_size);
    let Block::Node(upper) = block else {
        return block;
    };
    let index = topology.len();
    topology.push([origin.x | origin.y << 16, upper.x | upper.y << 16, 0, 0]);
    let half_size = block_size / 2;
    let mut leaves = half_size;
    for slot in 0..4 {
        let child = build_topology(
            topology,
            extent,
            child_origin(origin, slot, half_size),
            half_size,
        );
        if child == Block::Leaf {
            leaves |= 1 << (LEAF_FLAG_SHIFT + slot);
        }
    }
    topology[index][2] = topology.len() as u32;
    topology[index][3] = leaves;
    block
}

/// Nodes in the subtree of the block at `origin` with side `block_size`, itself included.
fn block_node_count(extent: UVec2, origin: UVec2, block_size: u32) -> usize {
    match classify_block(extent, origin, block_size) {
        Block::Empty | Block::Leaf => 0,
        Block::Node(upper) => dyadic_node_count(upper.x - origin.x, upper.y - origin.y, block_size),
    }
}

/// Largest block that is built on one thread.
const SERIAL_BLOCK_SIZE: u32 = 256;

/// Takes the first `count` nodes off the front of every tree in `rest`.
fn take_front<'a, const K: usize>(
    rest: &mut [&'a mut [[u32; 8]]; K],
    count: usize,
) -> [&'a mut [[u32; 8]]; K] {
    rest.each_mut().map(|nodes| {
        let (front, back) = std::mem::take(nodes).split_at_mut(count);
        *nodes = back;
        front
    })
}

/// Builds the subtree of every tree for the block at `origin` with side `block_size`, large blocks on several threads.
/// `trees` hold exactly its nodes, in the preorder of [`build_integral_topology`]. Returns each subtree summary.
fn build_block<F, const K: usize>(
    mut trees: [&mut [[u32; 8]]; K],
    load_pixel: &F,
    extent: UVec2,
    origin: UVec2,
    block_size: u32,
) -> [Summary; K]
where
    F: Fn(UVec2) -> [IntegralPixel; K] + Sync,
{
    let is_node = matches!(classify_block(extent, origin, block_size), Block::Node(_));
    if block_size <= SERIAL_BLOCK_SIZE || !is_node || crate::parallel::thread_count() == 1 {
        return build_subtree(&mut trees, &mut 0, load_pixel, extent, origin, block_size);
    }
    let half_size = block_size / 2;
    let roots = take_front(&mut trees, 1);
    let tasks = (0..4)
        .map(|slot| {
            let origin = child_origin(origin, slot, half_size);
            let nodes = take_front(&mut trees, block_node_count(extent, origin, half_size));
            move || build_block(nodes, load_pixel, extent, origin, half_size)
        })
        .collect();
    let mut summaries = [Summary::EMPTY; K];
    for child in crate::parallel::run_all(tasks) {
        add_summaries(&mut summaries, child);
    }
    for (root, summary) in roots.into_iter().zip(summaries) {
        root[0] = summary.pack();
    }
    summaries
}

/// Adds the summary of a child to that of its parent, for every tree.
fn add_summaries<const K: usize>(summaries: &mut [Summary; K], child: [Summary; K]) {
    for (summary, child) in summaries.iter_mut().zip(child) {
        summary.add(child);
    }
}

/// Builds the subtree of every tree for the block at `origin` with side `block_size`, writing its nodes from index
/// `next` on in preorder and advancing it. Returns each subtree summary.
fn build_subtree<F, const K: usize>(
    trees: &mut [&mut [[u32; 8]]; K],
    next: &mut usize,
    load_pixel: &F,
    extent: UVec2,
    origin: UVec2,
    block_size: u32,
) -> [Summary; K]
where
    F: Fn(UVec2) -> [IntegralPixel; K],
{
    match classify_block(extent, origin, block_size) {
        Block::Empty => return [Summary::EMPTY; K],
        Block::Leaf => return load_pixel(origin).map(Summary::from_pixel),
        Block::Node(_) => {}
    }
    let index = *next;
    *next += 1;
    let half_size = block_size / 2;
    let mut summaries = [Summary::EMPTY; K];
    for slot in 0..4 {
        let origin = child_origin(origin, slot, half_size);
        let child = build_subtree(trees, next, load_pixel, extent, origin, half_size);
        add_summaries(&mut summaries, child);
    }
    for (nodes, summary) in trees.iter_mut().zip(summaries) {
        nodes[index] = summary.pack();
    }
    summaries
}

#[cfg(test)]
/// Tests for the packed integral tree.
mod tests {
    use super::*;

    #[test]
    /// Verifies that bounds nest, leaves cover every pixel once and both builders agree on the node count.
    fn dyadic_tree_layout_handles_odd_and_degenerate_frames() {
        for (width, height) in [(1, 1), (1, 13), (13, 1), (2, 2), (3, 5), (7, 9), (17, 13)] {
            let [nodes] =
                build_integral_trees_packed(width, height, |_| [IntegralPixel::default()]);
            let topology = build_integral_topology(width, height);
            let root_size = width.max(height).next_power_of_two();
            assert_eq!(nodes.len(), dyadic_node_count(width, height, root_size));
            assert_eq!(topology.len(), nodes.len(), "{width}x{height}");
            if (width, height) == (1, 1) {
                assert_eq!(nodes.len(), 0);
                continue;
            }
            let corner = |word: u32| UVec2::new(word & 0xffff, word >> 16);
            assert_eq!(corner(topology[0][0]), UVec2::ZERO);
            assert_eq!(corner(topology[0][1]), UVec2::new(width, height));
            assert_eq!(topology[0][2] as usize, topology.len());
            let mut visits = vec![0; (width * height) as usize];
            for (index, &[lower, upper, end, leaves]) in topology.iter().enumerate() {
                let (lower, upper) = (corner(lower), corner(upper));
                for (next, other) in topology.iter().enumerate().skip(index + 1) {
                    let (inner, outer) = (corner(other[0]), corner(other[1]));
                    let contained = inner.cmpge(lower).all() && outer.cmple(upper).all();
                    assert_eq!(contained, next < end as usize, "{width}x{height}");
                }
                for slot in 0..4 {
                    if leaves >> (LEAF_FLAG_SHIFT + slot) & 1 == 1 {
                        let half_size = leaves & ((1 << LEAF_FLAG_SHIFT) - 1);
                        let leaf = child_origin(lower, slot, half_size);
                        assert!(leaf.cmpge(lower).all() && leaf.cmplt(upper).all());
                        visits[(leaf.y * width + leaf.x) as usize] += 1;
                    }
                }
            }
            assert!(visits.iter().all(|count| *count == 1), "{width}x{height}");
        }
    }

    #[test]
    /// Verifies that blocks built on several threads equal a tree built on one.
    fn threaded_build_equals_a_serial_build() {
        let extent = UVec2::new(1100, 530);
        let pixel = |position: UVec2| {
            let value = ((position.x * 31 + position.y * 17) % 97) as f32;
            [IntegralPixel {
                premul: Vec4::splat(value / 97.0),
                coc: value * 0.2,
                valid: f32::from(!position.x.is_multiple_of(5)),
                occupied: 1.0,
            }]
        };
        let [threaded] = build_integral_trees_packed(extent.x, extent.y, pixel);
        let mut serial = vec![[0; 8]; threaded.len()];
        let mut next = 0;
        let _ = build_subtree(
            &mut [serial.as_mut_slice()],
            &mut next,
            &pixel,
            extent,
            UVec2::ZERO,
            integral_root_size(extent.x, extent.y),
        );
        assert_eq!(next, serial.len());
        assert_eq!(threaded, serial);
    }

    #[test]
    /// Verifies the node count of a full HD frame.
    fn full_hd_dyadic_node_count_uses_padded_quadrants() {
        assert_eq!(dyadic_node_count(1920, 1080, 2048), 691_302);
    }

    #[test]
    /// Verifies the packed node is 8 words and 32 bytes with the expected field order.
    fn node_storage_layout_is_exactly_eight_words() {
        let node = IntegralNode {
            weighted_premul: Vec4::new(1.0, 2.0, 3.0, 4.0),
            coc_min: 5.0,
            coc_max: 6.0,
            weighted_valid: 7.0,
            occupied_area: 8.0,
        };
        assert_eq!(core::mem::size_of::<IntegralNode>(), 32);
        assert_eq!(core::mem::align_of::<IntegralNode>(), 16);
        assert_eq!(
            node.pack(),
            [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0].map(f32::to_bits)
        );
    }
}
