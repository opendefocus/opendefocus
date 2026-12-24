//! The rows of the focus tilt group in the parameter table.
use super::{ParamDef, ParamKind, boolean, float};

/// Switches the effect.
pub(super) const ENABLE: ParamDef = ParamDef {
    name: "focusTiltEnable",
    label: "Enable",
    hint: "Lean the plane of focus, so that one side of the frame focuses closer than the other",
    kind: ParamKind::Bool { default: false },
    group: "focusTilt",
    apply: |s, v| s.non_uniform.focus_tilt.enable = boolean(v),
};

/// Strength and direction of the lean.
pub(super) const AMOUNT: ParamDef = ParamDef {
    name: "focusTiltAmount",
    label: "Amount",
    hint: "How much the blur changes from the centre to as far as the frame corners, in pixels like Size. Positive focuses the side that Angle points at closer to the camera, negative farther away",
    kind: ParamKind::Double {
        min: -1000.0,
        max: 1000.0,
        default: 10.0,
    },
    group: "focusTilt",
    apply: |s, v| s.non_uniform.focus_tilt.amount = float(v),
};

/// Direction of the lean.
pub(super) const ANGLE: ParamDef = ParamDef {
    name: "focusTiltAngle",
    label: "Angle",
    hint: "Direction of the lean in degrees: 0 is right, 90 is up and -90 is down",
    kind: ParamKind::Double {
        min: -360.0,
        max: 360.0,
        default: -90.0,
    },
    group: "focusTilt",
    apply: |s, v| s.non_uniform.focus_tilt.angle = float(v),
};
