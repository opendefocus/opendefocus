//! Parameter definitions of the onion rings of the generated bokeh.
use super::{ParamDef, ParamKind, float, int};

/// Number of onion rings.
pub(super) const COUNT: ParamDef = ParamDef {
    name: "bokehRingsCount",
    label: "Onion Rings Count",
    hint: "Number of onion rings from the centre of the bokeh to its rim",
    kind: ParamKind::Int {
        min: 1,
        max: 50,
        default: 10,
    },
    group: "bokeh",
    apply: |s, v| s.bokeh.rings.count = int(v) as u32,
};

/// Strength of the onion rings.
pub(super) const INTENSITY: ParamDef = ParamDef {
    name: "bokehRingsIntensity",
    label: "Onion Rings Intensity",
    hint: "Strength of the onion rings, the fine rings that moulded lens elements leave in the bokeh. 0 turns them off",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 0.0,
    },
    group: "bokeh",
    apply: |s, v| s.bokeh.rings.intensity = float(v),
};
