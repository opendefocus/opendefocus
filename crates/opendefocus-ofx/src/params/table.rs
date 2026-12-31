//! The parameter table: one [`ParamDef`] row per plugin parameter, with its host definition and the
//! function that writes its value into the render settings. Row order is the display order.

use super::{
    AxialAberrationType, CAMERA_TOGGLE, CameraData, DIRECT_MATH, FilterMode, LENS_PRESET_PARAM,
    Math, ParamDef, ParamKind, Quality, WorldUnit, boolean, camera_mut, choice, color, float, int,
};

mod axial_aberration;
/// Rows of the barndoors group.
mod barndoors;
/// Rows of the range of the catseye.
mod catseye;
mod coma;
mod field_curvature;
mod focus_tilt;
mod highlight_boost;
mod input_encoding;
/// Rows of the iris group.
mod iris;
/// Rows of the depths of the layers.
mod layers;
mod lens_dirt;
mod lens_preset;
mod onion_rings;
mod shimmer;
/// Rows that choose what the output shows.
mod view;
mod vignetting;
/// Rows of the water drops group.
mod water_drops;
/// Rows of the wet lens group.
mod wet_lens;

pub use input_encoding::INPUT_ENCODING_PARAM;
pub use layers::LAYER_PARAMS;

/// Name of the choice between 2D and Depth. `OpenDefocusLayered` hides it and is always in Depth mode.
pub const DEFOCUS_MODE_PARAM: &str = "defocusMode";

