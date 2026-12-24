//! Settings of the post effects that act on the image the lens forms: water drops, lateral chromatic aberration,
//! diffusion, bloom and vignetting.
mod water_map;

pub use water_map::WaterMap;

/// Fraction of the light that diffusion moves into the halo by default.
const DEFAULT_DIFFUSION_AMOUNT: f32 = 0.2;
/// Halo radius of diffusion by default, as a share of the frame width.
const DEFAULT_DIFFUSION_SIZE: f32 = 0.02;
/// Fraction of the light above the threshold that bloom moves into the halo by default.
const DEFAULT_BLOOM_AMOUNT: f32 = 0.1;
/// Halo radius of bloom by default, as a share of the frame width.
const DEFAULT_BLOOM_SIZE: f32 = 0.05;
/// Luminance above which bloom scatters light by default, in linear scene units.
const DEFAULT_BLOOM_THRESHOLD: f32 = 1.0;

/// Red-blue separation at the frame corner by default, as a share of the frame diagonal.
const DEFAULT_LATERAL_AMOUNT: f32 = 0.002;
/// Growth of the shift with field height by default: linear, a pure magnification difference.
const DEFAULT_LATERAL_GAMMA: f32 = 1.0;

/// Lateral (transverse) chromatic aberration: the lens magnifies red and blue differently about its centre, so colour
/// fringes grow towards the frame edge. Green and alpha stay.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LateralChromaticAberration {
    /// Whether the effect runs.
    pub enable: bool,
    /// Red-blue separation at the frame corner as a share of the frame diagonal, from -0.05 to 0.05. Red moves
    /// outward by half of it and blue inward; a negative amount swaps the sides.
    pub amount: f32,
    /// Growth of the shift with the field height, above 0 up to 4: 1 is linear (a magnification difference), more
    /// concentrates the colour fringes at the edge.
    pub gamma: f32,
}

impl Default for LateralChromaticAberration {
    fn default() -> Self {
        Self {
            enable: false,
            amount: DEFAULT_LATERAL_AMOUNT,
            gamma: DEFAULT_LATERAL_GAMMA,
        }
    }
}

/// A diffusion filter or veiling glare: `out = (1 - amount) * image + amount * (image convolved with the halo)`.
///
/// The total light is unchanged. Alpha does not scatter.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Diffusion {
    /// Whether the effect runs.
    pub enable: bool,
    /// Share of the light that scatters into the halo, from 0 to 1.
    pub amount: f32,
    /// Halo radius as a share of the frame width, from 0.001 to 0.5. A proxy or ROI render looks the same.
    pub size: f32,
}

impl Default for Diffusion {
    fn default() -> Self {
        Self {
            enable: false,
            amount: DEFAULT_DIFFUSION_AMOUNT,
            size: DEFAULT_DIFFUSION_SIZE,
        }
    }
}

/// Glare around highlights: the light above a threshold, softened by a knee, scatters into the halo while the total
/// light stays the same.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Bloom {
    /// Whether the effect runs.
    pub enable: bool,
    /// Share of the light above the threshold that scatters into the halo, from 0 to 1.
    pub amount: f32,
    /// Halo radius as a share of the frame width, from 0.001 to 0.5.
    pub size: f32,
    /// Luminance above which light scatters, from 0 up, in linear scene units. The change is gradual over a knee
    /// of half the threshold on either side.
    pub threshold: f32,
}

impl Default for Bloom {
    fn default() -> Self {
        Self {
            enable: false,
            amount: DEFAULT_BLOOM_AMOUNT,
            size: DEFAULT_BLOOM_SIZE,
            threshold: DEFAULT_BLOOM_THRESHOLD,
        }
    }
}

/// Share of the places on the glass that hold a drop by default.
const DEFAULT_WATER_AMOUNT: f32 = 0.4;
/// Share of the glass down which drops run by default.
const DEFAULT_WATER_RUNNING: f32 = 0.3;
/// Radius of the largest drops by default, as a share of the frame width.
const DEFAULT_WATER_SIZE: f32 = 0.015;
/// How far the edge of a drop looks by default, as a share of half the frame diagonal.
const DEFAULT_WATER_REFRACTION: f32 = 0.35;

