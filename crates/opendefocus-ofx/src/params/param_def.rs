//! One row of the parameter table: a parameter's host definition and the function that writes its
//! value into the render settings.

use super::{ParamKind, ParamValue, Settings};

/// One row of the parameter table.
#[derive(Clone, Copy)]
pub struct ParamDef {
    /// Stable host identifier. Never rename after release; saved projects use it.
    pub name: &'static str,
    /// Caption shown next to the control.
    pub label: &'static str,
    /// Tooltip text describing what the parameter does.
    pub hint: &'static str,
    /// Host type and range of the parameter, with its default.
    pub kind: ParamKind,
    /// Name of the group in [`GROUPS`] that contains this parameter.
    pub group: &'static str,
    /// Writes a value into the settings. Receives a value of the matching variant.
    pub apply: fn(&mut Settings, ParamValue),
}

impl ParamDef {
    /// The default value of this parameter as a [`ParamValue`].
    #[must_use]
    pub fn default_value(&self) -> ParamValue {
        match self.kind {
            ParamKind::Double { default, .. } => ParamValue::Double(default),
            ParamKind::Int { default, .. } => ParamValue::Int(default),
            ParamKind::Bool { default } => ParamValue::Bool(default),
            ParamKind::Choice { default, .. } => ParamValue::Choice(default),
            ParamKind::Color { default } => ParamValue::Color(default),
        }
    }
}
