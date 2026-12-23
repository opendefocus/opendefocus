//! Parameters of coma, the lopsided bokeh towards the image corners.
use super::{ParamDef, ParamKind, boolean, float};

/// Turns the effect on.
pub(super) const ENABLE: ParamDef = ParamDef {
    name: "comaEnable",
    label: "Enable",
    hint: "Make one side of the bokeh bright and narrow and the other dim and wide, more towards the image corners",
    kind: ParamKind::Bool { default: false },
    group: "coma",
    apply: |s, v| s.non_uniform.coma.enable = boolean(v),
};

/// Strength of the effect and side of the tail.
pub(super) const AMOUNT: ParamDef = ParamDef {
    name: "comaAmount",
    label: "Amount",
    hint: "Strength of the coma; the tail points away from the image centre, or towards it for negative values",
    kind: ParamKind::Double {
        min: -1.0,
        max: 1.0,
        default: 0.5,
    },
    group: "coma",
    apply: |s, v| s.non_uniform.coma.amount = float(v),
};
