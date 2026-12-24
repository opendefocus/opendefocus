//! The picture layers in front of the one that is rendered, as the near maps that cut into its bokeh.
use super::near_map::{EMPTY, NEAR_MAP_LEVELS, NearMap, Texel};
use ndarray::Array2;
use std::sync::Arc;

/// Smallest CoC in pixels that a layer is given. Zero stands for no surface.
const SMALLEST_COC: f32 = 0.01;
/// Smallest part that the layers in front leave open for which the light behind them is divided by it.
const SMALLEST_OPEN: f32 = 1.0e-3;

/// One picture layer that lies in front of another.
#[derive(Debug)]
pub(crate) struct FrontLayer {
    /// Coverage of every pixel, 0 to 1.
    alpha: Array2<f32>,
    /// Signed CoC of every pixel, positive in front of focus.
    coc: Array2<f32>,
    /// Largest CoC of the pixels that cover something, on either side of focus.
    reach: f32,
}

impl FrontLayer {
    /// Returns the layer of coverage `alpha` and signed CoC `coc`, or `None` when it covers nothing.
    pub(crate) fn new(mut alpha: Array2<f32>, mut coc: Array2<f32>) -> Option<Self> {
        let mut reach = 0.0_f32;
        ndarray::Zip::from(&mut alpha)
            .and(&mut coc)
            .for_each(|alpha, coc| {
                *alpha = alpha.clamp(0.0, 1.0);
                if coc.abs() < SMALLEST_COC {
                    *coc = SMALLEST_COC;
                }
                if *alpha > 0.0 {
                    reach = reach.max(coc.abs());
                }
            });
        (reach > 0.0).then_some(Self { alpha, coc, reach })
    }
}

/// The picture layers in front of the one that is rendered.
#[derive(Debug)]
pub(crate) struct Fronts {
    /// The layers, in any order.
    pub(crate) layers: Vec<Arc<FrontLayer>>,
    /// Part of every pixel that the finished layers leave open, 0 to 1.
    pub(crate) open: Array2<f32>,
    /// Frame position (x, y) of the first pixel of the layers.
    pub(crate) origin: [i32; 2],
}

impl Fronts {
    /// Returns the largest CoC of the layers in pixels.
    pub(crate) fn reach(&self) -> f32 {
        self.layers
            .iter()
            .fold(0.0, |reach, layer| reach.max(layer.reach))
    }

    /// Returns the near map of every layer for the part of the frame of `size` (width and height) at `origin` (x, y).
    /// Both are in pixels of `scale` by `scale` pixels of the layers. Past their edges the layers continue mirrored, as
    /// the frame does.
    pub(crate) fn near_maps(&self, size: [usize; 2], origin: [i32; 2], scale: i32) -> Vec<NearMap> {
        self.layers
            .iter()
            .map(|layer| self.near_map(layer, size, origin, scale))
            .collect()
    }

    /// Returns the near map of `layer`; see [`Self::near_maps`].
    fn near_map(
        &self,
        layer: &FrontLayer,
        frame: [usize; 2],
        origin: [i32; 2],
        scale: i32,
    ) -> NearMap {
        let size = frame.map(|side| side.next_multiple_of(1 << (NEAR_MAP_LEVELS - 1)));
        let (rows, columns) = layer.alpha.dim();
        // Pixels of the layer along `axis` that the texel at `position` covers.
        let covered = |position: usize, axis: usize, count: usize| {
            (0..scale).map(move |part| {
                let at = (position as i32 + origin[axis]) * scale + part - self.origin[axis];
                mirrored(i64::from(at), count)
            })
        };
        let texel = |x: usize, y: usize| -> Texel {
            let share = 1.0 / (scale * scale) as f32;
            let mut texel = EMPTY;
            for row in covered(y, 1, rows) {
                for column in covered(x, 0, columns) {
                    let alpha = layer.alpha[[row, column]];
                    if alpha > 0.0 {
                        let coc = layer.coc[[row, column]] / scale as f32;
                        texel[0] += share * alpha;
                        texel[1] += share * alpha * coc;
                        texel[2] = texel[2].min(coc);
                        texel[3] = texel[3].max(coc);
                    }
                }
            }
            texel
        };
        let mut base = vec![EMPTY; size[0] * size[1]];
        crate::parallel::fill_bands(&mut base, size[0], |first, band| {
            for (offset, value) in band.iter_mut().enumerate() {
                let (x, y) = ((first + offset) % size[0], (first + offset) / size[0]);
                if x < frame[0] && y < frame[1] {
                    *value = texel(x, y);
                }
            }
        });
        NearMap::from_base(base, size, frame, Vec::new())
    }

