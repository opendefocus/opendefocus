//! Shortcuts for the inside of plain discs: the pixels of a row where a disc has its full weight, and the pixels of a
//! frame where nothing can hide a background disc. They give the same values as testing every pixel.
use super::{
    Canvas, FAR_PROBE_MIN_COC, FAR_PROBE_SCALE, FOCUS_BLUR_LIMIT, FRONT_COC, Highlight, disc_shift,
    disc_weight,
};
use ndarray::Array2;
use std::ops::Range;

/// Distance in pixels kept from the half pixel feather of the rim, for rounding.
const MARGIN: f32 = 0.5;

/// Columns of one row of a plain disc, as offsets from its centre pixel.
pub(super) struct Span {
    /// Columns outside which the weight is zero.
    pub(super) touched: Range<i64>,
    /// Columns inside `touched` at which the weight is one.
    pub(super) solid: Range<i64>,
}

impl Span {
    /// Returns the columns of the disc of `highlight` in the row `dy` below its centre pixel, at most `reach`
    /// away. A disc that a lens shapes may reach every column and is solid in none.
    pub(super) fn new(highlight: &Highlight, canvas: &Canvas<'_>, dy: i64, reach: i64) -> Self {
        if canvas.lens.is_some() {
            return Self {
                touched: -reach..reach + 1,
                solid: 0..0,
            };
        }
        let [shift_x, shift_y] = disc_shift(highlight, canvas);
        let across = shift_y - dy as f32 * canvas.scale[1];
        // Half the length of the row's chord at `radius`, in pixels, negative when the row misses it.
        let half = |radius: f32| {
            let square = radius * radius - across * across;
            if radius <= 0.0 || square < 0.0 {
                -1.0
            } else {
                square.sqrt() / canvas.scale[0]
            }
        };
        let centre = shift_x / canvas.scale[0];
        let clamp = |column: f32| (column as i64).clamp(-reach, reach + 1);
        let outer = half(highlight.radius + 0.5 + MARGIN);
        let touched = if outer < 0.0 {
            0..0
        } else {
            clamp((centre - outer).floor())..clamp((centre + outer).ceil() + 1.0)
        };
        let inner = half(highlight.radius - 0.5 - MARGIN);
        let start = clamp((centre - inner).ceil()).clamp(touched.start, touched.end);
        let end = clamp((centre + inner).floor() + 1.0).clamp(start, touched.end);
        Self {
            touched,
            solid: if inner < 0.0 {
                start..start
            } else {
                start..end
            },
        }
    }
}

/// Returns the sum of the weights of the plain disc of `highlight`, which reaches `reach` pixels.
pub(super) fn total(highlight: &Highlight, canvas: &Canvas<'_>, reach: i64) -> f32 {
    let shift = disc_shift(highlight, canvas);
    let mut total = 0.0;
    for dy in -reach..=reach {
        let span = Span::new(highlight, canvas, dy, reach);
        for dx in span.touched {
            total += if span.solid.contains(&dx) {
                1.0
            } else {
                disc_weight(highlight, canvas.scale, shift, (dy, dx))
            };
        }
    }
    total
}

/// Returns for every pixel the largest background CoC magnitude whose discs no sharp or far surface hides there: zero
/// where a sharp surface may, infinity where none can.
pub(super) fn open_up_to(coc: &Array2<f32>, unit: f32) -> Array2<f32> {
    let (height, width) = coc.dim();
    let hides = |y: usize, x: usize| {
        let here = coc[[y, x]];
        here > -FOCUS_BLUR_LIMIT * unit && here < FRONT_COC[1] * unit
    };
    let mut open = vec![0.0; height * width];
    crate::parallel::fill_bands(&mut open, width.max(1), |first, band| {
        for (row, values) in band.chunks_mut(width).enumerate() {
            let y = first / width + row;
            let rows = y.saturating_sub(1)..(y + 2).min(height);
            let column_hides = |x: usize| rows.clone().any(|y| hides(y, x));
            let (mut before, mut here) = (false, column_hides(0));
            for (x, value) in values.iter_mut().enumerate() {
                let after = x + 1 < width && column_hides(x + 1);
                let surface = coc[[y, x]];
                *value = if before || here || after {
                    0.0
                } else if surface >= 0.0 {
                    f32::INFINITY
                } else {
                    FAR_PROBE_SCALE * (-surface).max(FAR_PROBE_MIN_COC * unit)
                };
                (before, here) = (here, after);
            }
        }
    });
    Array2::from_shape_fn((height, width), |(y, x)| open[y * width + x])
}
