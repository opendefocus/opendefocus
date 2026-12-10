//! Small vector value types of the settings: 4 i32s, 2 u32s and 2 floats.

/// Vector containing 4 i32's
#[derive(Clone, Debug, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IVector4 {
    /// x
    pub x: i32,
    /// y
    pub y: i32,
    /// z
    pub z: i32,
    /// w
    pub w: i32,
}

/// Vector containing 2 u32's
#[derive(Clone, Debug, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct UVector2 {
    /// x
    pub x: u32,
    /// y
    pub y: u32,
}

/// Vector containing 2 floats
#[derive(Clone, Debug, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Vector2 {
    /// x
    pub x: f32,
    /// y
    pub y: f32,
}
