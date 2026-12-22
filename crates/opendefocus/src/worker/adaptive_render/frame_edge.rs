//! Extends a frame past its edges before it is rendered. A lens draws a disc whether or not the sensor ends inside it,
//! but a gather divides every pixel by the sources that reach it, and beside the frame edge part of them is missing:
//! a highlight's disc grew up to four times brighter towards a corner.
use super::{
    SourceFrame,
    plan::{FrameGeometry, astigmatism_active},
    scatter::{self, astigmatic_stretch},
};
use crate::datamodel::{IVector4, Settings};
use ndarray::{Array2, Array3};
use std::ops::Range;

/// Index of the alpha channel.
const ALPHA: usize = 3;
/// Pixels added to the reach of the largest disc, for its feathered rim and the half-size grid.
const REACH_MARGIN: i32 = 4;

/// Share of a disc's area below which a bright surface counts as a light: a light brighter than the mean around it by
/// more than the inverse of this is not mirrored.
const LIGHT_AREA: f32 = 0.25;
/// Smallest half width in pixels of the window a pixel's brightness is compared with.
const MIN_WINDOW: usize = 2;

/// Returns how far in pixels a disc of `coc` can reach, at most that of `max_radius`: axial aberration enlarges
/// channels and astigmatism stretches discs.
fn disc_reach(coc: &Array2<f32>, settings: &Settings, max_radius: f32) -> i32 {
    let largest = coc.iter().fold(0.0_f32, |max, value| max.max(value.abs()));
    let (axial, astigmatism) = (
        &settings.non_uniform.axial_aberration,
        &settings.non_uniform.astigmatism,
    );
    let mut scale = 1.0;
    if axial.enable {
        scale *= (1.0 - axial.amount.abs() * 0.25).abs().max(1.0);
    }
    if astigmatism.enable {
        scale *= astigmatic_stretch(astigmatism.amount, 1.0);
    }
    (largest.min(max_radius) * scale).ceil() as i32 + REACH_MARGIN
}

/// Sums over windows of the brightness and the alpha of a part of the source.
struct Strip {
    /// First row and column of the part.
    origin: [usize; 2],
    /// Luma of all pixels of the part above a row and left of a column.
    luma: Array2<f64>,
    /// Alpha of all pixels of the part above a row and left of a column.
    alpha: Array2<f64>,
}

impl Strip {
    /// Sums `rows` and `columns` of `source`.
    fn new(source: &SourceFrame, rows: Range<usize>, columns: Range<usize>) -> Self {
        let mut luma = Array2::zeros((rows.len() + 1, columns.len() + 1));
        let mut alpha = luma.clone();
        for (row, y) in rows.clone().enumerate() {
            let mut running = [0.0; 2];
            for (column, x) in columns.clone().enumerate() {
                running[0] += f64::from(scatter::luma(&source.rgba, y, x).max(0.0));
                running[1] += f64::from(source.rgba[[y, x, ALPHA]].max(0.0));
                luma[[row + 1, column + 1]] = luma[[row, column + 1]] + running[0];
                alpha[[row + 1, column + 1]] = alpha[[row, column + 1]] + running[1];
            }
        }
        Self {
            origin: [rows.start, columns.start],
            luma,
            alpha,
        }
    }

    /// Returns the colour of the source pixel `(y, x)` of the strip without the light it may belong to. A surface that
    /// fills [`LIGHT_AREA`] of the disc around the pixel keeps its colour; a small light fades out, since its mirror
    /// image would draw a second disc over its own. Alpha follows the same rule by itself, so an opaque frame stays
    /// opaque.
    fn without_light(&self, source: &SourceFrame, (y, x): (usize, usize)) -> [f32; 4] {
        let half = (source.coc[[y, x]].abs() as usize).max(MIN_WINDOW);
        let (rows, columns) = self.luma.dim();
        let (y_in, x_in) = (y - self.origin[0], x - self.origin[1]);
        let (top, bottom) = (y_in.saturating_sub(half), (y_in + half + 1).min(rows - 1));
        let (left, right) = (
            x_in.saturating_sub(half),
            (x_in + half + 1).min(columns - 1),
        );
        let area = ((bottom - top) * (right - left)) as f32;
        let kept = |sums: &Array2<f64>, value: f32| {
            let sum = sums[[bottom, right]] - sums[[top, right]] - sums[[bottom, left]]
                + sums[[top, left]];
            let limit = sum as f32 / area / LIGHT_AREA;
            if value > limit {
                (limit / value).powi(4)
            } else {
                1.0
            }
        };
        let colour = kept(&self.luma, scatter::luma(&source.rgba, y, x));
        std::array::from_fn(|channel| {
            let value = source.rgba[[y, x, channel]];
            value
                * if channel == ALPHA {
                    kept(&self.alpha, value)
                } else {
                    colour
                }
        })
    }
}

