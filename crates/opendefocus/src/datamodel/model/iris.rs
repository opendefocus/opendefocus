//! Settings of the iris, which shapes the bokeh by the f-stop of the camera.

/// Widest f-stop of the lens by default.
const DEFAULT_WIDE_OPEN: f32 = 1.4;
/// Turn of the blades per stop by default, in degrees.
const DEFAULT_ROTATION: f32 = 5.0;

/// Iris: the f-stop of the camera shapes the bokeh, not only its size. Wide open it is round, stopped down the blades show
/// and turn, and the catseye fades. It works with a camera in Depth mode only, as nothing else has an f-stop.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Iris {
    /// Whether the f-stop shapes the bokeh.
    pub enable: bool,
    /// Widest f-stop of the lens, at which the bokeh is round. Wider f-stops of the camera count as this one.
    pub wide_open_f_stop: f32,
    /// Degrees that the blades turn with every stop below it.
    pub rotation_per_stop: f32,
}

impl Default for Iris {
    fn default() -> Self {
        Self {
            enable: false,
            wide_open_f_stop: DEFAULT_WIDE_OPEN,
            rotation_per_stop: DEFAULT_ROTATION,
        }
    }
}