/// Parameters of both plugins, in display order.
///
/// Defaults must equal the matching fields of `Settings::default()`.
pub const PARAMS: &[ParamDef] = &[
    view::VIEW,
    view::SIDE,
    ParamDef {
        name: DEFOCUS_MODE_PARAM,
        label: "Defocus Mode",
        hint: "2D convolution or convolution by depth. With nothing connected to Depth, the whole image gets Size",
        kind: ParamKind::Choice {
            options: &["2D", "Depth"],
            default: 0,
        },
        group: "defocus",
        apply: |s, v| s.defocus.defocus_mode = choice(v),
    },
    ParamDef {
        name: "size",
        label: "Size",
        hint: "Base circle of confusion size",
        kind: ParamKind::Double {
            min: 0.0,
            max: 1000.0,
            default: 5.0,
        },
        group: "defocus",
        apply: |s, v| s.defocus.circle_of_confusion.size = float(v),
    },
    ParamDef {
        name: "maxSize",
        label: "Max Size",
        hint: "Maximum circle of confusion size",
        kind: ParamKind::Double {
            min: 0.0,
            max: 1000.0,
            default: 10.0,
        },
        group: "defocus",
        apply: |s, v| s.defocus.circle_of_confusion.max_size = float(v),
    },
    ParamDef {
        name: "focalPlane",
        label: "Focal Plane",
        hint: "Depth value that stays in focus. A positive focus distance is required when the camera is used (Use Camera or a connected Camera input)",
        kind: ParamKind::Double {
            min: -1000000.0,
            max: 1000000.0,
            default: 0.0,
        },
        group: "defocus",
        apply: |s, v| s.defocus.circle_of_confusion.focal_plane = float(v),
    },
    ParamDef {
        name: "quality",
        label: "Quality",
        hint: "Unified: renders occlusion edges and focus transitions exactly and the rest at half size; within a fraction of a percent of Accurate. Accurate: exact everywhere, several times slower",
        kind: ParamKind::Choice {
            options: &["Unified", "Accurate"],
            default: Quality::Unified as i32,
        },
        group: "defocus",
        // The CLI renders with farm quality (gui = false) and sets both fields when given
        // --quality. The renderer reads `quality` only when gui is true, so set both.
        apply: |s, v| {
            s.render.quality = choice(v);
            s.render.farm_quality = choice(v);
        },
    },
    ParamDef {
        name: "math",
        label: "Math",
        hint: "How the depth input is read. Real: distance from the camera. 1/Z: Nuke and RenderMan depth. Direct: the value is the defocus size in pixels",
        kind: ParamKind::Choice {
            options: &["Real", "1/Z", "Direct"],
            default: Math::OneDividedByZ as i32,
        },
        group: "defocus",
        apply: |s, v| {
            // Index 2 is Direct, which has no `Math` variant: it is a separate settings flag.
            let index = choice(v);
            s.defocus.use_direct_math = index == DIRECT_MATH;
            if index != DIRECT_MATH {
                s.defocus.circle_of_confusion.math = index;
            }
        },
    },
    ParamDef {
        name: "protect",
        label: "Protect",
        hint: "Width of the in-focus band around the focal plane",
        kind: ParamKind::Double {
            min: 0.0,
            max: 1000.0,
            default: 0.0,
        },
        group: "defocus",
        apply: |s, v| s.defocus.circle_of_confusion.protect = float(v),
    },
    ParamDef {
        name: "sizeMultiplier",
        label: "Size Multiplier",
        hint: "Scales the final defocus size",
        kind: ParamKind::Double {
            min: 0.0,
            max: 10.0,
            default: 1.0,
        },
        group: "defocus",
        apply: |s, v| s.defocus.size_multiplier = float(v),
    },
    input_encoding::ENCODING,
    highlight_boost::ENABLE,
    highlight_boost::AMOUNT,
    highlight_boost::THRESHOLD,
    highlight_boost::MAXIMUM,
    highlight_boost::ADAPT,
    // Camera group. The toggle must stay the first row: camera rows only write into the
    // camera data the toggle creates, so they must be applied after it.
    ParamDef {
        name: CAMERA_TOGGLE,
        label: "Use Camera",
        hint: "Compute the circle of confusion from the camera values below",
        kind: ParamKind::Bool { default: false },
        group: "camera",
        apply: |s, v| {
            let data = &mut s.defocus.circle_of_confusion.camera_data;
            if boolean(v) {
                data.get_or_insert_with(CameraData::default);
            } else {
                *data = None;
            }
        },
    },
    ParamDef {
        name: "focalLength",
        label: "Focal Length",
        hint: "Lens focal length in millimetres",
        kind: ParamKind::Double {
            min: 1.0,
            max: 10000.0,
            default: 50.0,
        },
        group: "camera",
        apply: |s, v| {
            if let Some(camera) = camera_mut(s) {
                camera.focal_length = float(v);
            }
        },
    },
    ParamDef {
        name: "cameraMaxSize",
        label: "Camera Max Size",
        hint: "Maximum defocus size in pixels when the camera drives the defocus",
        kind: ParamKind::Double {
            min: 0.0,
            max: 10000.0,
            default: 10.0,
        },
        group: "camera",
        apply: |s, v| s.defocus.camera_max_size = float(v),
    },
    ParamDef {
        name: "fStop",
        label: "F-Stop",
        hint: "Lens aperture; lower values give a larger defocus",
        kind: ParamKind::Double {
            min: 0.1,
            max: 128.0,
            default: 16.0,
        },
        group: "camera",
        apply: |s, v| {
            if let Some(camera) = camera_mut(s) {
                camera.f_stop = float(v);
            }
        },
    },
    ParamDef {
        name: "filmbackWidth",
        label: "Filmback Width",
        hint: "Sensor width in millimetres",
        kind: ParamKind::Double {
            min: 0.1,
            max: 1000.0,
            default: 24.576,
        },
        group: "camera",
        apply: |s, v| {
            if let Some(camera) = camera_mut(s) {
                camera.filmback.width = float(v);
            }
        },
    },
    ParamDef {
        name: "filmbackHeight",
        label: "Filmback Height",
        hint: "Sensor height in millimetres",
        kind: ParamKind::Double {
            min: 0.1,
            max: 1000.0,
            default: 18.672,
        },
        group: "camera",
        apply: |s, v| {
            if let Some(camera) = camera_mut(s) {
                camera.filmback.height = float(v);
            }
        },
    },
    ParamDef {
        name: "worldUnit",
        label: "World Unit",
        hint: "Unit of the scene distances, used for the focal plane and camera maths",
        kind: ParamKind::Choice {
            // Indexed by the raw `WorldUnit` value: Mm=0, Cm=1, Dm=2, M=3, In=4, Ft=5.
            options: &["mm", "cm", "dm", "m", "in", "ft"],
            default: WorldUnit::M as i32,
        },
        group: "camera",
        apply: |s, v| {
            if let Some(camera) = camera_mut(s) {
                camera.world_unit = choice(v);
            }
        },
    },
    lens_preset::PRESET,
    ParamDef {
        name: "inverseForeground",
        label: "Inverse Foreground",
        hint: "Turn the bokeh and invert the non-uniform effects in the foreground: catseye and barndoors cut from the other side, astigmatism stretches along the other axis",
        kind: ParamKind::Bool { default: true },
        group: "nonUniform",
        apply: |s, v| s.non_uniform.inverse_foreground = boolean(v),
    },
    ParamDef {
        name: "eclipsedBokeh",
        label: "Eclipsed Bokeh",
        hint: "Let blurred foreground objects cut into the bokeh of the background, as in a real lens. Needs depth",
        kind: ParamKind::Bool { default: false },
        group: "nonUniform",
        apply: |s, v| s.non_uniform.eclipsed_bokeh = boolean(v),
    },
    iris::ENABLE,
    iris::WIDE_OPEN,
    iris::ROTATION,
    ParamDef {
        name: "bokehFilterType",
        label: "Filter Type",
        hint: "Simple uses the fast built-in filter and ignores the other Bokeh settings. Disc and Blade generate the bokeh shape: round or polygon blades. Image uses the Bokeh input as the shape; crop it to the bounds of the bokeh",
        kind: ParamKind::Choice {
            // Index 0 is Simple (FilterMode::Simple), indices 1 and 2 are the bokeh
            // creator's Disc (0) and Blade (1) filter types, and index 3 is the Bokeh clip
            // (FilterMode::Image). New options go last so saved projects keep their choice.
            options: &["Simple", "Disc", "Blade", "Image"],
            default: 0,
        },
        group: "bokeh",
        apply: |s, v| {
            let index = choice(v);
            s.render.filter.set_mode(match index {
                0 => FilterMode::Simple,
                3 => FilterMode::Image,
                _ => FilterMode::BokehCreator,
            });
            s.bokeh.filter_type = (index - 1).clamp(0, 1);
        },
    },
    ParamDef {
        name: "bokehRadius",
        label: "Radius",
        hint: "Radius of the bokeh shape within its kernel, where 1 fills it",
        kind: ParamKind::Double {
            min: 0.1,
            max: 1.0,
            default: 1.0,
        },
        group: "bokeh",
        apply: |s, v| s.bokeh.radius = float(v),
    },
    ParamDef {
        name: "bokehRingColor",
        label: "Ring Color",
        hint: "Brightness of the bokeh ring",
        kind: ParamKind::Double {
            min: 0.0,
            max: 10.0,
            default: 1.0,
        },
        group: "bokeh",
        apply: |s, v| s.bokeh.ring_color = float(v),
    },
    ParamDef {
        name: "bokehInnerColor",
        label: "Inner Color",
        hint: "Brightness of the bokeh interior",
        kind: ParamKind::Double {
            min: 0.0,
            max: 10.0,
            default: 0.4,
        },
        group: "bokeh",
        apply: |s, v| s.bokeh.inner_color = float(v),
    },
    ParamDef {
        name: "bokehRingSize",
        label: "Ring Size",
        hint: "Width of the bokeh ring",
        kind: ParamKind::Double {
            min: 0.0,
            max: 1.0,
            default: 0.1,
        },
        group: "bokeh",
        apply: |s, v| s.bokeh.ring_size = float(v),
    },
    ParamDef {
        name: "bokehOuterBlur",
        label: "Outer Blur",
        hint: "Softness of the outer bokeh edge",
        kind: ParamKind::Double {
            min: 0.0,
            max: 1.0,
            default: 0.1,
        },
        group: "bokeh",
        apply: |s, v| s.bokeh.outer_blur = float(v),
    },
    ParamDef {
        name: "bokehInnerBlur",
        label: "Inner Blur",
        hint: "Softness of the inner bokeh edge",
        kind: ParamKind::Double {
            min: 0.0,
            max: 1.0,
            default: 0.05,
        },
        group: "bokeh",
        apply: |s, v| s.bokeh.inner_blur = float(v),
    },
    ParamDef {
        name: "bokehBlades",
        label: "Blades",
        hint: "Number of aperture blades for the Blade filter type",
        kind: ParamKind::Int {
            min: 3,
            max: 64,
            default: 5,
        },
        group: "bokeh",
        apply: |s, v| s.bokeh.blades = int(v) as u32,
    },
    ParamDef {
        name: "bokehAngle",
        label: "Angle",
        hint: "Rotation of the bokeh shape",
        kind: ParamKind::Double {
            min: -360.0,
            max: 360.0,
            default: 0.0,
        },
        group: "bokeh",
        apply: |s, v| s.bokeh.angle = float(v),
    },
    ParamDef {
        name: "bokehCurvature",
        label: "Curvature",
        hint: "How round the blade edges are",
        kind: ParamKind::Double {
            min: 0.0,
            max: 1.0,
            default: 0.5,
        },
        group: "bokeh",
        apply: |s, v| s.bokeh.curvature = float(v),
    },
    ParamDef {
        name: "bokehAspectRatio",
        label: "Aspect Ratio",
        hint: "Squeeze of the bokeh shape",
        kind: ParamKind::Double {
            // The renderer accepts 0 (BokehCreator filter), so the hard range includes it.
            min: 0.0,
            max: 2.0,
            default: 1.0,
        },
        group: "bokeh",
        apply: |s, v| s.bokeh.aspect_ratio = float(v),
    },
    ParamDef {
        name: "bokehNoiseSize",
        label: "Noise Size",
        hint: "Scale of the bokeh shape noise",
        kind: ParamKind::Double {
            min: 0.0,
            max: 10.0,
            default: 0.1,
        },
        group: "bokeh",
        apply: |s, v| s.bokeh.noise.size = float(v),
    },
    ParamDef {
        name: "bokehNoiseIntensity",
        label: "Noise Intensity",
        hint: "Strength of the bokeh shape noise",
        kind: ParamKind::Double {
            min: 0.0,
            max: 1.0,
            default: 0.25,
        },
        group: "bokeh",
        apply: |s, v| s.bokeh.noise.intensity = float(v),
    },
    ParamDef {
        name: "bokehNoiseOctaves",
        label: "Noise Octaves",
        hint: "Detail levels of the bokeh shape noise",
        kind: ParamKind::Int {
            min: 1,
            max: 16,
            default: 7,
        },
        group: "bokeh",
        apply: |s, v| s.bokeh.noise.octaves = int(v) as u32,
    },
    ParamDef {
        name: "bokehNoiseSeed",
        label: "Noise Seed",
        hint: "Seed of the bokeh shape noise",
        kind: ParamKind::Int {
            min: 0,
            max: 1000000,
            default: 0,
        },
        group: "bokeh",
        apply: |s, v| s.bokeh.noise.seed = int(v) as u32,
    },
    onion_rings::COUNT,
    onion_rings::INTENSITY,
    ParamDef {
        name: "catseyeEnable",
        label: "Enable",
        hint: "Cut the bokeh shape by the distance to the lens centre",
        kind: ParamKind::Bool { default: false },
        group: "catseye",
        apply: |s, v| s.non_uniform.catseye.enable = boolean(v),
    },
    ParamDef {
        name: "catseyeAmount",
        label: "Amount",
        hint: "Strength of the catseye effect",
        kind: ParamKind::Double {
            min: -2.0,
            max: 2.0,
            default: 0.5,
        },
        group: "catseye",
        apply: |s, v| s.non_uniform.catseye.amount = float(v),
    },
    ParamDef {
        name: "catseyeGamma",
        label: "Gamma",
        hint: "How the catseye grows towards the edge. Above 1 it starts closer to the centre, below 1 it stays near the edge",
        kind: ParamKind::Double {
            min: 0.01,
            max: 10.0,
            default: 1.0,
        },
        group: "catseye",
        apply: |s, v| s.non_uniform.catseye.gamma = float(v),
    },
    ParamDef {
        name: "catseyeSoftness",
        label: "Softness",
        hint: "Softness of the catseye edges",
        kind: ParamKind::Double {
            min: 0.0,
            max: 1.0,
            default: 0.2,
        },
        group: "catseye",
        apply: |s, v| s.non_uniform.catseye.softness = float(v),
    },
    ParamDef {
        name: "catseyeInverse",
        label: "Inverse",
        hint: "Invert the catseye effect",
        kind: ParamKind::Bool { default: false },
        group: "catseye",
        apply: |s, v| s.non_uniform.catseye.inverse = boolean(v),
    },
    catseye::START,
    catseye::END,
    axial_aberration::ENABLE,
    axial_aberration::AMOUNT,
    axial_aberration::COLORS,
    axial_aberration::FRONT_COLOR,
    axial_aberration::BACK_COLOR,
    ParamDef {
        name: "sphericalAberrationEnable",
        label: "Enable",
        hint: "Brighter rims behind the focus plane, brighter cores in front of it",
        kind: ParamKind::Bool { default: false },
        group: "sphericalAberration",
        apply: |s, v| s.non_uniform.spherical_aberration.enable = boolean(v),
    },
    ParamDef {
        name: "sphericalAberrationAmount",
        label: "Amount",
        hint: "Strength of the spherical aberration; negative values swap the sides of focus",
        kind: ParamKind::Double {
            min: -1.0,
            max: 1.0,
            default: 0.5,
        },
        group: "sphericalAberration",
        apply: |s, v| s.non_uniform.spherical_aberration.amount = float(v),
    },
    coma::ENABLE,
    coma::AMOUNT,
    shimmer::ENABLE,
    shimmer::AMOUNT,
    shimmer::COLOR,
    shimmer::RAINBOW,
    shimmer::SOFTNESS,
    shimmer::SCALE,
    shimmer::ANGLE,
    shimmer::SEED,
    lens_dirt::ENABLE,
    lens_dirt::AMOUNT,
    lens_dirt::SIZE,
    lens_dirt::SHIFT,
    field_curvature::ENABLE,
    field_curvature::AMOUNT,
    focus_tilt::ENABLE,
    focus_tilt::AMOUNT,
    focus_tilt::ANGLE,
    ParamDef {
        name: "astigmatismEnable",
        label: "Enable",
        hint: "Stretch the bokeh shape towards the image edges",
        kind: ParamKind::Bool { default: false },
        group: "astigmatism",
        apply: |s, v| s.non_uniform.astigmatism.enable = boolean(v),
    },
    ParamDef {
        name: "astigmatismAmount",
        label: "Amount",
        hint: "Strength of the astigmatism",
        kind: ParamKind::Double {
            min: -10.0,
            max: 10.0,
            default: 0.5,
        },
        group: "astigmatism",
        apply: |s, v| s.non_uniform.astigmatism.amount = float(v),
    },
    ParamDef {
        name: "astigmatismGamma",
        label: "Gamma",
        hint: "How the astigmatism grows towards the edge. Above 1 it starts closer to the centre, below 1 it stays near the edge",
        kind: ParamKind::Double {
            min: 0.01,
            max: 10.0,
            default: 1.0,
        },
        group: "astigmatism",
        apply: |s, v| s.non_uniform.astigmatism.gamma = float(v),
    },
    barndoors::ENABLE,
    barndoors::AMOUNT,
    barndoors::GAMMA,
    barndoors::INVERSE,
    barndoors::TOP,
    barndoors::BOTTOM,
    barndoors::LEFT,
    barndoors::RIGHT,
    water_drops::ENABLE,
    water_drops::AMOUNT,
    water_drops::SIZE,
    water_drops::FINE_DROPS,
    water_drops::IRREGULARITY,
    water_drops::RUNNING,
    water_drops::SPEED,
    water_drops::ANGLE,
    water_drops::REFRACTION,
    water_drops::DISPERSION,
    water_drops::EDGES,
    water_drops::AUTO_BLUR,
    water_drops::DISTANCE,
    water_drops::BLUR,
    water_drops::BRIGHTNESS,
    water_drops::SEED,
    water_drops::MAP,
    wet_lens::ENABLE,
    wet_lens::THRESHOLD,
    wet_lens::AMOUNT,
    wet_lens::FLARES,
    wet_lens::FLARE_SIZE,
    wet_lens::VARIATION,
    wet_lens::DETAIL,
    wet_lens::PLANES,
    wet_lens::PLANE_COUNT,
    wet_lens::PLANE_SIZE,
    wet_lens::STREAKS,
    wet_lens::DROPS,
    wet_lens::DROP_SIZE,
    wet_lens::SPEED,
    wet_lens::SEED,
    ParamDef {
        name: "lateralChromaticAberrationEnable",
        label: "Enable",
        hint: "Magnify red and blue differently about the lens centre, so colour fringes grow towards the frame edge",
        kind: ParamKind::Bool { default: false },
        group: "lateralChromaticAberration",
        apply: |s, v| s.post.lateral_chromatic_aberration.enable = boolean(v),
    },
    ParamDef {
        name: "lateralChromaticAberrationAmount",
        label: "Amount",
        hint: "Red-blue separation at the frame corner as a share of the frame diagonal; negative swaps the sides",
        kind: ParamKind::Double {
            min: -0.05,
            max: 0.05,
            default: 0.002,
        },
        group: "lateralChromaticAberration",
        apply: |s, v| s.post.lateral_chromatic_aberration.amount = float(v),
    },
    ParamDef {
        name: "lateralChromaticAberrationGamma",
        label: "Gamma",
        hint: "Growth of the shift with the distance from the lens centre; 1 is linear",
        kind: ParamKind::Double {
            min: 0.01,
            max: 4.0,
            default: 1.0,
        },
        group: "lateralChromaticAberration",
        apply: |s, v| s.post.lateral_chromatic_aberration.gamma = float(v),
    },
    ParamDef {
        name: "diffusionEnable",
        label: "Enable",
        hint: "Scatter a share of all light into a wide soft halo",
        kind: ParamKind::Bool { default: false },
        group: "diffusion",
        apply: |s, v| s.post.diffusion.enable = boolean(v),
    },
    ParamDef {
        name: "diffusionAmount",
        label: "Amount",
        hint: "Share of the light that scatters into the halo",
        kind: ParamKind::Double {
            min: 0.0,
            max: 1.0,
            default: 0.2,
        },
        group: "diffusion",
        apply: |s, v| s.post.diffusion.amount = float(v),
    },
    ParamDef {
        name: "diffusionSize",
        label: "Size",
        hint: "Halo radius as a share of the frame width",
        kind: ParamKind::Double {
            min: 0.0,
            max: 1.0,
            default: 0.02,
        },
        group: "diffusion",
        apply: |s, v| s.post.diffusion.size = float(v),
    },
    ParamDef {
        name: "bloomEnable",
        label: "Enable",
        hint: "Scatter a share of the light above the threshold into a wide halo",
        kind: ParamKind::Bool { default: false },
        group: "bloom",
        apply: |s, v| s.post.bloom.enable = boolean(v),
    },
    ParamDef {
        name: "bloomAmount",
        label: "Amount",
        hint: "Share of the light above the threshold that scatters into the halo",
        kind: ParamKind::Double {
            min: 0.0,
            max: 1.0,
            default: 0.1,
        },
        group: "bloom",
        apply: |s, v| s.post.bloom.amount = float(v),
    },
    ParamDef {
        name: "bloomSize",
        label: "Size",
        hint: "Halo radius as a share of the frame width",
        kind: ParamKind::Double {
            min: 0.0,
            max: 1.0,
            default: 0.05,
        },
        group: "bloom",
        apply: |s, v| s.post.bloom.size = float(v),
    },
    ParamDef {
        name: "bloomThreshold",
        label: "Threshold",
        hint: "Luminance above which light scatters, in linear scene units",
        kind: ParamKind::Double {
            min: 0.0,
            max: 1000.0,
            default: 1.0,
        },
        group: "bloom",
        apply: |s, v| s.post.bloom.threshold = float(v),
    },
    vignetting::ENABLE,
    vignetting::AMOUNT,
    vignetting::START,
    vignetting::FALLOFF,
];
