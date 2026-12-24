//! Settings of the highlight boost, which lifts bright and clipped lights before the blur.

/// Gain on top of one by default: a light clipped at 1 becomes 11.
const DEFAULT_AMOUNT: f32 = 10.0;
/// Value above which the boost starts by default: only what is close to clipping at 1.
const DEFAULT_THRESHOLD: f32 = 0.8;
/// Largest value the boost produces by default.
const DEFAULT_MAXIMUM: f32 = 20.0;
/// Share by which the boost gives way on large bright areas by default: fully, as only small lights lose much to the blur.
const DEFAULT_ADAPT: f32 = 1.0;

/// Lifts bright parts of the source before the blur, so that lights clipped by the camera make bright bokeh. All
/// channels of a pixel take the same gain, which keeps the hue, and pixels in focus keep their brightness.
///
/// The threshold and the maximum are values of the largest unpremultiplied colour channel, in linear scene units.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HighlightBoost {
    /// Whether the boost runs.
    pub enable: bool,
    /// Gain on top of one that a highlight well above the threshold gets, 0 or more: 1 doubles it.
    pub amount: f32,
    /// Value above which the boost starts, 0 or more. The full gain is reached at 1.25 times the threshold.
    pub threshold: f32,
    /// Value the boost never passes. Brighter pixels are left alone.
    pub maximum: f32,
    /// How far the boost gives way where highlights already fill the blur of a pixel, from 0, where every highlight
    /// gets the full gain, to 1.
    pub adapt: f32,
}

impl Default for HighlightBoost {
    fn default() -> Self {
        Self {
            enable: false,
            amount: DEFAULT_AMOUNT,
            threshold: DEFAULT_THRESHOLD,
            maximum: DEFAULT_MAXIMUM,
            adapt: DEFAULT_ADAPT,
        }
    }
}