/// Distance of the glass of the water drops from the camera by default, in the units of the scene.
const DEFAULT_WATER_DISTANCE: f32 = 0.1;

/// Water drops on glass in front of the lens. Each shows a small, bent view of the image before the defocus, and
/// turns into a disc in the shape of the bokeh when the glass is out of focus. Alpha does not change.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct WaterDrops {
    /// Whether the effect runs.
    pub enable: bool,
    /// How many drops lie on the glass, from 0 (none) to 1 (as many as fit).
    pub amount: f32,
    /// Radius of the largest drops as a share of the frame width, from 0 to 0.25. Most drops are much smaller.
    pub size: f32,
    /// How many fine drops there are between the large ones, from 0 (none) to 1.
    pub fine_drops: f32,
    /// How far the outlines of the drops stray from round, from 0 to 1.
    pub irregularity: f32,
    /// How many drops run down the glass, from 0 (none) to 1. They leave a trail of beads and wipe the other drops.
    pub running: f32,
    /// How fast the drops run, dry up and land. 1 looks real at 24 frames per second, 0 stops them.
    pub speed: f32,
    /// Direction in degrees in which the drops run: 0 is straight down, positive to the left.
    pub angle: f32,
    /// Frame number, which with the speed decides where the drops are.
    pub frame: f32,
    /// How strongly the drops bend the view, from 0 to 1: how far from its place the edge of a drop looks, as a share
    /// of half the frame diagonal.
    pub refraction: f32,
    /// How far the drops spread the colours: the share by which blue bends more than green, from 0 to 0.25. Water has 0.02.
    pub dispersion: f32,
    /// How dark the rims of the drops are, from 0 to 1. 1 is real: only a faint reflection is left.
    pub edges: f32,
    /// Whether the blur of the drops follows the focus of the defocus, in place of [`Self::blur`].
    pub auto_blur: bool,
    /// Distance of the glass from the camera in the units of the scene, above 0. Only the automatic blur of Depth mode
    /// uses it.
    pub distance: f32,
    /// Without the automatic blur, how far the drops are out of focus: the radius of their blur in pixels, like the size
    /// of the defocus.
    pub blur: f32,
    /// Gain on the light in the drops, from 0 up. 1 is real; more helps where the footage clips the lights.
    pub brightness: f32,
    /// Selects the random drops.
    pub seed: u32,
    /// What the map of the drops means ([`WaterMap`]). Every use but none needs the image of
    /// [`with_water_map`](crate::OpenDefocusRenderer::with_water_map).
    pub map: i32,
}

impl WaterDrops {
    /// Returns the value of `map`, or the default if it is set to an invalid enum value.
    #[must_use]
    pub fn map(&self) -> WaterMap {
        TryFrom::try_from(self.map).unwrap_or_default()
    }

    /// Sets `map` to the provided enum value.
    pub fn set_map(&mut self, value: WaterMap) {
        self.map = value.into();
    }
}

impl Default for WaterDrops {
    fn default() -> Self {
        Self {
            enable: false,
            amount: DEFAULT_WATER_AMOUNT,
            size: DEFAULT_WATER_SIZE,
            fine_drops: 0.5,
            irregularity: 0.5,
            running: DEFAULT_WATER_RUNNING,
            speed: 1.0,
            angle: 0.0,
            frame: 0.0,
            refraction: DEFAULT_WATER_REFRACTION,
            dispersion: 0.08,
            edges: 0.4,
            auto_blur: true,
            distance: DEFAULT_WATER_DISTANCE,
            blur: 0.0,
            brightness: 1.0,
            seed: 0,
            map: WaterMap::None as i32,
        }
    }
}

/// How many large planes wet glass shows by default.
const DEFAULT_WET_PLANES: u32 = 4;

