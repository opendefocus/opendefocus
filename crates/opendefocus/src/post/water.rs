//! Planning of water drops on glass in front of the lens: their size and reach in pixels of a frame, and the settings
//! that blur them.
use super::post_applies;
use crate::{
    adaptive_coc_from_owned_depth, adaptive_source_padding,
    datamodel::{Settings, circle_of_confusion::Math, defocus::DefocusMode, post, post::WaterMap},
    lens_field::LensField,
};
use ndarray::Array2;

#[cfg(feature = "wgpu")]
pub(crate) mod map;

#[cfg(test)]
mod tests;

/// Without a focal plane, as in 2D mode, a sharp scene blurs the drops by the frame width over this, and a scene that is
/// blurred as much as that has its focus on the glass.
const SHARP_SCENE_BLUR_DIVISOR: f32 = 48.0;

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
    /// What the map of the drops means.
    pub(crate) map: WaterMap,
    /// Width and height of the frame in pixels.
    pub(crate) frame: [u32; 2],
}

impl WaterDrops {
    /// Plans the drops of `settings`, or `None` when they are off, there are none, or the render is a setup overlay.
    pub(crate) fn new(settings: &Settings) -> Option<Self> {
        let water = &settings.post.water_drops;
        let map = water.map();
        if !water.enable
            || map != WaterMap::Height && water.amount <= 0.0 && water.running <= 0.0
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
            map,
            frame: [settings.render.resolution.x, settings.render.resolution.y],
        })
    }

    /// Pixels around a pixel of which its drop shows something, with the texels that the coarsest level blends.
    fn reach_pixels(&self) -> u32 {
        let spread = 1.0 + 2.0 * self.dispersion;
        (LARGEST_REACH * spread * self.reach).ceil() as u32 + 2 * ALIGNMENT
    }
}

/// Returns the radius in pixels of the blur of the drops of `settings`: [`post::WaterDrops::blur`], or with the automatic
/// blur what the focus gives glass in front of the lens.
pub(crate) fn blur_radius(settings: &Settings) -> f32 {
    let water = &settings.post.water_drops;
    let defocus = &settings.defocus;
    if !water.auto_blur {
        return water.blur;
    }
    if defocus.defocus_mode() == DefocusMode::Twod {
        // There is no focal plane: the more the scene is blurred, the nearer the focus is to the glass.
        let width = settings.render.resolution.x as f32 * LensField::new(settings).aspect[0];
        return (width / SHARP_SCENE_BLUR_DIVISOR - defocus.get_size().abs()).max(0.0);
    }
    // A depth that holds blur sizes says nothing about the focus.
    if defocus.use_direct_math {
        return defocus.get_max_size();
    }
    let depth = match defocus.circle_of_confusion.math() {
        Math::OneDividedByZ => water.distance.recip(),
        Math::Real => water.distance,
    };
    let depth = Array2::from_elem((1, 1), depth);
    adaptive_coc_from_owned_depth(depth, settings, defocus.get_max_size())[[0, 0]].abs()
}

/// Returns the settings that blur the layer of drops of `settings` by the bokeh of the lens, or `None` when the drops
/// are in focus.
pub(crate) fn blur_settings(settings: &Settings) -> Option<Settings> {
    let blur = blur_radius(settings);
    if blur <= 0.0 || WaterDrops::new(settings).is_none() {
        return None;
    }
    let mut settings = settings.clone();
    let mut size = blur;
    // The automatic radius is in pixels already: take out what `get_size` would multiply it by.
    if settings.post.water_drops.auto_blur {
        let defocus = &mut settings.defocus;
        defocus.size_multiplier = 1.0;
        size /= defocus.circle_of_confusion.pixel_aspect * defocus.proxy_scale();
    }
    settings.post = post::Settings::default();
    settings.defocus.set_defocus_mode(DefocusMode::Twod);
    settings.defocus.circle_of_confusion.size = size;
    settings.defocus.circle_of_confusion.max_size = size;
    // A camera would limit the blur by its own maximum size.
    settings.defocus.circle_of_confusion.camera_data = None;
    settings.defocus.highlight_boost.enable = false;
    settings.non_uniform.field_curvature.enable = false;
    settings.non_uniform.focus_tilt.enable = false;
    if turns_bokeh(&settings) {
        settings.bokeh.angle += 180.0;
    }
    Some(settings)
}

/// Whether the blur of the drops turns the bokeh by half a turn. The glass lies in front of the focus, but its 2D render
/// keeps the bokeh upright.
pub(crate) fn turns_bokeh(settings: &Settings) -> bool {
    settings.non_uniform.inverse_foreground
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