/// Returns the line of a frame of `size` lines that lies as far inside its edge as line `at` lies outside, folded back
/// and forth when the frame has fewer lines. A line inside the frame is its own.
fn mirrored(at: i64, size: usize) -> usize {
    let at = at.rem_euclid(2 * size as i64) as usize;
    at.min(2 * size - 1 - at)
}

/// Returns `source` with `rows` and `columns` pixels added before and after it: the mirror image of the frame without
/// its lights. Outside the frame then lies what the gather assumed there, more of the same, but no second disc.
fn pad(source: &SourceFrame, rows: [usize; 2], columns: [usize; 2]) -> SourceFrame {
    let (height, width) = source.coc.dim();
    let (padded_height, padded_width) =
        (height + rows[0] + rows[1], width + columns[0] + columns[1]);
    // The windows of the mirrored pixels reach as far again into the frame.
    let ends = |[before, after]: [usize; 2], size: usize| {
        [
            0..(2 * before).min(size),
            size.saturating_sub(2 * after)..size,
        ]
    };
    let ([top, bottom], [left, right]) = (ends(rows, height), ends(columns, width));
    let parts = [
        (top, 0..width),
        (bottom, 0..width),
        (0..height, left),
        (0..height, right),
    ];
    let strips = crate::parallel::run_all(
        parts
            .map(|(rows, columns)| move || Strip::new(source, rows, columns))
            .into(),
    );
    let position = |index: usize| {
        let (y, x) = (index / padded_width, index % padded_width);
        (y as i64 - rows[0] as i64, x as i64 - columns[0] as i64)
    };
    let inside = |(y, x): (i64, i64)| (mirrored(y, height), mirrored(x, width));
    let mut rgba = Array3::zeros((padded_height, padded_width, 4));
    let mut coc = Array2::zeros((padded_height, padded_width));
    if let (Some(colours), Some(cocs)) = (rgba.as_slice_mut(), coc.as_slice_mut()) {
        crate::parallel::fill_bands(colours, 4 * padded_width, |first, band| {
            for (offset, colour) in band.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (y, x) = position(first / 4 + offset);
                let at = inside((y, x));
                let strip = if y < 0 {
                    0
                } else if y >= height as i64 {
                    1
                } else if x < 0 {
                    2
                } else if x >= width as i64 {
                    3
                } else {
                    for (channel, value) in colour.iter_mut().enumerate() {
                        *value = source.rgba[[at.0, at.1, channel]];
                    }
                    continue;
                };
                colour.copy_from_slice(&strips[strip].without_light(source, at));
            }
        });
        crate::parallel::fill_bands(cocs, padded_width, |first, band| {
            for (offset, coc) in band.iter_mut().enumerate() {
                *coc = source.coc[inside(position(first + offset))];
            }
        });
    }
    SourceFrame { rgba, coc }
}

/// Returns `frame` and `source` extended so that every disc that reaches the requested region has its sources. They are
/// unchanged when the region lies far enough from the frame edges.
pub(super) fn extend(
    frame: FrameGeometry,
    source: SourceFrame,
    settings: &Settings,
    max_radius: f32,
) -> (FrameGeometry, SourceFrame) {
    let reach = disc_reach(&source.coc, settings, max_radius);
    let (full, requested) = (frame.full, frame.requested);
    // Astigmatism warps sources from anywhere in the frame, so every region of it sees the same extension.
    let whole = astigmatism_active(settings);
    let missing = |distance: i32| {
        if whole {
            reach
        } else {
            (reach - distance).max(0)
        }
    };
    let extended = IVector4 {
        x: full.x - missing(requested.x - full.x),
        y: full.y - missing(requested.y - full.y),
        z: full.z + missing(full.z - requested.z),
        w: full.w + missing(full.w - requested.w),
    };
    if extended == full {
        return (frame, source);
    }
    let rows = [full.y - extended.y, extended.w - full.w].map(|count| count as usize);
    let columns = [full.x - extended.x, extended.z - full.z].map(|count| count as usize);
    let source = pad(&source, rows, columns);
    let (height, width) = source.coc.dim();
    (
        FrameGeometry {
            width,
            height,
            full: extended,
            ..frame
        },
        source,
    )
}

#[cfg(test)]
/// Hardware and host tests of the extension.
mod tests;
