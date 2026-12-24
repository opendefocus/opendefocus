//! The rows of the iris group in the parameter table.
use super::{ParamDef, ParamKind, boolean, float};

/// Switches the effect.
pub(super) const ENABLE: ParamDef = ParamDef {
    name: "irisEnable",
    label: "Enable",
    hint: "Let the f-stop change the shape of the bokeh too: round wide open, the blades of a Blade bokeh when stopped down, and less catseye. Needs the camera",
    kind: ParamKind::Bool { default: false },
    group: "iris",
    apply: |s, v| s.defocus.iris.enable = boolean(v),
};

/// Widest f-stop of the lens.
pub(super) const WIDE_OPEN: ParamDef = ParamDef {
    name: "irisWideOpen",
    label: "Wide Open",
    hint: "Widest f-stop of the lens, where the bokeh is round and the catseye full. The blades have their own shape one stop below it",
    kind: ParamKind::Double {
        min: 0.1,
        max: 64.0,
        default: 1.4,
    },
    group: "iris",
    apply: |s, v| s.defocus.iris.wide_open_f_stop = float(v),
};

/// Turn of the blades.
pub(super) const ROTATION: ParamDef = ParamDef {
    name: "irisRotation",
    label: "Rotation",
    hint: "Degrees that the blades turn with every stop",
    kind: ParamKind::Double {
        min: -360.0,
        max: 360.0,
        default: 5.0,
    },
    group: "iris",
    apply: |s, v| s.defocus.iris.rotation_per_stop = float(v),
};
