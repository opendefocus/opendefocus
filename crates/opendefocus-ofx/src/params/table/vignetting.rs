//! The rows of the vignetting group in the parameter table.
use super::{ParamDef, ParamKind, boolean, float};

/// Switches the effect.
pub(super) const ENABLE: ParamDef = ParamDef {
    name: "vignettingEnable",
    label: "Enable",
    hint: "Darken the frame towards the corners, as a real lens does. It does not depend on the focus",
    kind: ParamKind::Bool { default: false },
    group: "vignetting",
    apply: |s, v| s.post.vignetting.enable = boolean(v),
};

/// Light that the corners lose.
pub(super) const AMOUNT: ParamDef = ParamDef {
    name: "vignettingAmount",
    label: "Amount",
    hint: "Share of the light that the corners of the frame lose: 0.5 is one stop",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 0.4,
    },
    group: "vignetting",
    apply: |s, v| s.post.vignetting.amount = float(v),
};

/// Where the darkening starts.
pub(super) const START: ParamDef = ParamDef {
    name: "vignettingStart",
    label: "Start",
    hint: "Distance from the lens centre at which the darkening starts: 0 is the centre, 1 the corners",
    kind: ParamKind::Double {
        min: 0.0,
        max: 0.99,
        default: 0.0,
    },
    group: "vignetting",
    apply: |s, v| s.post.vignetting.start = float(v),
};

/// Shape of the darkening.
pub(super) const FALLOFF: ParamDef = ParamDef {
    name: "vignettingFalloff",
    label: "Falloff",
    hint: "How the light falls off towards the corners: 1 is even, higher values keep the middle brighter",
    kind: ParamKind::Double {
        min: 0.1,
        max: 10.0,
        default: 2.0,
    },
    group: "vignetting",
    apply: |s, v| s.post.vignetting.falloff = float(v),
};
