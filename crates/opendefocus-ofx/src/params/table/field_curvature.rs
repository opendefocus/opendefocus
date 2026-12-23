//! The rows of the field curvature group in the parameter table.
use super::{ParamDef, ParamKind, boolean, float};

/// Switches the effect.
pub(super) const ENABLE: ParamDef = ParamDef {
    name: "fieldCurvatureEnable",
    label: "Enable",
    hint: "Bend the plane of focus, so that the corners focus at another distance than the centre",
    kind: ParamKind::Bool { default: false },
    group: "fieldCurvature",
    apply: |s, v| s.non_uniform.field_curvature.enable = boolean(v),
};

/// Strength and direction of the bend.
pub(super) const AMOUNT: ParamDef = ParamDef {
    name: "fieldCurvatureAmount",
    label: "Amount",
    hint: "How much the blur changes at the frame corners, in pixels like Size. Positive focuses the corners closer to the camera, negative farther away",
    kind: ParamKind::Double {
        min: -1000.0,
        max: 1000.0,
        default: 10.0,
    },
    group: "fieldCurvature",
    apply: |s, v| s.non_uniform.field_curvature.amount = float(v),
};
