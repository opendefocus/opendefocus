//! The rows of the barndoors group in the parameter table.
use super::{ParamDef, ParamKind, boolean, float};

/// Switches the effect.
pub(super) const ENABLE: ParamDef = ParamDef {
    name: "barndoorsEnable",
    label: "Enable",
    hint: "Block part of the aperture with matte boxes",
    kind: ParamKind::Bool { default: false },
    group: "barndoors",
    apply: |s, v| s.non_uniform.barndoors.enable = boolean(v),
};

/// Strength of the barndoors: 1 cuts the bokeh to a sliver at the frame edge, negative cuts it from the other side.
pub(super) const AMOUNT: ParamDef = ParamDef {
    name: "barndoorsAmount",
    label: "Amount",
    hint: "Strength of the barndoors: 1 cuts the bokeh to a sliver at the frame edge, negative cuts it from the other side",
    kind: ParamKind::Double {
        min: -1.0,
        max: 1.0,
        default: 0.5,
    },
    group: "barndoors",
    apply: |s, v| s.non_uniform.barndoors.amount = float(v),
};

/// Gamma correction of the barndoors.
pub(super) const GAMMA: ParamDef = ParamDef {
    name: "barndoorsGamma",
    label: "Gamma",
    hint: "Gamma correction of the barndoors",
    kind: ParamKind::Double {
        min: 0.01,
        max: 10.0,
        default: 1.0,
    },
    group: "barndoors",
    apply: |s, v| s.non_uniform.barndoors.gamma = float(v),
};

/// Invert the barndoors effect.
pub(super) const INVERSE: ParamDef = ParamDef {
    name: "barndoorsInverse",
    label: "Inverse",
    hint: "Invert the barndoors effect",
    kind: ParamKind::Bool { default: false },
    group: "barndoors",
    apply: |s, v| s.non_uniform.barndoors.inverse = boolean(v),
};

/// Position of the top barndoor.
pub(super) const TOP: ParamDef = ParamDef {
    name: "barndoorsTop",
    label: "Top",
    hint: "Position of the top barndoor",
    kind: ParamKind::Double {
        min: 0.0,
        max: 100.0,
        default: 100.0,
    },
    group: "barndoors",
    apply: |s, v| s.non_uniform.barndoors.top = float(v),
};

/// Position of the bottom barndoor.
pub(super) const BOTTOM: ParamDef = ParamDef {
    name: "barndoorsBottom",
    label: "Bottom",
    hint: "Position of the bottom barndoor",
    kind: ParamKind::Double {
        min: 0.0,
        max: 100.0,
        default: 100.0,
    },
    group: "barndoors",
    apply: |s, v| s.non_uniform.barndoors.bottom = float(v),
};

/// Position of the left barndoor.
pub(super) const LEFT: ParamDef = ParamDef {
    name: "barndoorsLeft",
    label: "Left",
    hint: "Position of the left barndoor",
    kind: ParamKind::Double {
        min: 0.0,
        max: 100.0,
        default: 100.0,
    },
    group: "barndoors",
    apply: |s, v| s.non_uniform.barndoors.left = float(v),
};

/// Position of the right barndoor.
pub(super) const RIGHT: ParamDef = ParamDef {
    name: "barndoorsRight",
    label: "Right",
    hint: "Position of the right barndoor",
    kind: ParamKind::Double {
        min: 0.0,
        max: 100.0,
        default: 100.0,
    },
    group: "barndoors",
    apply: |s, v| s.non_uniform.barndoors.right = float(v),
};