    /// Returns the front-layer `transmittance` of a part of the frame at `origin` (x, y) divided by what the picture
    /// layers in front leave open there. The light of a source that they cut ray by ray is multiplied by it, because
    /// the layers are composited over the result.
    pub(crate) fn without_cover(
        &self,
        transmittance: &ndarray::ArrayView2<'_, f32>,
        origin: [i32; 2],
    ) -> Array2<f32> {
        let (rows, columns) = self.open.dim();
        let at = |position: usize, axis: usize, count: usize| {
            mirrored(
                position as i64 + i64::from(origin[axis] - self.origin[axis]),
                count,
            )
        };
        Array2::from_shape_fn(transmittance.dim(), |(y, x)| {
            let open = self.open[[at(y, 1, rows), at(x, 0, columns)]];
            transmittance[[y, x]].clamp(0.0, 1.0) / open.max(SMALLEST_OPEN)
        })
    }
}

/// Returns the line of a frame of `size` lines that lies as far inside its edge as line `at` lies outside, folded back
/// and forth when the frame has fewer lines. A line inside the frame is its own.
pub(crate) fn mirrored(at: i64, size: usize) -> usize {
    let at = at.rem_euclid(2 * size as i64) as usize;
    at.min(2 * size - 1 - at)
}

#[cfg(test)]
/// Tests of the maps of the layers.
mod tests {
    use super::*;

    /// Two columns, the left one half covered in front of focus and the right one behind it.
    fn fronts() -> Fronts {
        let column = |left: f32, right: f32| {
            Array2::from_shape_fn((4, 4), |(_, x)| if x < 2 { left } else { right })
        };
        let layer = FrontLayer::new(column(0.5, 1.0), column(8.0, -4.0)).expect("a surface");
        Fronts {
            layers: vec![Arc::new(layer)],
            open: column(0.5, 0.0),
            origin: [10, 20],
        }
    }

    #[test]
    /// The map keeps the sign of the CoC, halves it with the frame and continues mirrored past the edges.
    fn maps_follow_the_frame() {
        let fronts = fronts();
        assert!((fronts.reach() - 8.0).abs() < f32::EPSILON);
        let full = &fronts.near_maps([8, 4], [8, 20], 1)[0];
        let half = &fronts.near_maps([2, 2], [5, 10], 2)[0];
        let texel = |occupancy: f32, coc: f32| {
            [occupancy, occupancy * coc, coc, coc].map(super::super::near_map::to_half)
        };
        assert_eq!(full.levels[0][..2], [texel(0.5, 8.0), texel(0.5, 8.0)]);
        assert_eq!(
            full.levels[0][2..6],
            [
                texel(0.5, 8.0),
                texel(0.5, 8.0),
                texel(1.0, -4.0),
                texel(1.0, -4.0)
            ]
        );
        assert_eq!(half.levels[0][..2], [texel(0.5, 4.0), texel(1.0, -2.0)]);
    }

    #[test]
    /// A layer without coverage is no layer, and light behind an opaque one stays finite.
    fn empty_and_opaque_layers() {
        let zeros = Array2::zeros((2, 2));
        assert!(FrontLayer::new(zeros.clone(), zeros).is_none());
        let light = fronts().without_cover(&Array2::ones((4, 4)).view(), [10, 20]);
        assert!((light[[0, 0]] - 2.0).abs() < 1.0e-6);
        assert!(light[[0, 3]].is_finite());
    }
}
