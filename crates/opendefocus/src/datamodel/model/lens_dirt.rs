//! Settings of lens dirt, the dust and scratches on the front glass that show inside the bokeh.

/// Strength of the dirt by default.
const DEFAULT_AMOUNT: f32 = 1.0;
/// Part of the dirt image that one disc covers by default.
const DEFAULT_SIZE: f32 = 0.5;
/// How far that part moves by default for a light in a corner of the frame.
const DEFAULT_SHIFT: f32 = 0.5;

/// Artifact of dust, scratches and smears on the front of the lens. They are far too close to be seen themselves, but
/// they block part of the light of every defocused point, so they show as shadows inside the discs. A light in another
/// place passes through another part of the glass, so the dirt slides through its disc as the light moves.
///
/// It needs an image of the dirt, from `OpenDefocusRenderer::with_lens_dirt`.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LensDirt {
    /// Flag indicating whether lens dirt is enabled
    pub enable: bool,
    /// Strength of the dirt, from 0 (clean glass) to 1 (as in the image)
    pub amount: f32,
    /// Part of the image that one disc covers, as a share of its shorter side
    pub size: f32,
    /// How far that part moves for a light in a corner of the frame, as a share of half the shorter side of the image
    pub shift: f32,
}

impl Default for LensDirt {
    fn default() -> Self {
        Self {
            enable: false,
            amount: DEFAULT_AMOUNT,
            size: DEFAULT_SIZE,
            shift: DEFAULT_SHIFT,
        }
    }
}
