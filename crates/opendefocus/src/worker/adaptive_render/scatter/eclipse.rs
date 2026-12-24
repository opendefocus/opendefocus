//! The blurred foreground of a frame that cuts into the discs of background highlights, for the gather's
//! `near_eclipse`.
use crate::runners::to_half;
use crate::worker::adaptive_render::half::smoothstep;
use ndarray::Array2;

/// CoC range over which a foreground pixel becomes part of the front layer (`FRONT_MIN_COC` and `FRONT_FULL_COC`).
const FRONT_COC: [f32; 2] = [1.0, 2.0];
/// Edge length in pixels of the tiles whose CoC range is kept.
const TILE: usize = 16;

/// The blurred foreground of a frame, for the rays of its scattered highlights.
pub(super) struct Foreground<'a> {
    /// Signed CoC of the frame, positive in the foreground.
    coc: &'a Array2<f32>,
    /// Smallest and largest foreground CoC per tile, row by row; the largest is zero without any.
    tiles: Array2<[f32; 2]>,
    /// Largest foreground CoC of the frame.
    largest: f32,
    /// CoC range over which a pixel becomes part of the front layer: [`FRONT_COC`] in the frame's pixels.
    front_coc: [f32; 2],
}

impl<'a> Foreground<'a> {
    /// Collects the foreground of `coc`, whose pixels are `unit` gather pixels wide.
    pub(super) fn new(coc: &'a Array2<f32>, unit: f32) -> Self {
        let front_coc = FRONT_COC.map(|edge| edge * unit);
        let (height, width) = coc.dim();
        let mut tiles = Array2::from_elem(
            (height.div_ceil(TILE), width.div_ceil(TILE)),
            [f32::MAX, 0.0],
        );
        let mut largest = 0.0_f32;
        for ((y, x), &value) in coc.indexed_iter() {
            if value > front_coc[0] {
                let tile = &mut tiles[[y / TILE, x / TILE]];
                *tile = [tile[0].min(value), tile[1].max(value)];
                largest = largest.max(value);
            }
        }
        Self {
            coc,
            tiles,
            largest,
            front_coc,
        }
    }

    /// Returns the smallest and largest foreground CoC that can eclipse the disc of `radius` around `(y, x)`, or `None`.
    pub(super) fn range(&self, y: usize, x: usize, radius: f32) -> Option<[f32; 2]> {
        // A ray crosses the foreground at most its CoC away from a pixel of the disc.
        let reach = (radius + self.largest).ceil() as usize + 1;
        let (rows, columns) = self.tiles.dim();
        let mut range = [f32::MAX, 0.0_f32];
        for row in y.saturating_sub(reach) / TILE..=((y + reach) / TILE).min(rows - 1) {
            for column in x.saturating_sub(reach) / TILE..=((x + reach) / TILE).min(columns - 1) {
                let tile = self.tiles[[row, column]];
                range = [range[0].min(tile[0]), range[1].max(tile[1])];
            }
        }
        (range[1] > 0.0).then_some(range)
    }

    /// Returns the finest level of the gather's near map: the front occupancy and the CoC times occupancy per pixel of
    /// the frame, as half floats. The search along a ray reads no more than that.
    pub(super) fn near_map(&self) -> Vec<[u16; 4]> {
        let (_, width) = self.coc.dim();
        let mut map = vec![[0; 4]; self.coc.len()];
        crate::parallel::fill_bands(&mut map, width.max(1), |first, texels| {
            for (texel, &coc) in texels.iter_mut().zip(self.coc.iter().skip(first)) {
                let occupancy = smoothstep(self.front_coc[0], self.front_coc[1], coc);
                *texel = [to_half(occupancy), to_half(occupancy * coc.max(0.0)), 0, 0];
            }
        });
        map
    }
}

#[cfg(test)]
/// Tests for the foreground that eclipses highlights.
mod tests {
    use super::*;

    #[test]
    /// Only a disc near a foreground surface can be cut, by the CoC of that surface, and the map holds that surface.
    fn finds_the_foreground_around_a_disc() {
        let coc = Array2::from_shape_fn((64, 64), |(_, x)| if x >= 40 { 8.0 } else { -20.0 });
        let front = Foreground::new(&coc, 1.0);
        assert_eq!(front.range(32, 32, 20.0), Some([8.0, 8.0]));
        assert!(front.range(32, 2, 4.0).is_none());
        let map = front.near_map();
        assert_eq!(map[39], [0; 4]);
        assert_eq!(map[40][..2], [to_half(1.0), to_half(8.0)]);
    }
}
