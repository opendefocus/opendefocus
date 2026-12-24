//! The near map of eclipsed bokeh: a compact mip pyramid of the blurred foreground's occupancy and CoC over the whole frame, with the smallest foreground CoC that reaches each tile.
use super::PreparedLayers;

/// Mip levels of the map. Larger boxes than a texel of the coarsest level are visited pixel by pixel.
pub(crate) const NEAR_MAP_LEVELS: u32 = 7;
/// CoC range over which a near pixel becomes part of the front layer (`FRONT_MIN_COC` and `FRONT_FULL_COC` in the gather).
const FRONT_COC: [f32; 2] = [1.0, 2.0];
/// Edge length of a gather tile in pixels.
const TILE_SIZE: usize = 16;

/// Prepared layers of one part of the frame, at `origin` in it.
pub(crate) struct NearMapPart<'a> {
    /// Position of the part in the frame.
    pub(crate) origin: [usize; 2],
    /// Prepared layers of the part.
    pub(crate) layers: &'a PreparedLayers,
}

/// One texel: mean occupancy, mean CoC times occupancy, smallest and largest CoC of the occupied pixels.
pub(super) type Texel = [f32; 4];
/// Texel without a surface: its smallest CoC is above its largest.
pub(super) const EMPTY: Texel = [0.0, 0.0, f32::MAX, -f32::MAX];

/// The near map of one frame.
pub(crate) struct NearMap {
    /// Width of level zero, the frame width rounded up to a texel of the coarsest level.
    pub(crate) width: usize,
    /// Height of level zero, rounded up likewise.
    pub(crate) height: usize,
    /// Half-float texels of every level, finest first.
    pub(crate) levels: Vec<Vec<[u16; 4]>>,
    /// Smallest front CoC per tile that reaches it, or the maximum radius without any.
    pub(crate) smallest_reach: Vec<f32>,
}

