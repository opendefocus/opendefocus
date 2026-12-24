//! The rows of the wet lens group in the parameter table.
use super::{ParamDef, ParamKind, boolean, float, int};

/// Switches the effect.
pub(super) const ENABLE: ParamDef = ParamDef {
    name: "wetLensEnable",
    label: "Enable",
    hint: "Put water on the front glass of the lens, far out of focus. Lights flare through it and make large, soft shapes light up",
    kind: ParamKind::Bool { default: false },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.enable = boolean(v),
};

/// Luminance above which light counts.
pub(super) const THRESHOLD: ParamDef = ParamDef {
    name: "wetLensThreshold",
    label: "Threshold",
    hint: "Only light brighter than this flares and lights up planes. Raise it to keep dim lights calm",
    kind: ParamKind::Double {
        min: 0.0,
        max: 100000.0,
        default: 1.0,
    },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.threshold = float(v),
};

/// Light in the flares.
pub(super) const FLARES: ParamDef = ParamDef {
    name: "wetLensFlares",
    label: "Flares",
    hint: "How much of each light the water bends into a flare: see-through veils, folds and rays, which stay where the water is",
    kind: ParamKind::Double {
        min: 0.0,
        max: 100000.0,
        default: 0.5,
    },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.flares = float(v),
};

/// Reach of the flares.
pub(super) const FLARE_SIZE: ParamDef = ParamDef {
    name: "wetLensFlareSize",
    label: "Flare size",
    hint: "How far the flares reach from their light, as a share of the frame height",
    kind: ParamKind::Double {
        min: 0.0,
        max: 2.0,
        default: 0.4,
    },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.flare_size = float(v),
};

/// Difference between the flares.
pub(super) const VARIATION: ParamDef = ParamDef {
    name: "wetLensVariation",
    label: "Variation",
    hint: "How much of the wet glass comes into view over the frame. 0 is a very long lens: all lights flare alike, and a flare keeps its shape while its light moves. 2 and more is a wide lens: every light flares in its own way, and its flare changes as it passes other drops",
    kind: ParamKind::Double {
        min: 0.0,
        max: 4.0,
        default: 2.0,
    },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.variation = float(v),
};

/// Water on the glass.
pub(super) const AMOUNT: ParamDef = ParamDef {
    name: "wetLensAmount",
    label: "Amount",
    hint: "How much water that flares lies on the glass. With little water most lights stay clean and a few flare, at 1 all of them do",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 0.35,
    },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.amount = float(v),
};

/// Fineness of the flares.
pub(super) const DETAIL: ParamDef = ParamDef {
    name: "wetLensDetail",
    label: "Detail",
    hint: "How fine the flares are. 0 gives broad, smooth veils with a crisp edge, 1 many folds and rays",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 0.3,
    },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.detail = float(v),
};

/// Light in the planes.
pub(super) const PLANES: ParamDef = ParamDef {
    name: "wetLensPlanes",
    label: "Planes",
    hint: "How much light the planes catch: large see-through shapes that stay in place and light up when a light comes near",
    kind: ParamKind::Double {
        min: 0.0,
        max: 100000.0,
        default: 0.5,
    },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.planes = float(v),
};

/// Number of planes.
pub(super) const PLANE_COUNT: ParamDef = ParamDef {
    name: "wetLensPlaneCount",
    label: "Plane count",
    hint: "How many planes there are",
    kind: ParamKind::Int {
        min: 0,
        max: 8,
        default: 4,
    },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.plane_count = int(v) as u32,
};

/// Size of the planes.
pub(super) const PLANE_SIZE: ParamDef = ParamDef {
    name: "wetLensPlaneSize",
    label: "Plane size",
    hint: "Radius of the planes as a share of the frame height",
    kind: ParamKind::Double {
        min: 0.0,
        max: 2.0,
        default: 0.33,
    },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.plane_size = float(v),
};

/// Streaks in the planes.
pub(super) const STREAKS: ParamDef = ParamDef {
    name: "wetLensStreaks",
    label: "Streaks",
    hint: "Contrast of the fine streaks in the planes. 0 is smooth, 0.1 is calm, and from 0.25 they look like wrinkled film",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 0.15,
    },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.streaks = float(v),
};

/// Number of soft drops.
pub(super) const DROPS: ParamDef = ParamDef {
    name: "wetLensDrops",
    label: "Soft drops",
    hint: "How many soft, milky drops there are. Use them in daylight, where no light is strong enough to flare",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 0.0,
    },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.drops = float(v),
};

/// Size of the soft drops.
pub(super) const DROP_SIZE: ParamDef = ParamDef {
    name: "wetLensDropSize",
    label: "Drop size",
    hint: "Radius of the soft drops as a share of the frame height",
    kind: ParamKind::Double {
        min: 0.0,
        max: 0.25,
        default: 0.039,
    },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.drop_size = float(v),
};

/// Speed of the water.
pub(super) const SPEED: ParamDef = ParamDef {
    name: "wetLensSpeed",
    label: "Speed",
    hint: "How fast the water creeps down the glass, which slowly changes the flares. 1 looks real: drops mostly stay where they are. 0 stops it",
    kind: ParamKind::Double {
        min: 0.0,
        max: 100.0,
        default: 1.0,
    },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.speed = float(v),
};

/// Selects the random water.
pub(super) const SEED: ParamDef = ParamDef {
    name: "wetLensSeed",
    label: "Seed",
    hint: "Choose other water",
    kind: ParamKind::Int {
        min: 0,
        max: 100000,
        default: 0,
    },
    group: "wetLens",
    apply: |s, v| s.post.wet_lens.seed = int(v) as u32,
};