/// Water on the front glass of the lens, far too close to be in focus. Lights throw flares through it, large
/// see-through planes light up when a light comes near, and in daylight it shows as soft drops. Alpha does not change.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct WetLens {
    /// Whether the effect runs.
    pub enable: bool,
    /// Luminance above which light makes flares and lights up planes.
    pub threshold: f32,
    /// Share of the light that the water bends into flares, from 0 (none) up.
    pub flares: f32,
    /// How far the flares reach from their light, as a share of the frame height.
    pub flare_size: f32,
    /// How much of the glass comes into view over the frame, from 0 to 4: every light passes another part
    /// of it, by this many radii of the aperture from the middle to a corner. On a very long lens (0) all lights
    /// flare alike, on a wide one (2) every flare differs, and changes as its light passes other drops.
    pub variation: f32,
    /// How much of the water is fine, from 0 (broad, smooth veils with a crisp edge) to 1 (many folds and rays).
    pub detail: f32,
    /// How much water that flares lies on the glass, from 0 to 1 (covered). Clear glass leaves a light clean.
    pub amount: f32,
    /// Share of the light that the planes spread, from 0 (none) up.
    pub planes: f32,
    /// Number of planes, up to 8.
    pub plane_count: u32,
    /// Radius of the planes as a share of the frame height.
    pub plane_size: f32,
    /// Contrast of the fine streaks in the planes: 0 is smooth, 0.1 calm and from 0.25 crumpled.
    pub streaks: f32,
    /// How many soft drops of daylight there are, from 0 (none) to 1.
    pub drops: f32,
    /// Radius of the soft drops as a share of the frame height.
    pub drop_size: f32,
    /// How fast the water creeps down the glass and changes the flares. 0 stops it.
    pub speed: f32,
    /// Frame number, which with the speed decides where the water is.
    pub frame: f32,
    /// Selects the random water.
    pub seed: u32,
}

impl Default for WetLens {
    fn default() -> Self {
        Self {
            enable: false,
            threshold: 1.0,
            flares: 0.5,
            flare_size: 0.4,
            variation: 2.0,
            detail: 0.3,
            amount: 0.35,
            planes: 0.5,
            plane_count: DEFAULT_WET_PLANES,
            plane_size: 0.33,
            streaks: 0.15,
            drops: 0.0,
            drop_size: 0.039,
            speed: 1.0,
            frame: 0.0,
            seed: 0,
        }
    }
}

/// Share of the light that the frame corners lose to vignetting by default.
const DEFAULT_VIGNETTING_AMOUNT: f32 = 0.4;
/// Exponent of the vignetting by default: the light falls with the square of the field height, as it does in most lenses.
const DEFAULT_VIGNETTING_FALLOFF: f32 = 2.0;

/// Vignetting: the image darkens from the lens centre towards the corners, whatever is in focus. With `h` the distance
/// from the lens centre over half the frame diagonal, a pixel keeps
/// `1 - amount * clamp((h - start) / (1 - start), 0, 1) ^ falloff` of its colour. Alpha does not change.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Vignetting {
    /// Whether the effect runs.
    pub enable: bool,
    /// Share of the light that the frame corners lose, from 0 to 1.
    pub amount: f32,
    /// Distance from the lens centre at which the darkening starts, from 0 (the centre) to below 1 (the corners).
    pub start: f32,
    /// How the light falls off from there, above 0 up to 10: 1 is even, more keeps the middle brighter.
    pub falloff: f32,
}

impl Default for Vignetting {
    fn default() -> Self {
        Self {
            enable: false,
            amount: DEFAULT_VIGNETTING_AMOUNT,
            start: 0.0,
            falloff: DEFAULT_VIGNETTING_FALLOFF,
        }
    }
}

/// All post effects, applied to the defocused image in this order: water drops, wet lens, lateral chromatic aberration, diffusion,
/// bloom, then vignetting, as the light that scatters in front of or inside the lens falls off with the rest.
#[derive(Clone, Debug, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Settings {
    /// Water drop settings
    #[cfg_attr(feature = "serde", serde(default))]
    pub water_drops: WaterDrops,
    /// Wet lens settings
    #[cfg_attr(feature = "serde", serde(default))]
    pub wet_lens: WetLens,
    /// Lateral chromatic aberration settings
    pub lateral_chromatic_aberration: LateralChromaticAberration,
    /// Diffusion filter settings
    pub diffusion: Diffusion,
    /// Bloom settings
    pub bloom: Bloom,
    /// Vignetting settings
    #[cfg_attr(feature = "serde", serde(default))]
    pub vignetting: Vignetting,
}
