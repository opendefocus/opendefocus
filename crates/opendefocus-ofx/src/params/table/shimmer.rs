//! The rows of the shimmer group in the parameter table.
use super::{ParamDef, ParamKind, boolean, float, int};

/// Switches the effect.
pub(super) const ENABLE: ParamDef = ParamDef {
    name: "shimmerEnable",
    label: "Enable",
    hint: "Streaks, glow and fine grain of uneven glass inside the bokeh, different in every disc",
    kind: ParamKind::Bool { default: false },
    group: "shimmer",
    apply: |s, v| s.non_uniform.shimmer.enable = boolean(v),
};

/// Strength of the pattern.
pub(super) const AMOUNT: ParamDef = ParamDef {
    name: "shimmerAmount",
    label: "Amount",
    hint: "Strength of the pattern",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 0.5,
    },
    group: "shimmer",
    apply: |s, v| s.non_uniform.shimmer.amount = float(v),
};

/// Size of the pattern.
pub(super) const SCALE: ParamDef = ParamDef {
    name: "shimmerScale",
    label: "Scale",
    hint: "Size of the pattern as a share of the frame width: smaller is finer",
    kind: ParamKind::Double {
        min: 0.01,
        max: 10.0,
        default: 0.5,
    },
    group: "shimmer",
    apply: |s, v| s.non_uniform.shimmer.scale = float(v),
};

/// Direction of the streaks.
pub(super) const ANGLE: ParamDef = ParamDef {
    name: "shimmerAngle",
    label: "Angle",
    hint: "Direction of the streaks in degrees",
    kind: ParamKind::Double {
        min: -360.0,
        max: 360.0,
        default: 25.0,
    },
    group: "shimmer",
    apply: |s, v| s.non_uniform.shimmer.angle = float(v),
};

/// Choice of the pattern.
pub(super) const SEED: ParamDef = ParamDef {
    name: "shimmerSeed",
    label: "Seed",
    hint: "Picks another part of the pattern",
    kind: ParamKind::Int {
        min: 0,
        max: 1000000,
        default: 0,
    },
    group: "shimmer",
    apply: |s, v| s.non_uniform.shimmer.seed = int(v) as u32,
};
