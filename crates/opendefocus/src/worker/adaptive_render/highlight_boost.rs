//! Lifts the highlights of the source before the blur. It runs once on the full-size source, so the gathers of both
//! qualities and the highlight scatter read the same values. How far it gives way at a pixel depends on the highlights
//! within the blur of that pixel, for which a region needs [`crate::highlight_boost_padding`].
#[cfg(test)]
/// Tests of the gain curve and hardware tests of boosted lights.
mod tests;

/// Share of the blur of a pixel that highlights fill.
mod coverage;

use super::{SourceFrame, half::smoothstep, inputs::validated_max_radius};
use crate::{
    datamodel::{HighlightBoost, Settings},
    error::Result,
};
use coverage::Coverage;
use ndarray::{ArrayView2, ArrayViewMut3, Axis};

/// Width of the ramp from no gain at the threshold to the full gain, as a share of the threshold. A light clipped at
/// 1 gets the full gain at the default threshold of 0.8.
const KNEE: f32 = 0.25;
/// CoC magnitude in full-size pixels up to which a pixel is in focus and keeps its brightness.
const FADE_FROM: f32 = 0.5;
/// CoC magnitude in full-size pixels from which a highlight gets the full gain. The wide ramp keeps a focus pull from
/// jumping in brightness.
const FADE_TO: f32 = 8.0;

/// Boosts the highlights of `source` as `settings` ask, or does nothing when the boost is disabled.
///
/// # Errors
/// Returns `InvalidParameter` when the largest CoC radius of the settings is invalid.
pub(super) fn apply(settings: &Settings, source: &mut SourceFrame) -> Result<()> {
    if !settings.defocus.highlight_boost.enable {
        return Ok(());
    }
    let curve = Curve {
        boost: settings.defocus.highlight_boost,
        max_radius: validated_max_radius(settings)?,
        full_size_scale: 1.0 / settings.defocus.proxy_scale(),
    };
    curve.apply(source);
    Ok(())
}

/// The boost, and the blur of a frame that decides where it applies.
#[derive(Clone, Copy)]
struct Curve {
    /// Settings of the boost.
    boost: HighlightBoost,
    /// Radius in pixels to which the renderer limits the CoC.
    max_radius: f32,
    /// Scale from the pixels of the frame to full-size pixels.
    full_size_scale: f32,
}

impl Curve {
    /// Boosts the highlights of `source`.
    fn apply(self, source: &mut SourceFrame) {
        let coverage = (self.boost.adapt > 0.0).then(|| {
            Coverage::new(source.coc.dim(), |row, column| {
                let pixel = [0, 1, 2, 3].map(|channel| source.rgba[[row, column, channel]]);
                self.share(value(pixel), source.coc[[row, column]])
            })
        });
        let rows = source
            .coc
            .nrows()
            .div_ceil(crate::parallel::thread_count())
            .max(1);
        let coverage = coverage.as_ref();
        let chunks = source
            .rgba
            .axis_chunks_iter_mut(Axis(0), rows)
            .zip(source.coc.axis_chunks_iter(Axis(0), rows));
        crate::parallel::run_all(
            chunks
                .enumerate()
                .map(|(index, (rgba, coc))| {
                    move || self.boost_rows(rgba, &coc, index * rows, coverage)
                })
                .collect(),
        );
    }

    /// Boosts the pixels of `rgba` with the CoC `coc`, whose first row is `first_row` of the frame. The boost gives way
    /// to the highlights in `coverage`.
    fn boost_rows(
        self,
        mut rgba: ArrayViewMut3<'_, f32>,
        coc: &ArrayView2<'_, f32>,
        first_row: usize,
        coverage: Option<&Coverage>,
    ) {
        for ((row, column), &coc) in coc.indexed_iter() {
            let pixel = [0, 1, 2, 3].map(|channel| rgba[[row, column, channel]]);
            let value = value(pixel);
            let share = self.share(value, coc);
            if share <= 0.0 {
                continue;
            }
            let radius = coc.abs().min(self.max_radius);
            let covered = coverage.map_or(0.0, |c| c.mean(first_row + row, column, radius));
            let gain = self.gain(value, share, covered);
            for channel in 0..3 {
                // A gain would lower a negative channel.
                if pixel[channel] > 0.0 {
                    rgba[[row, column, channel]] = pixel[channel] * gain;
                }
            }
        }
    }

    /// Returns the share of the full boost for a pixel whose largest channel is `value`: zero up to the threshold and
    /// in focus, one well above both.
    fn share(self, value: f32, coc: f32) -> f32 {
        let threshold = self.boost.threshold;
        if value.is_nan() || value <= threshold {
            return 0.0;
        }
        let radius = coc.abs().min(self.max_radius) * self.full_size_scale;
        smoothstep(threshold, threshold * (1.0 + KNEE), value)
            * smoothstep(FADE_FROM, FADE_TO, radius)
    }

    /// Returns the gain of a pixel whose largest channel is `value`, for the `share` of the full boost, where highlights
    /// fill the part `covered` of its blur. The gain never lifts `value` above the maximum, and is one from there on.
    ///
    /// Blurred, a light keeps about the part of its brightness that it covers. The gain makes up for that loss: a small
    /// light gets all of it, one that fills its blur loses nothing and gets less than a doubling.
    fn gain(self, value: f32, share: f32, covered: f32) -> f32 {
        let HighlightBoost {
            amount,
            maximum,
            adapt,
            ..
        } = self.boost;
        if value >= maximum {
            return 1.0;
        }
        (1.0 + amount * share / (1.0 + amount * adapt * covered)).min(maximum / value)
    }
}

/// Returns the largest unpremultiplied colour channel of `pixel`.
fn value(pixel: [f32; 4]) -> f32 {
    // A pixel without alpha is plain added light, or comes from a source without a matte.
    let alpha = if pixel[3] > 0.0 { pixel[3] } else { 1.0 };
    pixel[0].max(pixel[1]).max(pixel[2]) / alpha
}
