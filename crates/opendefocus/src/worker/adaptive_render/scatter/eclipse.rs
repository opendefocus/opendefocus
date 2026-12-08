//! Eclipse of scattered background highlights by blurred foreground surfaces, following the gather's `near_eclipse`.
use crate::worker::adaptive_render::half::smoothstep;
use ndarray::Array2;

/// CoC range over which a foreground pixel becomes part of the front layer (`FRONT_MIN_COC` and `FRONT_FULL_COC`).
pub(super) const FRONT_COC: [f32; 2] = [1.0, 2.0];
/// Fixed-point steps of one ray search (`ECLIPSE_STEPS`).
const STEPS: usize = 3;
/// Relative CoC difference up to which a step agrees with the surface it finds (`ECLIPSE_AGREE_FULL`).
const AGREE_FULL: f32 = 0.1;
/// Relative CoC difference from which the ray passes the surface (`ECLIPSE_AGREE_NONE`).
const AGREE_NONE: f32 = 0.3;
/// Ratio of the CoC range up to which it is searched from its ends only (`ECLIPSE_NARROW_RANGE`).
const NARROW_RANGE: f32 = 1.25;
/// Occupancy up to which a search finds no surface (`ECLIPSE_MIN_OCCUPANCY`).
const MIN_OCCUPANCY: f32 = 1.0e-3;
/// Edge length in pixels of the tiles whose CoC range is kept.
const TILE: usize = 16;

/// The blurred foreground of a frame, for the rays of its scattered highlights.
pub(super) struct Eclipse<'a> {
    /// Signed CoC of the frame, positive in the foreground.
    coc: &'a Array2<f32>,
    /// Smallest and largest foreground CoC per tile, row by row; the largest is zero without any.
    tiles: Array2<[f32; 2]>,
    /// Largest foreground CoC of the frame.
    largest: f32,
    /// CoC range over which a pixel becomes part of the front layer: [`FRONT_COC`] in the frame's pixels.
    front_coc: [f32; 2],
}

impl<'a> Eclipse<'a> {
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

    /// Returns how much of the ray from pixel `(y, x)` along `ray` (row and column per pixel of CoC) the foreground of
    /// CoC `range` hides.
    pub(super) fn hidden(&self, (y, x): (usize, usize), ray: [f32; 2], range: [f32; 2]) -> f32 {
        let center = [y as f32, x as f32];
        let [smallest, largest] = range;
        let mut hidden = self.search(center, ray, largest);
        if smallest < largest {
            hidden = hidden.max(self.search(center, ray, smallest));
        }
        if largest > smallest * NARROW_RANGE {
            hidden = hidden.max(self.search(center, ray, (smallest * largest).sqrt()));
        }
        hidden
    }

    /// Returns the part of the ray that the surface found from the CoC `start` hides.
    fn search(&self, center: [f32; 2], ray: [f32; 2], start: f32) -> f32 {
        let mut coc = start;
        let mut hidden = 0.0;
        for _ in 0..STEPS {
            let [occupancy, weighted] =
                self.front(center[0] + ray[0] * coc, center[1] + ray[1] * coc);
            if occupancy <= MIN_OCCUPANCY {
                return 0.0;
            }
            let found = weighted / occupancy;
            let difference = (found - coc).abs() / coc;
            hidden = occupancy * (1.0 - smoothstep(AGREE_FULL, AGREE_NONE, difference));
            coc = found;
        }
        hidden
    }

    /// Returns the front occupancy and the CoC times occupancy at a fractional pixel position, bilinear between the four
    /// nearest pixels.
    fn front(&self, y: f32, x: f32) -> [f32; 2] {
        let (height, width) = self.coc.dim();
        let (y, x) = (
            y.clamp(0.0, (height - 1) as f32),
            x.clamp(0.0, (width - 1) as f32),
        );
        let (top, left) = (y.floor(), x.floor());
        let (fy, fx) = (y - top, x - left);
        let mut sum = [0.0; 2];
        for (row, vertical) in [(top as usize, 1.0 - fy), (top as usize + 1, fy)] {
            for (column, horizontal) in [(left as usize, 1.0 - fx), (left as usize + 1, fx)] {
                let coc = self.coc[[row.min(height - 1), column.min(width - 1)]];
                let weight =
                    vertical * horizontal * smoothstep(self.front_coc[0], self.front_coc[1], coc);
                sum = [sum[0] + weight, sum[1] + weight * coc];
            }
        }
        sum
    }
}

#[cfg(test)]
/// Tests for the eclipse of scattered highlights.
mod tests {
    use super::*;

    #[test]
    /// A foreground half plane hides the rays that cross it at its own depth, whatever lies beside it.
    fn a_half_plane_hides_the_rays_that_cross_it() {
        let coc = Array2::from_shape_fn((64, 64), |(_, x)| if x >= 40 { 8.0 } else { -20.0 });
        let eclipse = Eclipse::new(&coc, 1.0);
        let range = eclipse.range(32, 32, 20.0).unwrap_or_default();
        assert_eq!(range, [8.0, 8.0]);
        // From column 36 the plane starts half of the CoC away.
        assert_eq!(eclipse.hidden((32, 36), [0.0, 0.8], range), 1.0);
        assert_eq!(eclipse.hidden((32, 36), [0.0, 0.2], range), 0.0);
        assert_eq!(eclipse.hidden((32, 36), [0.8, 0.0], range), 0.0);
        assert!(eclipse.range(32, 2, 4.0).is_none());
    }
}
