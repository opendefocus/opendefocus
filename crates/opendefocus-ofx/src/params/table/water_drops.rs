//! The rows of the water drops group in the parameter table.
use super::{ParamDef, ParamKind, boolean, choice, float, int};

/// Switches the effect.
pub(super) const ENABLE: ParamDef = ParamDef {
    name: "waterDropsEnable",
    label: "Enable",
    hint: "Put water drops on glass in front of the lens. Each shows a small, bent view of the picture behind it",
    kind: ParamKind::Bool { default: false },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.enable = boolean(v),
};

/// Number of drops.
pub(super) const AMOUNT: ParamDef = ParamDef {
    name: "waterDropsAmount",
    label: "Amount",
    hint: "How many drops lie on the glass, from none to as many as fit",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 0.4,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.amount = float(v),
};

/// Size of the drops.
pub(super) const SIZE: ParamDef = ParamDef {
    name: "waterDropsSize",
    label: "Size",
    hint: "Radius of the largest drops as a share of the frame width. Most drops are much smaller",
    kind: ParamKind::Double {
        min: 0.0,
        max: 0.25,
        default: 0.015,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.size = float(v),
};

/// Number of fine drops.
pub(super) const FINE_DROPS: ParamDef = ParamDef {
    name: "waterDropsFineDrops",
    label: "Fine drops",
    hint: "How many small drops there are between the large ones",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 0.5,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.fine_drops = float(v),
};

/// Shape of the drops.
pub(super) const IRREGULARITY: ParamDef = ParamDef {
    name: "waterDropsIrregularity",
    label: "Irregularity",
    hint: "How far the outlines of the drops stray from round. 0 gives round beads",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 0.5,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.irregularity = float(v),
};

/// Number of running drops.
pub(super) const RUNNING: ParamDef = ParamDef {
    name: "waterDropsRunning",
    label: "Running drops",
    hint: "How many drops run down the glass. They stop and go, wipe the drops in their way and leave a trail of small beads",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 0.3,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.running = float(v),
};

/// Speed of the drops.
pub(super) const SPEED: ParamDef = ParamDef {
    name: "waterDropsSpeed",
    label: "Speed",
    hint: "How fast the drops run, land and dry up. 1 looks real at 24 frames per second; 0 stops all movement",
    kind: ParamKind::Double {
        min: 0.0,
        max: 100.0,
        default: 1.0,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.speed = float(v),
};

/// Direction of the drops.
pub(super) const ANGLE: ParamDef = ParamDef {
    name: "waterDropsAngle",
    label: "Direction",
    hint: "Direction in which the drops run, in degrees. 0 is straight down, positive values to the left. Use it for a tilted camera, or for wind",
    kind: ParamKind::Double {
        min: -180.0,
        max: 180.0,
        default: 0.0,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.angle = float(v),
};

/// Bend of the view.
pub(super) const REFRACTION: ParamDef = ParamDef {
    name: "waterDropsRefraction",
    label: "Refraction",
    hint: "How strongly the drops bend the view. Higher values make their edges look farther away in the picture, so that drops catch lights at a greater distance",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 0.35,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.refraction = float(v),
};

/// Spread of the colours.
pub(super) const DISPERSION: ParamDef = ParamDef {
    name: "waterDropsDispersion",
    label: "Color fringes",
    hint: "How far the drops spread the colors of a light, like a prism. Real water has about 0.02; higher values give clearer rainbows",
    kind: ParamKind::Double {
        min: 0.0,
        max: 0.25,
        default: 0.08,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.dispersion = float(v),
};

/// Darkness of the edges.
pub(super) const EDGES: ParamDef = ParamDef {
    name: "waterDropsEdges",
    label: "Dark edges",
    hint: "How dark the rims of the drops are. At 1 only a faint reflection is left, as in real drops",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1.0,
        default: 0.4,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.edges = float(v),
};

/// Whether the blur of the drops follows the focus.
pub(super) const AUTO_BLUR: ParamDef = ParamDef {
    name: "waterDropsAutoBlur",
    label: "Automatic Blur",
    hint: "Blur the drops as the focus would blur glass in front of the lens, so they follow a focus pull by themselves. Turn it off to set Blur by hand",
    kind: ParamKind::Bool { default: true },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.auto_blur = boolean(v),
};

/// Distance of the glass from the camera.
pub(super) const DISTANCE: ParamDef = ParamDef {
    name: "waterDropsDistance",
    label: "Distance",
    hint: "How far the wet glass is from the camera, in the same units as your depth. Used with depth: the drops are sharp when the focal plane is this close",
    kind: ParamKind::Double {
        min: 0.001,
        max: 100000.0,
        default: 0.1,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.distance = float(v),
};

/// Focus on the glass, set by hand.
pub(super) const BLUR: ParamDef = ParamDef {
    name: "waterDropsBlur",
    label: "Blur",
    hint: "With Automatic Blur off, how far the drops are out of focus: the radius of their blur in pixels, like Size on the Defocus tab. At 0 the drops are sharp; at high values lights in them become discs in the shape of the bokeh",
    kind: ParamKind::Double {
        min: 0.0,
        max: 1000.0,
        default: 0.0,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.blur = float(v),
};

/// Gain on the light in the drops.
pub(super) const BRIGHTNESS: ParamDef = ParamDef {
    name: "waterDropsBrightness",
    label: "Brightness",
    hint: "Gain on the light in the drops. 1 is real; raise it where the footage clips the lights and the discs stay too faint",
    kind: ParamKind::Double {
        min: 0.0,
        max: 100000.0,
        default: 1.0,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.brightness = float(v),
};

/// Selects the random drops.
pub(super) const SEED: ParamDef = ParamDef {
    name: "waterDropsSeed",
    label: "Seed",
    hint: "Choose other drops",
    kind: ParamKind::Int {
        min: 0,
        max: 100000,
        default: 0,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.seed = int(v) as u32,
};

/// Use of the map.
pub(super) const MAP: ParamDef = ParamDef {
    name: "waterDropsMap",
    label: "Map",
    hint: "What the image in the WaterMap input does. Where Drops Land: white has as many drops as set here, black has none. Own Drops: the image is the height of the water, with black as dry glass and white as high as Size, and replaces the random drops",
    kind: ParamKind::Choice {
        options: &["None", "Where Drops Land", "Own Drops"],
        default: 0,
    },
    group: "waterDrops",
    apply: |s, v| s.post.water_drops.map = choice(v),
};