impl NearMap {
    /// Builds the map of a `frame` (width and height) from the parts that tile it. `tile_origin` places the frame in its
    /// first gather tile, and `max_radius` is the largest CoC in pixels.
    pub(crate) fn new(
        frame: [usize; 2],
        parts: &[NearMapPart<'_>],
        tile_origin: [usize; 2],
        max_radius: f32,
    ) -> Self {
        let unit = 1 << (NEAR_MAP_LEVELS - 1);
        let (width, height) = (
            frame[0].next_multiple_of(unit),
            frame[1].next_multiple_of(unit),
        );
        let mut base = vec![EMPTY; width * height];
        for part in parts {
            let [left, top] = part.origin;
            for (row, pixels) in part.layers.pixels.chunks(part.layers.width).enumerate() {
                let start = (top + row) * width + left;
                for (texel, pixel) in base[start..start + pixels.len()].iter_mut().zip(pixels) {
                    *texel = front_texel(
                        pixel.near_valid * pixel.near_rgba[3].clamp(0.0, 1.0),
                        pixel.near_coc,
                    );
                }
            }
        }
        let smallest_reach = smallest_reach(&base, width, frame, tile_origin, max_radius);
        Self::from_base(base, [width, height], frame, smallest_reach)
    }

    /// Builds the map from its finest level `base` of `size` texels, which holds a `frame` (width and height).
    pub(super) fn from_base(
        mut base: Vec<Texel>,
        [width, height]: [usize; 2],
        frame: [usize; 2],
        smallest_reach: Vec<f32>,
    ) -> Self {
        extend_edges(&mut base, [width, height], frame);
        let mut levels = vec![to_halves(&base)];
        let mut level = (base, width, height);
        for _ in 1..NEAR_MAP_LEVELS {
            level = reduce(&level.0, level.1, level.2);
            levels.push(to_halves(&level.0));
        }
        Self {
            width,
            height,
            levels,
            smallest_reach,
        }
    }
}

/// Returns the texel of a near pixel of coverage `cover` (validity times alpha) and CoC `coc`.
fn front_texel(cover: f32, coc: f32) -> Texel {
    let ramp = ((coc - FRONT_COC[0]) / (FRONT_COC[1] - FRONT_COC[0])).clamp(0.0, 1.0);
    let occupancy = cover.clamp(0.0, 1.0) * ramp * ramp * (3.0 - 2.0 * ramp);
    if occupancy <= 0.0 {
        return EMPTY;
    }
    [occupancy, occupancy * coc, coc, coc]
}

/// Repeats the last column and row of the `frame` over the padding of a `size` texel map.
fn extend_edges(texels: &mut [Texel], size: [usize; 2], frame: [usize; 2]) {
    let [width, height] = size;
    for row in texels.chunks_mut(width).take(frame[1]) {
        let edge = row[frame[0] - 1];
        row[frame[0]..].fill(edge);
    }
    for y in frame[1]..height {
        texels.copy_within((frame[1] - 1) * width..frame[1] * width, y * width);
    }
}

/// Halves a level of even size.
fn reduce(texels: &[Texel], width: usize, height: usize) -> (Vec<Texel>, usize, usize) {
    let (half_width, half_height) = (width / 2, height / 2);
    let mut halved = vec![[0.0; 4]; half_width * half_height];
    crate::parallel::fill_bands(&mut halved, half_width, |start, band| {
        for (offset, texel) in band.iter_mut().enumerate() {
            let index = start + offset;
            let corner = index / half_width * 2 * width + index % half_width * 2;
            let children =
                [corner, corner + 1, corner + width, corner + width + 1].map(|child| texels[child]);
            *texel = join(children);
        }
    });
    (halved, half_width, half_height)
}

/// Joins four texels into the one that covers them.
fn join(children: [Texel; 4]) -> Texel {
    let mut joined = EMPTY;
    for child in children {
        joined[0] += 0.25 * child[0];
        joined[1] += 0.25 * child[1];
        joined[2] = joined[2].min(child[2]);
        joined[3] = joined[3].max(child[3]);
    }
    joined
}

/// Returns the smallest front CoC per gather tile among the pixels whose blur reaches it, or `max_radius` without any.
fn smallest_reach(
    base: &[Texel],
    width: usize,
    frame: [usize; 2],
    tile_origin: [usize; 2],
    max_radius: f32,
) -> Vec<f32> {
    let tiles_x = (frame[0] + tile_origin[0]).div_ceil(TILE_SIZE);
    let tiles_y = (frame[1] + tile_origin[1]).div_ceil(TILE_SIZE);
    let mut sources = vec![[f32::MAX, 0.0]; tiles_x * tiles_y];
    for y in 0..frame[1] {
        let tile_row = (y + tile_origin[1]) / TILE_SIZE * tiles_x;
        for x in 0..frame[0] {
            let texel = base[y * width + x];
            if texel[3] > 0.0 {
                let source: &mut [f32; 2] =
                    &mut sources[tile_row + (x + tile_origin[0]) / TILE_SIZE];
                source[0] = source[0].min(texel[2]);
                source[1] = source[1].max(texel[3]);
            }
        }
    }
    let mut reach = vec![max_radius; tiles_x * tiles_y];
    for (index, [smallest, largest]) in sources.into_iter().enumerate() {
        if largest <= 0.0 {
            continue;
        }
        let tiles = (largest / TILE_SIZE as f32) as usize + 1;
        let (x, y) = (index % tiles_x, index / tiles_x);
        for row in y.saturating_sub(tiles)..=(y + tiles).min(tiles_y - 1) {
            for value in &mut reach[row * tiles_x + x.saturating_sub(tiles)
                ..=row * tiles_x + (x + tiles).min(tiles_x - 1)]
            {
                *value = value.min(smallest);
            }
        }
    }
    reach
}

/// Converts texels to half floats.
fn to_halves(texels: &[Texel]) -> Vec<[u16; 4]> {
    let mut halves = vec![[0; 4]; texels.len()];
    crate::parallel::fill_bands(&mut halves, 1, |start, band| {
        for (half, texel) in band.iter_mut().zip(&texels[start..]) {
            *half = texel.map(to_half);
        }
    });
    halves
}

/// Rounds `value` to a half float. Values smaller than the smallest normal half become zero, and values larger than the
/// largest become that, with their sign.
pub(crate) fn to_half(value: f32) -> u16 {
    /// Smallest normal half float.
    const SMALLEST: f32 = 6.103_515_6e-5;
    /// Largest half float.
    const LARGEST: f32 = 65504.0;
    if value.abs() < SMALLEST {
        return 0;
    }
    let sign = u16::from(value < 0.0) << 15;
    let bits = value.abs().min(LARGEST).to_bits();
    // Exponent bias 127 to 15, and 23 mantissa bits to 10, rounded up at the half.
    sign | ((bits - (112 << 23) + (1 << 12)) >> 13) as u16
}

#[cfg(test)]
/// Tests for the near map.
mod tests {
    use super::*;
    use crate::runners::adaptive::AdaptiveLayerPixel;
    use bytemuck::Zeroable;

