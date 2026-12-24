//! Settings of focus tilt, which focuses one side of the frame closer than the other.

/// Change of the CoC half a frame diagonal from the lens centre by default, in full-size pixels.
const DEFAULT_AMOUNT: f32 = 10.0;
/// Direction of the lean by default, in degrees: the bottom of the frame focuses closer, as a floor needs.
const DEFAULT_ANGLE: f32 = -90.0;

/// Focus tilt: the plane of focus leans, as with a tilt lens or a lens that is not mounted straight. The blur changes
/// evenly along one direction through the lens centre.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FocusTilt {
    /// Whether the focus is tilted.
    pub enable: bool,
    /// Change of the CoC in full-size pixels at the distance of the frame corners from the lens centre, for a centred
    /// lens. Positive focuses the side that `angle` points at closer to the camera, negative farther away. It scales with
    /// the size multiplier.
    pub amount: f32,
    /// Direction of the lean in degrees, counterclockwise: 0 is right, 90 is up.
    pub angle: f32,
}

impl Default for FocusTilt {
    fn default() -> Self {
        Self {
            enable: false,
            amount: DEFAULT_AMOUNT,
            angle: DEFAULT_ANGLE,
        }
    }
}
