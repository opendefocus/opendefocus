//! Lifts the highlights of the source before the blur. It runs once on the full-size source, so the gathers of both
//! qualities and the highlight scatter read the same values, and it acts on each pixel alone, so regions and stripes
//! match the full frame.
#[cfg(test)]
/// Tests of the gain curve and hardware tests of boosted lights.
mod tests;

use super::{SourceFrame, half::smoothstep, inputs::validated_max_radius};
use crate::{
    datamodel::{HighlightBoost, Settings},
    error::Result,
};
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
    let boost = settings.defocus.highlight_boost;
    if !boost.enable {
        return Ok(());
    }
    let max_radius = validated_max_radius(settings)?;
    let full_size_scale = 1.0 / settings.defocus.proxy_scale();
    let rows = source
        .coc
        .nrows()
        .div_ceil(crate::parallel::thread_count())
        .max(1);
    let chunks = source
        .rgba
        .axis_chunks_iter_mut(Axis(0), rows)
        .zip(source.coc.axis_chunks_iter(Axis(0), rows));
    crate::parallel::run_all(
        chunks
            .map(|(rgba, coc)| move || boost_rows(boost, rgba, &coc, max_radius, full_size_scale))
            .collect(),
    );
    Ok(())
}

/// Boosts the pixels of `rgba` with the CoC `coc`, which `full_size_scale` turns into full-size pixels. The renderer
/// limits the CoC to `max_radius`.
fn boost_rows(
    boost: HighlightBoost,
    mut rgba: ArrayViewMut3<'_, f32>,
    coc: &ArrayView2<'_, f32>,
    max_radius: f32,
    full_size_scale: f32,
) {
    for (mut pixel, &coc) in rgba.lanes_mut(Axis(2)).into_iter().zip(coc) {
        // A pixel without alpha is plain added light, or comes from a source without a matte.
        let alpha = if pixel[3] > 0.0 { pixel[3] } else { 1.0 };
        let value = pixel[0].max(pixel[1]).max(pixel[2]) / alpha;
        if value <= boost.threshold {
            continue;
        }
        let radius = coc.abs().min(max_radius) * full_size_scale;
        let gain = gain(&boost, value, smoothstep(FADE_FROM, FADE_TO, radius));
        for channel in 0..3 {
            // A gain would lower a negative channel.
            if pixel[channel] > 0.0 {
                pixel[channel] *= gain;
            }
        }
    }
}

/// Returns the gain of a pixel whose largest channel is `value`, for the share `fade` of the full boost. It is one up
/// to the threshold and from the maximum on, and never lifts `value` above the maximum.
fn gain(boost: &HighlightBoost, value: f32, fade: f32) -> f32 {
    if !(value > boost.threshold && value < boost.maximum) {
        return 1.0;
    }
    let weight = smoothstep(boost.threshold, boost.threshold * (1.0 + KNEE), value);
    (1.0 + boost.amount * fade * weight).min(boost.maximum / value)
}
