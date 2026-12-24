//! The rows of the axial aberration group in the parameter table.
use super::{AxialAberrationType, ParamDef, ParamKind, boolean, choice, color, float};

/// Switches the effect.
pub(super) const ENABLE: ParamDef = ParamDef {
    name: "axialAberrationEnable",
    label: "Enable",
    hint: "Colour fringing from light focusing at different distances",
    kind: ParamKind::Bool { default: false },
    group: "axialAberration",
    apply: |s, v| s.non_uniform.axial_aberration.enable = boolean(v),
};

/// Strength of the fringes.
pub(super) const AMOUNT: ParamDef = ParamDef {
    name: "axialAberrationAmount",
    label: "Amount",
    hint: "Strength of the axial aberration",
    kind: ParamKind::Double {
        min: -4.0,
        max: 4.0,
        default: 0.5,
    },
    group: "axialAberration",
    apply: |s, v| s.non_uniform.axial_aberration.amount = float(v),
};

/// Colour pair of the fringes.
pub(super) const COLORS: ParamDef = ParamDef {
    name: "axialAberrationColorType",
    label: "Colors",
    hint: "Colour pair of the axial aberration. Custom takes the two colours below",
    kind: ParamKind::Choice {
        // Indexed by the raw `AxialAberrationType` value.
        options: &["Red / Blue", "Blue / Yellow", "Green / Purple", "Custom"],
        default: AxialAberrationType::RedBlue as i32,
    },
    group: "axialAberration",
    apply: |s, v| s.non_uniform.axial_aberration.color_type = choice(v),
};

/// Fringe in front of focus.
pub(super) const FRONT_COLOR: ParamDef = ParamDef {
    name: "axialAberrationFrontColor",
    label: "Front Color",
    hint: "Colour of the fringe in front of the focus, with Colors on Custom. How bright it is does not matter",
    kind: ParamKind::Color {
        default: [1.0, 0.5, 0.0],
    },
    group: "axialAberration",
    apply: |s, v| s.non_uniform.axial_aberration.front_color = color(v),
};

/// Fringe behind focus.
pub(super) const BACK_COLOR: ParamDef = ParamDef {
    name: "axialAberrationBackColor",
    label: "Back Color",
    hint: "Colour of the fringe behind the focus, with Colors on Custom. How bright it is does not matter",
    kind: ParamKind::Color {
        default: [0.0, 0.5, 1.0],
    },
    group: "axialAberration",
    apply: |s, v| s.non_uniform.axial_aberration.back_color = color(v),
};
