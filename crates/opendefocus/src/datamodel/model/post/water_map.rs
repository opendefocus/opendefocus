//! What the image next to the picture means to the water drops.
use crate::datamodel::UnknownEnumValue;

/// Use of the map of the water drops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum WaterMap {
    /// No map: the drops lie at random.
    #[default]
    None = 0,
    /// The map decides where the drops lie: white has as many as the settings give, black has none.
    Placement = 1,
    /// The map is the water itself: its height, from 0 (dry glass) to 1 (as high as the radius of the largest drops).
    Height = 2,
}

impl From<WaterMap> for i32 {
    fn from(value: WaterMap) -> i32 {
        value as i32
    }
}

impl TryFrom<i32> for WaterMap {
    type Error = UnknownEnumValue;

    fn try_from(value: i32) -> Result<Self, UnknownEnumValue> {
        match value {
            0 => Ok(Self::None),
            1 => Ok(Self::Placement),
            2 => Ok(Self::Height),
            _ => Err(UnknownEnumValue(value)),
        }
    }
}
