//! Settings of coma, the lopsided discs towards the corners of the frame.
use crate::coma;

/// Artifact that gives defocused discs a bright tip and a wide, dim tail, more so farther from the lens centre. With a
/// positive amount the tail points away from the centre, with a negative amount towards it.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Coma {
    /// Flag indicating whether coma is enabled
    pub enable: bool,
    /// Amount of the effect in the corners of the frame, from -1 to 1
    pub amount: f32,
}

impl Coma {
    /// Returns how many times its radius a disc can reach anywhere in the frame, 1 when disabled.
    pub(crate) fn reach(self) -> f32 {
        if self.enable {
            coma::reach(coma::COMA_MAX * self.amount.abs().min(1.0))
        } else {
            1.0
        }
    }
}

impl Default for Coma {
    fn default() -> Self {
        Self {
            enable: false,
            amount: 0.5,
        }
    }
}
