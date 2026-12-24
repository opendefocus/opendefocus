//! Extends a frame past its edges before it is rendered. A lens draws a disc whether or not the sensor ends inside it,
//! but a gather divides every pixel by the sources that reach it, and beside the frame edge part of them is missing:
//! a highlight's disc grew up to four times brighter towards a corner.
use super::{
    SourceFrame,
    plan::{FrameGeometry, astigmatism_active},
    scatter::{self, astigmatic_stretch},
};
use crate::datamodel::{IVector4, Settings};
use crate::runners::adaptive::mirrored;
use ndarray::{Array1, Array2, Array3, ArrayView2, ArrayViewMut2, Axis, Zip, s};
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

/// Largest change of the CoC per pixel of one surface, which goes on past the edge. More is a silhouette.
const STEEPEST_SLOPE: f32 = 0.5;

/// Discs that touch an edge count for it, and so do those that reach a pixel whose own window crosses it: the front
/// coverage is weighed over a disc as large as the largest that arrives.
const REACHES_TO_EDGE: f32 = 2.0;

/// Returns the largest absolute value of `coc` in every row and in every column.
fn largest_per_line(coc: &Array2<f32>) -> [Vec<f32>; 2] {
    /// Values compared at a time, so that the compiler uses vector instructions.
    const LANES: usize = 8;
    let (height, width) = coc.dim();
    let scan = |rows: Range<usize>| {
        let mut columns = vec![0.0_f32; width];
        let largest: Vec<f32> = coc
            .slice(s![rows, ..])
            .rows()
            .into_iter()
            .map(|row| {
                let mut lanes = [0.0_f32; LANES];
                for (start, columns) in (0..width).step_by(LANES).zip(columns.chunks_mut(LANES)) {
                    let values = row.slice(s![start..start + columns.len()]);
                    for ((column, lane), value) in columns.iter_mut().zip(&mut lanes).zip(values) {
                        *column = column.max(value.abs());
                        *lane = lane.max(value.abs());
                    }
                }
                lanes.into_iter().fold(0.0, f32::max)
            })
            .collect();
        (largest, columns)
    };
    let mut rows = Vec::with_capacity(height);
    let mut columns = vec![0.0_f32; width];
    let band = crate::parallel::share_of(height);
    let scan = &scan;
    let bands = (0..height)
        .step_by(band)
        .map(|start| move || scan(start..(start + band).min(height)))
        .collect();
    for (band_rows, band_columns) in crate::parallel::run_all(bands) {
        rows.extend(band_rows);
        for (column, value) in columns.iter_mut().zip(band_columns) {
            *column = column.max(value);
        }
    }
    [rows, columns]
}

/// Returns how many pixels beside the left, top, right and bottom edge of the frame its discs need: the reach of the
/// largest disc near that edge, at most that of `max_radius`. Axial aberration enlarges channels, and astigmatism
/// and coma stretch discs.
fn edge_reach(coc: &Array2<f32>, settings: &Settings, max_radius: f32) -> [i32; 4] {
    let (axial, astigmatism) = (
        &settings.non_uniform.axial_aberration,
        &settings.non_uniform.astigmatism,
    );
    let mut scale = settings.non_uniform.coma.reach();
    if axial.enable {
        scale *= (1.0 - axial.amount.abs() * 0.25).abs().max(1.0);
    }
    if astigmatism.enable {
        scale *= astigmatic_stretch(astigmatism.amount, 1.0);
    }
    let side = |lines: &mut dyn Iterator<Item = &f32>| {
        lines.enumerate().fold(0, |reach, (distance, largest)| {
            let disc = (largest.min(max_radius) * scale).ceil() + REACH_MARGIN as f32;
            if (distance as f32) < REACHES_TO_EDGE * disc {
                reach.max(disc as i32)
            } else {
                reach
            }
        })
    };
    let [rows, columns] = largest_per_line(coc);
    [
        side(&mut columns.iter()),
        side(&mut rows.iter()),
        side(&mut columns.iter().rev()),
        side(&mut rows.iter().rev()),
    ]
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
    let mut rgba = Array3::zeros((padded_height, padded_width, 4));
    let mut coc = Array2::zeros((padded_height, padded_width));
    let (Some(colours), Some(cocs)) = (rgba.as_slice_mut(), coc.as_slice_mut()) else {
        return SourceFrame { rgba, coc };
    };
    let line = |first: usize| first as i64 - rows[0] as i64;
    crate::parallel::fill_bands(colours, 4 * padded_width, |first, band| {
        for (offset, row) in band.chunks_exact_mut(4 * padded_width).enumerate() {
            let y = line(first / (4 * padded_width) + offset);
            let inside = mirrored(y, height);
            let whole_row = match y {
                ..0 => Some(&strips[0]),
                y if y >= height as i64 => Some(&strips[1]),
                _ => None,
            };
            for (x, colour) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = x as i64 - columns[0] as i64;
                let strip = match (whole_row, x) {
                    (Some(strip), _) => strip,
                    (None, ..0) => &strips[2],
                    (None, x) if x >= width as i64 => &strips[3],
                    _ => continue,
                };
                *colour = strip.without_light(source, (inside, mirrored(x, width)));
            }
            if whole_row.is_none() {
                let frame = &mut row[4 * columns[0]..4 * (columns[0] + width)];
                let line = source.rgba.slice(s![inside, .., ..]);
                for (value, source) in frame.iter_mut().zip(line) {
                    *value = *source;
                }
            }
        }
    });
    crate::parallel::fill_bands(cocs, padded_width, |first, band| {
        for (offset, row) in band.chunks_exact_mut(padded_width).enumerate() {
            let line = source
                .coc
                .row(mirrored(line(first / padded_width + offset), height));
            for (x, coc) in row.iter_mut().enumerate() {
                *coc = line[mirrored(x as i64 - columns[0] as i64, width)];
            }
        }
    });
    continue_slopes(
        &mut coc,
        rows[0]..rows[0] + height,
        columns[0]..columns[0] + width,
    );
    SourceFrame { rgba, coc }
}

