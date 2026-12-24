//! Planning of water drops on glass in front of the lens: their size and reach in pixels of a frame, and the settings
//! that blur them.
use super::post_applies;
use crate::{
    adaptive_source_padding,
    datamodel::{Settings, defocus::DefocusMode, post},
    lens_field::LensField,
};

/// How far the steepest drop looks beyond [`WaterDrops::reach`]: the largest share that the shader picks.
const LARGEST_REACH: f32 = 1.45;

/// Levels of the mip chain of the picture that the drops read.
pub(crate) const LEVELS: u32 = 7;
/// Edge in pixels of the coarsest texel, which the window that the drops read aligns to.
pub(crate) const ALIGNMENT: u32 = 1 << (LEVELS - 1);

/// Water drops planned for a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WaterDrops {
    /// Radius of the largest drops in physical (pixel aspect corrected) pixels.
    pub(crate) radius: f32,
    /// Share of the places on the glass that hold a drop.
    pub(crate) amount: f32,
    /// How far from its place the steep edge of a drop looks, in physical pixels.
    pub(crate) reach: f32,
    /// Gain on the light in the drops.
    pub(crate) brightness: f32,
    /// Selects the random drops.
    pub(crate) seed: u32,
    /// Factors from pixel offsets (x, y) to physical offsets.
    pub(crate) aspect: [f32; 2],
    /// Frame number times the speed of the drops.
    pub(crate) time: f32,
    /// Share of the glass down which drops run.
    pub(crate) running: f32,
    /// Share of the fine drops.
    pub(crate) fine: f32,
    /// How far the outlines stray from round.
    pub(crate) irregularity: f32,
    /// Cosine and sine of the angle between the way down on the glass and in the frame, and the lens centre in physical
    /// pixels, about which the glass turns.
    pub(crate) fall: [f32; 4],
    /// Share by which blue bends more than green.
    pub(crate) dispersion: f32,
    /// How dark the edges are.
    pub(crate) edges: f32,
}

impl WaterDrops {
    /// Plans the drops of `settings`, or `None` when they are off, there are none, or the render is a setup overlay.
    pub(crate) fn new(settings: &Settings) -> Option<Self> {
        let water = &settings.post.water_drops;
        if !water.enable
            || water.amount <= 0.0 && water.running <= 0.0
            || water.size <= 0.0
            || !post_applies(settings)
        {
            return None;
        }
        let field = LensField::new(settings);
        let (sine, cosine) = water.angle.to_radians().sin_cos();
        let width = settings.render.resolution.x as f32 * field.aspect[0];
        Some(Self {
            radius: water.size * width,
            amount: water.amount,
            reach: water.refraction * field.half_diagonal(),
            brightness: water.brightness,
            seed: water.seed,
            aspect: field.aspect,
            time: water.frame * water.speed,
            running: water.running,
            fine: water.fine_drops,
            irregularity: water.irregularity,
            fall: [
                cosine,
                sine,
                field.centre[0] * field.aspect[0],
                field.centre[1] * field.aspect[1],
            ],
            dispersion: water.dispersion,
            edges: water.edges,
        })
    }

    /// Pixels around a pixel of which its drop shows something, with the texels that the coarsest level blends.
    fn reach_pixels(&self) -> u32 {
        let spread = 1.0 + 2.0 * self.dispersion;
        (LARGEST_REACH * spread * self.reach).ceil() as u32 + 2 * ALIGNMENT
    }
}

/// Returns the settings that blur the layer of drops of `settings` by the bokeh of the lens, or `None` when the drops
/// are in focus.
pub(crate) fn blur_settings(settings: &Settings) -> Option<Settings> {
    let blur = settings.post.water_drops.blur;
    if blur <= 0.0 || WaterDrops::new(settings).is_none() {
        return None;
    }
    let mut settings = settings.clone();
    settings.post = post::Settings::default();
    settings.defocus.set_defocus_mode(DefocusMode::Twod);
    settings.defocus.circle_of_confusion.size = blur;
    settings.defocus.circle_of_confusion.max_size = blur;
    settings.defocus.highlight_boost.enable = false;
    settings.non_uniform.field_curvature.enable = false;
    settings.non_uniform.focus_tilt.enable = false;
    Some(settings)
}

/// Pixels around a pixel that the drops of `settings` read: what they show, and the blur of the drops themselves. Zero
/// without drops.
pub(crate) fn reach(settings: &Settings) -> u32 {
    let shown = WaterDrops::new(settings).map_or(0, |water| water.reach_pixels());
    shown + blur_settings(settings).map_or(0, |blur| adaptive_source_padding(&blur))
}

/// Edge in pixels that the window of the drops of `settings` aligns to; one without drops.
pub(crate) fn alignment(settings: &Settings) -> u32 {
    WaterDrops::new(settings).map_or(1, |_| ALIGNMENT)
}
