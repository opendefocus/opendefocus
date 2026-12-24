//! Finds the depths behind the focus at which a surface can hide the light of a disc, per tile, so that the shader follows
//! a ray through those depths only. Most tiles show nothing but the background, and test none.
use super::{Disc, TILE, Tiles};
use ndarray::{Array2, ArrayView2, Axis};

/// Depths that a tile tells apart: the bits of its mask.
const DEPTHS: usize = u32::BITS as usize;
/// Side in pixels of the cells whose surfaces are found (`DEPTH_CELL` in the shader).
const CELL: usize = 16;
/// Part of a light's CoC up to which a surface is in front of it: the inverse of `FAR_BEHIND_SCALE`.
const IN_FRONT: f32 = 0.8;
/// Pixels by which `Disc::reach` exceeds the disc, and which the shader's bilinear lookup adds.
const REACH_MARGIN: f32 = 4.0;

/// The depths of the surfaces that can hide lights.
pub(super) struct Depths {
    /// CoC in pixels between two depths. Depth `n` stands for `n` to `n + 1` times it.
    pub(super) step: f32,
    /// One bit per depth for each cell of the frame that shows a surface there, row by row. Empty without lights behind
    /// the focus.
    pub(super) cells: Vec<u32>,
    /// One bit per depth for each tile whose rays can meet a surface there, row by row.
    pub(super) masks: Vec<u32>,
}

impl Depths {
    /// Finds the depths for `discs` in the signed `coc` of the frame, for each of `tiles`. They are at least `finest`
    /// pixels of CoC apart.
    pub(super) fn new(
        coc: &ArrayView2<'_, f32>,
        discs: &[Disc],
        tiles: &Tiles,
        finest: f32,
    ) -> Self {
        let behind = || discs.iter().filter(|disc| disc.coc < 0.0);
        let deepest = IN_FRONT * behind().fold(0.0, |most, disc| f32::max(most, -disc.coc));
        // A ray crosses the depth of CoC `c` at most `c * stretch` pixels from where it ends.
        let stretch = behind()
            .map(|disc| (disc.reach - REACH_MARGIN) / -disc.coc)
            .fold(1.0, f32::max);
        let step = (deepest / DEPTHS as f32).max(finest);
        let rows = tiles.area[0].len().div_ceil(TILE);
        let mut masks = vec![0; rows * tiles.columns];
        if deepest <= 0.0 {
            return Self {
                step,
                cells: Vec::new(),
                masks,
            };
        }
        let cells = cells(coc, step, deepest);
        for ((row, column), &cell) in cells.indexed_iter() {
            let mut left = cell;
            while left != 0 {
                let depth = left.trailing_zeros();
                left &= left - 1;
                let reach = (depth + 1) as f32 * step * stretch + REACH_MARGIN;
                let [rows, columns] =
                    [(row, 0, rows), (column, 1, tiles.columns)].map(|(cell, axis, count)| {
                        let start = (cell * CELL) as f32 - tiles.area[axis].start as f32;
                        super::tiles_along(
                            start + CELL as f32 / 2.0,
                            reach + CELL as f32 / 2.0,
                            count,
                        )
                    });
                for row in rows {
                    for mask in &mut masks[row * tiles.columns..][columns.clone()] {
                        *mask |= 1 << depth;
                    }
                }
            }
        }
        Self {
            step,
            cells: cells.into_iter().collect(),
            masks,
        }
    }
}

/// Returns the depths, `step` pixels of CoC apart, of the surfaces behind the focus in each cell of `coc` whose CoC is
/// below `deepest`. A cell includes the first row and column of the next ones, which a bilinear lookup in it reads.
fn cells(coc: &ArrayView2<'_, f32>, step: f32, deepest: f32) -> Array2<u32> {
    let (height, width) = coc.dim();
    let mut cells = Array2::zeros((height.div_ceil(CELL), width.div_ceil(CELL)));
    let work = cells
        .axis_iter_mut(Axis(0))
        .enumerate()
        .map(|(row, mut cells)| {
            let start = row * CELL;
            let lines = coc.slice(ndarray::s![start..(start + CELL + 1).min(height), ..]);
            move || {
                for line in lines.rows() {
                    for (at, &coc) in line.iter().enumerate() {
                        if coc < 0.0 && -coc < deepest {
                            let depth = 1 << ((-coc / step) as usize).min(DEPTHS - 1);
                            cells[at / CELL] |= depth;
                            cells[at.saturating_sub(1) / CELL] |= depth;
                        }
                    }
                }
            }
        })
        .collect();
    crate::parallel::run_all(work);
    cells
}

#[cfg(test)]
/// Tests of the depths per tile.
mod tests {
    use super::*;

    #[test]
    /// A surface in front of a light is found in the tiles whose rays can cross it, and the background around the light
    /// in none.
    fn only_tiles_near_a_surface_test_its_depth() {
        let coc = Array2::from_shape_fn((320, 480), |(y, x)| {
            if (100..104).contains(&x) && y < 160 {
                -20.0
            } else {
                -60.0
            }
        });
        let disc = Disc {
            source: [140.0, 100.0],
            coc: -64.0,
            radius: -64.0,
            reach: 68.0,
            ..bytemuck::Zeroable::zeroed()
        };
        let wide = Disc {
            source: [240.0, 160.0],
            reach: 500.0,
            ..bytemuck::Zeroable::zeroed()
        };
        let tiles = Tiles::new(&[disc, wide], [0, 0], [320, 480]);
        let depths = Depths::new(&coc.view(), &[disc, wide], &tiles, 2.0);
        assert_eq!(depths.step, 2.0);
        for (cell, &mask) in depths.cells.iter().enumerate() {
            let shows = cell / 30 < 10 && cell % 30 == 6;
            assert_eq!(mask, if shows { 1 << 10 } else { 0 }, "cell {cell}");
        }
        for (tile, &mask) in depths.masks.iter().enumerate() {
            let (row, column) = (tile / tiles.columns, tile % tiles.columns);
            let near = row <= 5 && (2..=3).contains(&column);
            if near {
                assert_eq!(mask, 1 << 10, "row {row}, column {column}");
            }
            if row >= 7 || column >= 5 {
                assert_eq!(mask, 0, "row {row}, column {column}");
            }
        }
    }
}