/// Continues the slope of the CoC past the frame, which is at `rows` and `columns` of the mirrored `coc`. A mirrored
/// slope has a kink at the edge, and the gather divides by the density of the discs: beside the edge of a sloping floor
/// that drew the discs of lights up to 18 % too dark or too bright.
fn continue_slopes(coc: &mut Array2<f32>, rows: Range<usize>, columns: Range<usize>) {
    for (axis, inside) in [(Axis(1), columns), (Axis(0), rows)] {
        let size = coc.len_of(axis);
        for (outside, inverted) in [(inside.start, false), (size - inside.end, true)] {
            let mut lines = coc.view_mut();
            if inverted {
                lines.invert_axis(axis);
            }
            let (mut border, frame) = lines.split_at(axis, outside);
            continue_slope(
                &mut border,
                &frame.slice_axis(axis, (..inside.len()).into()),
                axis,
            );
        }
    }
}

/// Continues `frame` into the `border` before it along `axis`, as far as its CoC changes gradually from the edge on.
/// Behind a silhouette the border keeps the mirror image, or its CoC would not belong to its colour. The CoC keeps its
/// sign: a surface that reaches the focus outside the frame has no disc that comes back into it.
fn continue_slope(border: &mut ArrayViewMut2<'_, f32>, frame: &ArrayView2<'_, f32>, axis: Axis) {
    let outside = border.len_of(axis);
    let edge = frame.index_axis(axis, 0);
    let mut gradual = Array1::from_elem(edge.len(), true);
    for distance in 1..=outside.min(frame.len_of(axis) - 1) {
        Zip::from(border.index_axis_mut(axis, outside - distance))
            .and(frame.index_axis(axis, distance))
            .and(frame.index_axis(axis, distance - 1))
            .and(edge)
            .and(&mut gradual)
            .for_each(|coc, inner, outer, edge, gradual| {
                *gradual &= (inner - outer).abs() <= STEEPEST_SLOPE;
                if *gradual {
                    let continued = 2.0 * edge - inner;
                    *coc = if *edge < 0.0 {
                        continued.min(0.0)
                    } else {
                        continued.max(0.0)
                    };
                }
            });
    }
}

/// Returns `frame` and `source` extended so that every disc that reaches the requested region has its sources. They are
/// unchanged when the region lies far enough from the frame edges.
pub(super) fn extend(
    frame: FrameGeometry,
    source: SourceFrame,
    settings: &Settings,
    max_radius: f32,
) -> (FrameGeometry, SourceFrame) {
    let reach = edge_reach(&source.coc, settings, max_radius);
    let (full, requested) = (frame.full, frame.requested);
    // Astigmatism warps sources from anywhere in the frame, so every region of it sees the same extension.
    let whole = astigmatism_active(settings);
    let missing = |reach: i32, distance: i32| {
        if whole {
            reach
        } else {
            (reach - distance).max(0)
        }
    };
    let extended = IVector4 {
        x: full.x - missing(reach[0], requested.x - full.x),
        y: full.y - missing(reach[1], requested.y - full.y),
        z: full.z + missing(reach[2], full.z - requested.z),
        w: full.w + missing(reach[3], full.w - requested.w),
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
