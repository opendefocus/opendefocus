//! Deviation of the summed colour in every node of an integral tree, which bounds the error of aggregating the node
//! under an aperture weight that is not constant.
use super::AdaptiveLayerPixel;
use super::integral::gather_integral_pixel;
use glam::{UVec2, Vec4};

/// Values in one record of the node buffers.
const RECORD_VALUES: usize = 8;
/// Bit of the first leaf-child flag in the last topology word; the half size of the block is below it.
const LEAF_FLAG_SHIFT: u32 = 28;
/// Smallest CoC radius of a pixel that the trees sum up, exclusive.
const MIN_SUMMED_COC: f32 = 0.5;

/// Colour that the node sums hold for `pixel`: premultiplied colour weighted by validity over CoC squared.
fn summed_color(pixel: AdaptiveLayerPixel, near: bool) -> Vec4 {
    let pixel = gather_integral_pixel(pixel, near);
    let valid = pixel.valid.clamp(0.0, 1.0);
    if valid <= 0.0 || pixel.coc <= MIN_SUMMED_COC {
        return Vec4::ZERO;
    }
    pixel.premul * (valid / (pixel.coc * pixel.coc))
}

/// Appends the deviation of every node in `nodes` as whole records: the pixel count times the standard deviation of the
/// summed colour over the pixels of the node, of its most varying channel. Alpha varies in proportion to the colour,
/// so it counts by the strongest colour channel for each unit of alpha. `pixels` are the prepared pixels of
/// the `width` pixels wide frame.
pub(super) fn append_node_deviations(
    nodes: &mut Vec<[u32; RECORD_VALUES]>,
    topology: &[[u32; 4]],
    pixels: &[AdaptiveLayerPixel],
    width: u32,
    near: bool,
) {
    let count = nodes.len();
    let mut squares = vec![Vec4::ZERO; count];
    let mut deviations = vec![0u32; count.next_multiple_of(RECORD_VALUES)];
    // Children follow their parent in preorder, so going backwards finds them done.
    for index in (0..count).rev() {
        let [lower, upper, end, leaves] = topology[index];
        let [lower, upper] = [lower, upper].map(|corner| UVec2::new(corner & 0xffff, corner >> 16));
        let half_size = leaves & ((1 << LEAF_FLAG_SHIFT) - 1);
        let mut sum = Vec4::ZERO;
        for slot in 0..4 {
            if leaves >> (LEAF_FLAG_SHIFT + slot) & 1 == 1 {
                let leaf = lower + UVec2::new(slot % 2, slot / 2) * half_size;
                let color = summed_color(pixels[(leaf.y * width + leaf.x) as usize], near);
                sum += color * color;
            }
        }
        let mut child = index + 1;
        while child < end as usize {
            sum += squares[child];
            child = topology[child][2] as usize;
        }
        squares[index] = sum;
        let area = (upper - lower).element_product() as f32;
        let total =
            Vec4::from_array([0, 1, 2, 3].map(|channel| f32::from_bits(nodes[index][channel])));
        let spread = (sum * area - total * total).max(Vec4::ZERO);
        let spread = Vec4::from_array(spread.to_array().map(f32::sqrt));
        let alpha_scale = if total.w > 0.0 {
            total.truncate().max_element() / total.w
        } else {
            0.0
        };
        let deviation = spread.truncate().max_element().max(spread.w * alpha_scale);
        deviations[index] = deviation.to_bits();
    }
    nodes.extend_from_slice(deviations.as_chunks::<RECORD_VALUES>().0);
}
