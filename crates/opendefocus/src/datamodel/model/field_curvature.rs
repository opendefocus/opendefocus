//! Settings of field curvature, which focuses the corners at another distance than the centre.

/// Change of the CoC at the frame corner by default, in full-size pixels.
const DEFAULT_AMOUNT: f32 = 10.0;

/// Field curvature: the plane of focus is a bowl instead of flat. With the centre of the frame sharp, the corners focus
/// closer or farther away, more so with the square of the distance from the lens centre.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FieldCurvature {
    /// Whether the focus is curved.
    pub enable: bool,
    /// Change of the CoC at the frame corner in full-size pixels, for a centred lens. Positive focuses the corners closer
    /// to the camera, negative farther away. It scales with the size multiplier.
    pub amount: f32,
}

impl Default for FieldCurvature {
    fn default() -> Self {
        Self {
            enable: false,
            amount: DEFAULT_AMOUNT,
        }
    }
}
