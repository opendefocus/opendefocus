//! Settings of spherical aberration, the radial brightness profile of defocused discs.

/// Artifact that gives defocused discs a radial brightness profile that differs in front of and behind the
/// focus plane. A positive amount is an undercorrected lens: far discs get a bright rim, near discs a bright
/// core; a negative amount swaps the sides.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SphericalAberration {
    /// Flag indicating whether spherical aberration is enabled
    pub enable: bool,
    /// Amount of the effect, from -1 to 1
    pub amount: f32,
}

impl Default for SphericalAberration {
    fn default() -> Self {
        Self {
            enable: false,
            amount: 0.5,
        }
    }
}
