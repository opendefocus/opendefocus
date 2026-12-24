//! The rows of the lens dirt group in the parameter table.
use super::{ParamDef, ParamKind, boolean, float};

/// Switches the effect.
pub(super) const ENABLE: ParamDef = ParamDef {
    name: "lensDirtEnable",
    label: "Enable",
    hint: "Dust and scratches on the front of the lens inside the bokeh, from the image in the LensDirt input: white is clean, black blocks the light",
    kind: ParamKind::Bool { default: false },
    group: "lensDirt",
    apply: |s, v| s.non_uniform.lens_dirt.enable = boolean(v),
};

/// Strength of the dirt.
pub(super) const AMOUNT: ParamDef = ParamDef {
    name: "lensDirtAmount",
    label: "Amount",
    hint: "Strength of the dirt, from clean glass (0) to the image as it is (1)",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 1.0,
    },
    group: "lensDirt",
    apply: |s, v| s.non_uniform.lens_dirt.amount = float(v),
};

/// Part of the image in one disc.
pub(super) const SIZE: ParamDef = ParamDef {
    name: "lensDirtSize",
    label: "Size",
    hint: "Part of the image that one bokeh shows: smaller shows larger marks",
    kind: ParamKind::Double {
        min: 0.001,
        max: 100.0,
        default: 0.5,
    },
    group: "lensDirt",
    apply: |s, v| s.non_uniform.lens_dirt.size = float(v),
};

/// Movement of that part over the frame.
pub(super) const SHIFT: ParamDef = ParamDef {
    name: "lensDirtShift",
    label: "Shift",
    hint: "How far the marks move through the bokeh from the middle of the frame to a corner; 0 shows the same marks in every bokeh",
    kind: ParamKind::Double {
        min: -100.0,
        max: 100.0,
        default: 0.5,
    },
    group: "lensDirt",
    apply: |s, v| s.non_uniform.lens_dirt.shift = float(v),
};