    /// Layers of `width` by `height` pixels with a near CoC given per pixel, zero for no near surface.
    fn layers(width: usize, height: usize, coc: impl Fn(usize, usize) -> f32) -> PreparedLayers {
        let pixels = (0..width * height)
            .map(|index| {
                let near_coc = coc(index % width, index / width);
                AdaptiveLayerPixel {
                    near_coc,
                    near_rgba: [1.0; 4],
                    near_valid: f32::from(u8::from(near_coc > 0.0)),
                    ..AdaptiveLayerPixel::zeroed()
                }
            })
            .collect();
        PreparedLayers {
            width,
            height,
            pixels,
        }
    }

    /// Decodes a half float of the normal range.
    fn from_half(half: u16) -> f32 {
        let magnitude = u32::from(half & 0x7fff);
        if magnitude == 0 {
            return 0.0;
        }
        let value = f32::from_bits((magnitude << 13) + (112 << 23));
        if half >> 15 == 1 { -value } else { value }
    }

    #[test]
    /// Half floats keep zero and one exactly and other values within a half-float step.
    fn halves_round_to_nearest() {
        for value in [0.0, 1.0, 0.333, 1.999_99, 17.3, -17.3, 255.9, 70000.0] {
            let expected: f32 = f32::min(value, 65504.0);
            assert!((from_half(to_half(value)) - expected).abs() <= expected.abs() / 2048.0);
        }
        assert_eq!(from_half(to_half(1.0)), 1.0);
    }

    #[test]
    /// Every level holds the mean occupancy and the CoC range of the pixels below it, and the padding repeats the edge.
    fn levels_bound_the_pixels_below_them() {
        let layers = layers(70, 10, |x, _| if x < 3 { 4.0 } else { 0.0 });
        let part = NearMapPart {
            origin: [0, 0],
            layers: &layers,
        };
        let map = NearMap::new([70, 10], &[part], [0, 0], 32.0);
        assert_eq!((map.width, map.height), (128, 64));
        assert_eq!(map.levels.len(), NEAR_MAP_LEVELS as usize);
        let texel = |level: usize, x: usize, y: usize| {
            map.levels[level][y * (map.width >> level) + x].map(from_half)
        };
        assert_eq!(texel(0, 2, 63), [1.0, 4.0, 4.0, 4.0]);
        assert_eq!(texel(1, 1, 0), [0.5, 2.0, 4.0, 4.0]);
        assert_eq!(texel(2, 1, 3), [0.0, 0.0, 65504.0, -65504.0]);
        assert_eq!(texel(6, 0, 0), [3.0 / 64.0, 12.0 / 64.0, 4.0, 4.0]);
    }

    #[test]
    /// The parts of a frame build the same map as the whole frame.
    fn parts_build_the_same_map() {
        let coc = |x: usize, y: usize| ((x * 7 + y * 3) % 11) as f32;
        let whole = layers(60, 20, coc);
        let left = layers(25, 20, coc);
        let right = layers(35, 20, |x, y| coc(x + 25, y));
        let one = NearMap::new(
            [60, 20],
            &[NearMapPart {
                origin: [0, 0],
                layers: &whole,
            }],
            [3, 5],
            32.0,
        );
        let two = NearMap::new(
            [60, 20],
            &[
                NearMapPart {
                    origin: [0, 0],
                    layers: &left,
                },
                NearMapPart {
                    origin: [25, 0],
                    layers: &right,
                },
            ],
            [3, 5],
            32.0,
        );
        assert_eq!(one.levels, two.levels);
        assert_eq!(one.smallest_reach, two.smallest_reach);
    }

    #[test]
    /// A tile takes the smallest front CoC among the surfaces that reach it.
    fn smallest_reach_follows_the_blur() {
        let layers = layers(160, 16, |x, _| match x {
            0..16 => 20.0,
            16..32 => 5.0,
            _ => 0.0,
        });
        let part = NearMapPart {
            origin: [0, 0],
            layers: &layers,
        };
        let map = NearMap::new([160, 16], &[part], [0, 0], 64.0);
        assert_eq!(&map.smallest_reach[..5], &[5.0, 5.0, 5.0, 64.0, 64.0]);
    }
}
