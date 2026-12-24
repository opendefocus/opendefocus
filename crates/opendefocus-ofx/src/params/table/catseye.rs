//! The rows of the parameter table that set where the catseye starts and where it is full.
use super::{ParamDef, ParamKind, float};

/// Distance at which the catseye starts.
pub(super) const START: ParamDef = ParamDef {
    name: "catseyeStart",
    label: "Start",
    hint: "Distance from the lens centre up to which the bokeh stays whole: 0 is the centre, 1 the corners",
    kind: ParamKind::Double {
        min: 0.0,
        max: 2.0,
        default: 0.0,
    },
    group: "catseye",
    apply: |s, v| s.non_uniform.catseye.start = float(v),
};

/// Distance at which the catseye is full.
pub(super) const END: ParamDef = ParamDef {
    name: "catseyeEnd",
    label: "End",
    hint: "Distance from the lens centre from which the catseye has its full strength. At or below Start it begins at once",
    kind: ParamKind::Double {
        min: 0.0,
        max: 2.0,
        default: 0.0,
    },
    group: "catseye",
    apply: |s, v| s.non_uniform.catseye.end = float(v),
};
