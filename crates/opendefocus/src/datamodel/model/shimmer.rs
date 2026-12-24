//! Settings of shimmer, the soft, tinted bands inside the bokeh that differ from disc to disc.

/// Strength of the pattern by default.
const DEFAULT_AMOUNT: f32 = 0.6;
/// Width after which the pattern repeats by default, as a share of the frame width.
const DEFAULT_SCALE: f32 = 0.35;
/// Strength of the colours by default.
const DEFAULT_COLOR: f32 = 0.6;
/// How far the colours part by default.
const DEFAULT_RAINBOW: f32 = 0.5;
/// Share of the soft bands by default.
const DEFAULT_SOFTNESS: f32 = 0.9;
/// Angle of the bands by default, in degrees.
const DEFAULT_ANGLE: f32 = 25.0;

/// Artifact of uneven glass in or in front of the lens: soft bands with the colours of a rainbow inside the defocused
/// discs. Every light shows its own patch of the pattern, which drifts through its disc as the light moves, and some discs
/// stay nearly clean.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Shimmer {
    /// Flag indicating whether shimmer is enabled
    pub enable: bool,
    /// Strength of the pattern, from 0 to 1
    pub amount: f32,
    /// Strength of the colours of the bands, from 0 (none) to 1
    pub color: f32,
    /// How far the glass parts the colours, from 0 (an orange and a blue side to every band) to 1 (a full rainbow)
    pub rainbow: f32,
    /// Look of the pattern, from 0 (thin, sharp lines) to 1 (broad, soft bands)
    pub softness: f32,
    /// Size of the pattern as a share of the frame width, so that proxies match
    pub scale: f32,
    /// Angle of the bands in degrees, counterclockwise
    pub angle: f32,
    /// Seed of the pattern
    pub seed: u32,
}

impl Default for Shimmer {
    fn default() -> Self {
        Self {
            enable: false,
            amount: DEFAULT_AMOUNT,
            color: DEFAULT_COLOR,
            rainbow: DEFAULT_RAINBOW,
            softness: DEFAULT_SOFTNESS,
            scale: DEFAULT_SCALE,
            angle: DEFAULT_ANGLE,
            seed: 0,
        }
    }
}
