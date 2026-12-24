//! Sums the highlights of a frame once, so that the part of any pixel's blur that they fill costs the same at every blur
//! size.
use ndarray::{Array2, Axis};

/// Half the side of the square with the area of a disc, relative to its radius.
const SQUARE_OF_DISC: f64 = 0.886_226_925;
/// Smallest half side of the square: the pixel itself.
const MIN_HALF_SIDE: f64 = 0.5;

/// Sums of the highlights above and to the left of every pixel corner of a frame.
pub(super) struct Coverage(Array2<f64>);

impl Coverage {
    /// Sums `share`, the part of the full boost for the pixel at a row and column, over a frame of `size` rows and
    /// columns.
    pub(super) fn new(size: (usize, usize), share: impl Fn(usize, usize) -> f32 + Sync) -> Self {
        let mut sums = Array2::<f64>::zeros((size.0 + 1, size.1 + 1));
        let rows = sums.nrows().div_ceil(crate::parallel::thread_count());
        let share = &share;
        crate::parallel::run_all(
            sums.axis_chunks_iter_mut(Axis(0), rows)
                .enumerate()
                .map(|(index, mut chunk)| {
                    move || {
                        for (offset, mut line) in chunk.rows_mut().into_iter().enumerate() {
                            let Some(row) = (index * rows + offset).checked_sub(1) else {
                                continue;
                            };
                            let mut sum = 0.0;
                            for column in 0..size.1 {
                                sum += f64::from(share(row, column));
                                line[column + 1] = sum;
                            }
                        }
                    }
                })
                .collect(),
        );
        for row in 1..=size.0 {
            let (above, mut below) = sums.view_mut().split_at(Axis(0), row);
            let mut line = below.row_mut(0);
            line += &above.row(row - 1);
        }
        Self(sums)
    }

    /// Returns the mean highlight share within `radius` of the pixel at `row` and `column`, over a square with the area
    /// of the blur disc. The part beyond the frame does not count, so a bright sky looks the same up to the edge.
    pub(super) fn mean(&self, row: usize, column: usize, radius: f32) -> f32 {
        let half = (f64::from(radius) * SQUARE_OF_DISC).max(MIN_HALF_SIDE);
        let range = |center: usize, size: usize| {
            let center = center as f64 + 0.5;
            ((center - half).max(0.0), (center + half).min(size as f64))
        };
        let (top, bottom) = range(row, self.0.nrows() - 1);
        let (left, right) = range(column, self.0.ncols() - 1);
        let sum = self.at(bottom, right) - self.at(top, right) - self.at(bottom, left)
            + self.at(top, left);
        (sum / ((bottom - top) * (right - left))).clamp(0.0, 1.0) as f32
    }

    /// Returns the sum above and to the left of a point, between the pixel corners too, so that a growing blur takes in
    /// a light gradually.
    fn at(&self, y: f64, x: f64) -> f64 {
        let (row, column) = (y as usize, x as usize);
        let next_row = (row + 1).min(self.0.nrows() - 1);
        let next_column = (column + 1).min(self.0.ncols() - 1);
        let (down, across) = (y - row as f64, x - column as f64);
        let line = |row: usize| {
            self.0[[row, column]] * (1.0 - across) + self.0[[row, next_column]] * across
        };
        line(row) * (1.0 - down) + line(next_row) * down
    }
}
