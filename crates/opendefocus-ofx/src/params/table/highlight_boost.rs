//! The rows of the highlight boost group in the parameter table.
use super::{ParamDef, ParamKind, boolean, float};

/// Switches the boost.
pub(super) const ENABLE: ParamDef = ParamDef {
    name: "highlightBoostEnable",
    label: "Enable",
    hint: "Lift bright and clipped lights before the blur, so that they make bright bokeh",
    kind: ParamKind::Bool { default: false },
    group: "highlightBoost",
    apply: |s, v| s.defocus.highlight_boost.enable = boolean(v),
};

/// Strength of the boost.
pub(super) const AMOUNT: ParamDef = ParamDef {
    name: "highlightBoostAmount",
    label: "Amount",
    hint: "How much brighter the highlights get: 1 doubles them, 10 makes them eleven times as bright",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1000.0,
        default: 10.0,
    },
    group: "highlightBoost",
    apply: |s, v| s.defocus.highlight_boost.amount = float(v),
};

/// Value above which the boost starts.
pub(super) const THRESHOLD: ParamDef = ParamDef {
    name: "highlightBoostThreshold",
    label: "Threshold",
    hint: "Brightness above which the boost starts",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1000.0,
        default: 0.8,
    },
    group: "highlightBoost",
    apply: |s, v| s.defocus.highlight_boost.threshold = float(v),
};

/// Value the boost never passes.
pub(super) const MAXIMUM: ParamDef = ParamDef {
    name: "highlightBoostMaximum",
    label: "Maximum",
    hint: "The boost never makes a pixel brighter than this, and leaves brighter pixels alone",
    kind: ParamKind::Double {
        min: 0.0,
        max: 100000.0,
        default: 20.0,
    },
    group: "highlightBoost",
    apply: |s, v| s.defocus.highlight_boost.maximum = float(v),
};

/// How far the boost gives way on large bright areas.
pub(super) const ADAPT: ParamDef = ParamDef {
    name: "highlightBoostAdapt",
    label: "Adapt",
    hint: "How far the boost gives way where bright areas fill the blur, so that a window or the sky does not turn solid white; at 0 every highlight gets the full boost",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
    group: "highlightBoost",
    apply: |s, v| s.defocus.highlight_boost.adapt = float(v),
};
