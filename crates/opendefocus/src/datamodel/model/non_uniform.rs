//! Settings of the lens effects that change with the position in the frame, and of the axial aberration colours.
use super::UnknownEnumValue;

/// Artifact that causes the bokeh shape to be cut by the distance to the
/// center of the lens.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[allow(
    clippy::struct_excessive_bools,
    reason = "mirrors the independent boolean flags of the settings schema"
)]
pub struct Catseye {
    /// Flag indicating whether the catseye effect is enabled
    pub enable: bool,
    /// Amount of the catseye effect
    pub amount: f32,
    /// Gamma correction for the effect
    pub gamma: f32,
    /// Softness of the effect edges
    pub softness: f32,
    /// Flag indicating whether to invert the effect
    pub inverse: bool,
    /// Flag indicating whether to invert the effect for foreground
    pub inverse_foreground: bool,
    /// Flag indicating whether the effect should be relative to screen size
    pub relative_to_screen: bool,
}

impl Default for Catseye {
    fn default() -> Self {
        Self {
            enable: false,
            amount: 0.5,
            gamma: 1.0,
            softness: 0.2,
            inverse: false,
            inverse_foreground: true,
            relative_to_screen: false,
        }
    }
}

/// Artifact that is caused by the light rays entering the lens at a different
/// rate at different focal distances.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AxialAberration {
    /// Flag indicating whether axial aberration is enabled
    pub enable: bool,
    /// Amount of the axial aberration effect
    pub amount: f32,
    /// Color type for the aberration
    pub color_type: i32,
}

impl Default for AxialAberration {
    fn default() -> Self {
        Self {
            enable: false,
            amount: 0.5,
            color_type: AxialAberrationType::RedBlue as i32,
        }
    }
}

impl AxialAberration {
    /// Returns the value of `color_type`, or the default if it is set to an invalid enum value.
    #[must_use]
    pub fn color_type(&self) -> AxialAberrationType {
        TryFrom::try_from(self.color_type).unwrap_or(AxialAberrationType::RedBlue)
    }

    /// Sets `color_type` to the provided enum value.
    pub fn set_color_type(&mut self, value: AxialAberrationType) {
        self.color_type = value as i32;
    }
}

/// Artifact that is caused by light being blocked on the lens by matte boxes.
///
/// This struct represents barndoors, which simulates physical obstacles
/// that partially block light from reaching the lens.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Barndoors {
    /// Flag indicating whether barndoors are enabled
    pub enable: bool,
    /// Amount of the barndoors effect
    pub amount: f32,
    /// Gamma correction for the effect
    pub gamma: f32,
    /// Flag indicating whether to invert the effect
    pub inverse: bool,
    /// Flag indicating whether to invert the effect for foreground
    pub inverse_foreground: bool,
    /// Top position of the barndoors
    pub top: f32,
    /// Bottom position of the barndoors
    pub bottom: f32,
    /// Left position of the barndoors
    pub left: f32,
    /// Right position of the barndoors
    pub right: f32,
}

impl Default for Barndoors {
    fn default() -> Self {
        Self {
            enable: false,
            amount: 0.5,
            gamma: 1.0,
            inverse: false,
            inverse_foreground: true,
            top: 100.0,
            bottom: 100.0,
            left: 100.0,
            right: 100.0,
        }
    }
}

/// Artifact that causes the kernel shape to be stretched more towards the edge
/// of the image.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Astigmatism {
    /// Flag indicating whether astigmatism is enabled
    pub enable: bool,
    /// Amount of the astigmatism effect
    pub amount: f32,
    /// Gamma correction for the effect
    pub gamma: f32,
}

impl Default for Astigmatism {
    fn default() -> Self {
        Self {
            enable: false,
            amount: 0.5,
            gamma: 1.0,
        }
    }
}

pub use super::{
    coma::Coma, field_curvature::FieldCurvature, focus_tilt::FocusTilt, shimmer::Shimmer,
    spherical_aberration::SphericalAberration,
};

/// Combination struct of all non uniform settings.
///
/// These artifacts replicate unique artifacts,
/// that are different according to the position of the convolution.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Settings {
    /// Catseye effect settings
    pub catseye: Catseye,
    /// Axial aberration settings
    pub axial_aberration: AxialAberration,
    /// Astigmatism settings
    pub astigmatism: Astigmatism,
    /// Barndoors settings
    pub barndoors: Barndoors,
    /// Spherical aberration settings
    #[cfg_attr(feature = "serde", serde(default))]
    pub spherical_aberration: SphericalAberration,
    /// Shimmer settings
    #[cfg_attr(feature = "serde", serde(default))]
    pub shimmer: Shimmer,
    /// Field curvature settings
    #[cfg_attr(feature = "serde", serde(default))]
    pub field_curvature: FieldCurvature,
    /// Focus tilt settings
    #[cfg_attr(feature = "serde", serde(default))]
    pub focus_tilt: FocusTilt,
    /// Coma settings
    #[cfg_attr(feature = "serde", serde(default))]
    pub coma: Coma,
    /// Flag indicating whether to invert effects for foreground
    pub inverse_foreground: bool,
    /// Whether the blurred foreground cuts into the bokeh of the background, as in a real lens. Off by default, and
    /// without effect in 2D mode.
    #[cfg_attr(feature = "serde", serde(default))]
    pub eclipsed_bokeh: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            catseye: Catseye::default(),
            axial_aberration: AxialAberration::default(),
            astigmatism: Astigmatism::default(),
            barndoors: Barndoors::default(),
            spherical_aberration: SphericalAberration::default(),
            shimmer: Shimmer::default(),
            field_curvature: FieldCurvature::default(),
            focus_tilt: FocusTilt::default(),
            coma: Coma::default(),
            inverse_foreground: true,
            eclipsed_bokeh: false,
        }
    }
}

/// Color combination for axial aberration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AxialAberrationType {
    /// Red and blue color combination
    #[default]
    RedBlue = 0,
    /// Blue and yellow color combination
    BlueYellow = 1,
    /// Green and purple color combination
    GreenPurple = 2,
}

impl AxialAberrationType {
    /// Returns `true` if `value` is a variant of `AxialAberrationType`.
    #[must_use]
    pub const fn is_valid(value: i32) -> bool {
        matches!(value, 0..=2)
    }

    /// String value of the enum field names used in the settings definition.
    ///
    /// The values are not transformed in any way and thus are considered stable
    /// and safe for programmatic use.
    #[must_use]
    pub fn as_str_name(&self) -> &'static str {
        match self {
            Self::RedBlue => "RED_BLUE",
            Self::BlueYellow => "BLUE_YELLOW",
            Self::GreenPurple => "GREEN_PURPLE",
        }
    }

    /// Creates an enum from field names used in the settings definition.
    #[must_use]
    pub fn from_str_name(value: &str) -> Option<Self> {
        match value {
            "RED_BLUE" => Some(Self::RedBlue),
            "BLUE_YELLOW" => Some(Self::BlueYellow),
            "GREEN_PURPLE" => Some(Self::GreenPurple),
            _ => None,
        }
    }
}

impl From<AxialAberrationType> for i32 {
    fn from(value: AxialAberrationType) -> i32 {
        value as i32
    }
}

impl TryFrom<i32> for AxialAberrationType {
    type Error = UnknownEnumValue;

    fn try_from(value: i32) -> Result<Self, UnknownEnumValue> {
        match value {
            0 => Ok(Self::RedBlue),
            1 => Ok(Self::BlueYellow),
            2 => Ok(Self::GreenPurple),
            _ => Err(UnknownEnumValue(value)),
        }
    }
}
