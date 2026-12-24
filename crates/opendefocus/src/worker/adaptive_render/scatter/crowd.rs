//! Handover of crowded highlights to the gather: where many discs overlap, none is visible on its own and the gather
//! draws the same picture, while every disc of the scatter costs time.
use super::{ALPHA, Highlight};
use crate::worker::adaptive_render::half::smoothstep;
use ndarray::{Array2, Array3};
use std::f32::consts::FRAC_PI_4;

/// Highlights within the disc of a highlight from which the gather takes over, and the number at which it does so
/// entirely. Up to the first number a frame is drawn as before.
const CROWD: [f32; 2] = [64.0, 128.0];

/// Radius in half-size pixels up to which [`CROWD`] holds. A larger disc takes as many more highlights as its area is
/// larger: the gather's samples lie farther apart there, and a mesh of them showed in the disc of a dim window.
const CROWD_RADIUS: f32 = 32.0;

/// What a highlight counts for, in quarters: one of a light of several pixels draws one disc, where a point draws up to
/// four.
const QUARTERS: [u32; 2] = [4, 1];

/// Weights of the pixels up to one away along an axis, over which the light left to the gather is spread. The gather
/// samples a disc, and samples that hit or miss single bright pixels gave it a fine texture.
const SPREAD: [f32; 3] = [0.25, 0.5, 0.25];
/// Largest CoC difference in half-size pixels to a neighbour that takes some of the light: the same surface.
const SAME_SURFACE: f32 = 1.0;

/// Dims every one of the `highlights` found in the half-size frame `rgba` by how many others lie within its disc, and
/// drops those that the gather takes over entirely. The light the gather takes is spread over the neighbours in `rgba`,
/// which still holds that of the returned ones.
pub(super) fn thin_out(
    highlights: Vec<Highlight>,
    rgba: &mut Array3<f32>,
    coc: &Array2<f32>,
) -> Vec<Highlight> {
    let (height, width) = coc.dim();
    if highlights.len() as f32 <= CROWD[0] {
        return highlights;
    }
    // Entry (y, x) counts the highlights, in quarters, above row y and left of column x.
    let mut counts = Array2::<u32>::zeros((height + 1, width + 1));
    for highlight in &highlights {
        counts[[highlight.y + 1, highlight.x + 1]] = QUARTERS[usize::from(highlight.wide)];
    }
    for y in 1..=height {
        let mut row = 0;
        for x in 1..=width {
            row += counts[[y, x]];
            counts[[y, x]] = counts[[y - 1, x]] + row;
        }
    }
    highlights
        .into_iter()
        .filter_map(|mut highlight| {
            let reach = highlight.radius.ceil() as usize;
            let (top, left) = (
                highlight.y.saturating_sub(reach),
                highlight.x.saturating_sub(reach),
            );
            let bottom = (highlight.y + reach + 1).min(height);
            let right = (highlight.x + reach + 1).min(width);
            let square = (counts[[bottom, right]] + counts[[top, left]])
                - (counts[[top, right]] + counts[[bottom, left]]);
            let area = (highlight.radius / CROWD_RADIUS).powi(2).max(1.0);
            let crowd = FRAC_PI_4 * square as f32 / QUARTERS[0] as f32 / area;
            let kept = 1.0 - smoothstep(CROWD[0], CROWD[1], crowd);
            if kept < 1.0 {
                spread(&highlight, 1.0 - kept, rgba, coc);
            }
            highlight.rgba = highlight.rgba.map(|value| value * kept);
            (kept > 0.0).then_some(highlight)
        })
        .collect()
}

/// Moves the `share` of the light of `highlight` from its pixel in `rgba` to the pixels of the same surface around it,
/// by the weights of [`SPREAD`].
fn spread(highlight: &Highlight, share: f32, rgba: &mut Array3<f32>, coc: &Array2<f32>) {
    let (y, x) = (highlight.y, highlight.x);
    for (row, vertical) in (y - 1..=y + 1).zip(SPREAD) {
        for (column, horizontal) in (x - 1..=x + 1).zip(SPREAD) {
            if (coc[[row, column]] - highlight.coc).abs() > SAME_SURFACE {
                continue;
            }
            for channel in 0..ALPHA {
                let light = highlight.rgba[channel] * share * vertical * horizontal;
                rgba[[y, x, channel]] -= light;
                rgba[[row, column, channel]] += light;
            }
        }
    }
}
