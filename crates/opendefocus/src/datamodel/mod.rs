//! Public settings data model. Re-exports the generated settings types and adds conversions to
//! render regions, filter boxes, sample counts and the GPU convolution uniform.
use crate::convolve_settings::{
    ConvolveSettings, GlobalFlags, NonUniformFlags, pixel_aspect_scale,
};
use crate::focus_shape::largest_radius;
use circle_of_confusion::Math;
use glam::{IVec4, UVec2, Vec2};

pub use bokeh_creator;
pub use circle_of_confusion;

/// Plain Rust data types for the settings. See that module for the generated layout.
mod model;
pub use self::model::*;
/// Settings built from the defaults and a JSON overlay.
#[cfg(feature = "serde")]
mod overlay;

use self::defocus::DefocusMode;
use self::render::{FilterMode, Quality};

impl IVector4 {
    #[must_use]
    /// Converts this vector into a glam `IVec4` with the same x, y, z and w components.
    pub fn to_ivec4(&self) -> IVec4 {
        IVec4::new(self.x, self.y, self.z, self.w)
    }
}

impl UVector2 {
    #[must_use]
    /// Converts this vector into a glam `UVec2` with the same x and y components.
    pub fn to_uvec2(&self) -> UVec2 {
        UVec2::new(self.x, self.y)
    }
}

impl Vector2 {
    #[must_use]
    /// Converts this vector into a glam `Vec2` with the same x and y components.
    pub fn to_vec2(&self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }
}

impl render::Filter {
    #[must_use]
    /// Returns the filter sub-box `[x0, y0, x1, y1]` in filter pixels for a bokeh aspect ratio.
    /// The square filter of side `resolution` is trimmed on one axis, so the kept box matches the aspect.
    pub fn calculate_filter_box(&self, aspect_ratio: f32) -> [u32; 4] {
        let resolution = UVector2 {
            x: self.resolution,
            y: self.resolution,
        };
        let offset_multiplier = Vector2 {
            x: 3.0 - aspect_ratio.min(1.0) * 2.0,
            y: aspect_ratio.max(1.0) * 2.0 - 1.0,
        };
        let offset = UVector2 {
            x: ((resolution.x as f32 / offset_multiplier.x) * (1.0 - aspect_ratio).max(0.0)).floor()
                as u32,
            y: ((resolution.y as f32 / offset_multiplier.y) * (aspect_ratio - 1.0).max(0.0)).floor()
                as u32,
        };
        [
            offset.x,
            offset.y,
            resolution.x - offset.x,
            resolution.y - offset.y,
        ]
    }
}

impl render::RenderSpecs {
    /// Creates render specs from rectangles.
    #[must_use]
    pub fn from_rects(full_region: IVec4, render_region: IVec4) -> Self {
        Self {
            full_region: IVector4 {
                x: full_region.x,
                y: full_region.y,
                z: full_region.z,
                w: full_region.w,
            },
            render_region: IVector4 {
                x: render_region.x,
                y: render_region.y,
                z: render_region.z,
                w: render_region.w,
            },
        }
    }

    /// Scale the render specs by a specified factor.
    #[must_use]
    pub fn scale(&self, scale: f32) -> Self {
        let mut scaled_full_region = self.full_region;
        scaled_full_region.x = (scaled_full_region.x as f32 * scale).floor() as i32;
        scaled_full_region.y = (scaled_full_region.y as f32 * scale).floor() as i32;
        scaled_full_region.z = (scaled_full_region.z as f32 * scale).ceil() as i32;
        scaled_full_region.w = (scaled_full_region.w as f32 * scale).ceil() as i32;

        let mut scaled_render_region = self.render_region;
        scaled_render_region.x = (scaled_render_region.x as f32 * scale).floor() as i32;
        scaled_render_region.y = (scaled_render_region.y as f32 * scale).floor() as i32;
        scaled_render_region.z = (scaled_render_region.z as f32 * scale).ceil() as i32;
        scaled_render_region.w = (scaled_render_region.w as f32 * scale).ceil() as i32;
        Self {
            full_region: scaled_full_region,
            render_region: scaled_render_region,
        }
    }

    /// Get the resolution of the full region.
    #[must_use]
    pub fn get_resolution(&self) -> UVec2 {
        UVec2::new(
            (self.full_region.z - self.full_region.x) as u32,
            (self.full_region.w - self.full_region.y) as u32,
        )
    }

    /// Get the resolution of the render region.
    #[must_use]
    pub fn get_render_resolution(&self) -> UVec2 {
        UVec2::new(
            (self.render_region.z - self.render_region.x) as u32,
            (self.render_region.w - self.render_region.y) as u32,
        )
    }
}

impl defocus::Settings {
    /// Calculate the effective defocus size.
    #[must_use]
    pub fn get_size(&self) -> f32 {
        self.circle_of_confusion.size
            * self.circle_of_confusion.pixel_aspect
            * self.size_multiplier.max(0.0)
            * self.proxy_scale.unwrap_or(1.0)
    }

    #[must_use]
    /// Returns the maximum defocus radius before scaling. Uses the camera-derived maximum when camera data is set, otherwise the configured CoC maximum.
    pub fn get_raw_max_size(&self) -> f32 {
        match self.circle_of_confusion.camera_data {
            Some(_) => self.camera_max_size,
            _ => self.circle_of_confusion.max_size,
        }
    }

    /// Returns the size multiplier, clamped to be non-negative.
    fn get_size_multiplier(&self) -> f32 {
        self.size_multiplier.max(0.0)
    }

    /// Returns the proxy scale, or 1 when none is set.
    fn get_proxy_scale(&self) -> f32 {
        self.proxy_scale.unwrap_or(1.0)
    }

    /// Calculate the maximum defocus size based on the current mode.
    #[must_use]
    pub fn get_max_size(&self) -> f32 {
        let max_size = self.get_raw_max_size();
        max_size
            * self.circle_of_confusion.pixel_aspect
            * self.get_size_multiplier()
            * self.get_proxy_scale()
    }

    /// Determines the math interpretation of depth.
    ///
    /// # Panics
    /// Always panics: this is an unimplemented stub with no callers.
    #[must_use]
    #[allow(
        clippy::todo,
        reason = "unimplemented public stub with no callers; semantics not yet defined"
    )]
    pub fn get_math(&self) -> Math {
        todo!()
    }

    /// Gets the current maximum size for defocus.
    #[must_use]
    pub fn get_current_max_size(&self) -> f32 {
        if self.defocus_mode() == DefocusMode::Twod {
            return self.get_size();
        }
        self.get_max_size()
    }

    /// Calculate the padding required for rendering.
    #[must_use]
    pub fn get_padding(&self) -> u32 {
        self.get_current_max_size().ceil() as u32
    }
}

impl render::Settings {
    #[must_use]
    /// Returns the effective quality. The GUI quality is used when `gui` is set, otherwise the farm quality.
    pub fn get_quality(&self) -> Quality {
        if self.gui {
            self.quality()
        } else {
            self.farm_quality()
        }
    }
}

/// Builds the global flag set from the settings and the already computed non-uniform flags.
/// `USE_NON_UNIFORM` is set when any non-uniform effect is enabled.
fn settings_to_globalflags(settings: &Settings, non_uniform_flags: NonUniformFlags) -> GlobalFlags {
    let mut flags = GlobalFlags::empty();
    if settings.render.filter.mode() == FilterMode::Simple {
        flags |= GlobalFlags::SIMPLE_DISC;
    }
    if non_uniform_flags.intersects(
        NonUniformFlags::CATSEYE_ENABLED
            | NonUniformFlags::BARNDOORS_ENABLED
            | NonUniformFlags::ASTIGMATISM_ENABLED
            | NonUniformFlags::SPHERICAL_ENABLED
            | NonUniformFlags::SHIMMER_ENABLED
            | NonUniformFlags::COMA_ENABLED
            | NonUniformFlags::DIRT_ENABLED,
    ) {
        flags |= GlobalFlags::USE_NON_UNIFORM;
    }

    if settings.defocus.defocus_mode() == DefocusMode::Twod {
        flags |= GlobalFlags::IS_2D;
    } else if settings.non_uniform.eclipsed_bokeh {
        flags |= GlobalFlags::ECLIPSED_BOKEH;
    }
    if settings.non_uniform.inverse_foreground {
        flags |= GlobalFlags::INVERSE_FOREGROUND_BOKEH_SHAPE;
    }
    if settings.render.inverse_y {
        flags |= GlobalFlags::INVERSE_Y;
    }
    if settings.non_uniform.axial_aberration.enable {
        flags |= GlobalFlags::AXIAL_ABERRATION_ENABLE;
    }
    flags
}

/// Converts the non-uniform settings into their bit flags. Sub-options such as inverse are set only when their effect is enabled.
fn non_uniform_to_flags(settings: &non_uniform::Settings) -> NonUniformFlags {
    let mut non_uniform_flags = NonUniformFlags::empty();
    if settings.catseye.enable {
        non_uniform_flags |= NonUniformFlags::CATSEYE_ENABLED;
        if settings.catseye.inverse {
            non_uniform_flags |= NonUniformFlags::CATSEYE_INVERSE;
        }
        if !(settings.inverse_foreground && settings.catseye.inverse_foreground) {
            non_uniform_flags |= NonUniformFlags::CATSEYE_KEEPS_SIDE;
        }
        if settings.catseye.relative_to_screen {
            non_uniform_flags |= NonUniformFlags::CATSEYE_SCREEN_RELATIVE;
        }
    }

    if settings.astigmatism.enable {
        non_uniform_flags |= NonUniformFlags::ASTIGMATISM_ENABLED;
        if settings.astigmatism.amount < 0.0 {
            non_uniform_flags |= NonUniformFlags::ASTIGMATISM_TURNED;
        }
    }

    let has_gamma = |gamma: f32| (gamma - 1.0).abs() > f32::EPSILON;
    let (catseye, astigmatism) = (&settings.catseye, &settings.astigmatism);
    if catseye.enable && (catseye.relative_to_screen || has_gamma(catseye.gamma))
        || astigmatism.enable && has_gamma(astigmatism.gamma)
    {
        non_uniform_flags |= NonUniformFlags::POWERS;
    }

    if settings.spherical_aberration.enable && settings.spherical_aberration.amount != 0.0 {
        non_uniform_flags |= NonUniformFlags::SPHERICAL_ENABLED;
    }

    if settings.coma.enable && settings.coma.amount != 0.0 {
        non_uniform_flags |= NonUniformFlags::COMA_ENABLED;
    }

    if settings.shimmer.enable && settings.shimmer.amount > 0.0 {
        non_uniform_flags |= NonUniformFlags::SHIMMER_ENABLED;
    }

    if settings.lens_dirt.enable && settings.lens_dirt.amount > 0.0 {
        non_uniform_flags |= NonUniformFlags::DIRT_ENABLED;
    }

    if settings.barndoors.enable {
        non_uniform_flags |= NonUniformFlags::BARNDOORS_ENABLED;
        // A negative amount works as the inverse switch; see `barndoors_amount`.
        if settings.barndoors.inverse != (settings.barndoors.amount < 0.0) {
            non_uniform_flags |= NonUniformFlags::BARNDOORS_INVERSE;
        }
        if !(settings.inverse_foreground && settings.barndoors.inverse_foreground) {
            non_uniform_flags |= NonUniformFlags::BARNDOORS_KEEPS_SIDE;
        }
    }
    non_uniform_flags
}

/// Calculates the number of samples to use for convolution based on render settings and size.
///
/// # Arguments
///
/// * `settings` - Reference to the render settings
/// * `size` - The size parameter used to calculate samples
///
/// # Returns
///
/// The calculated number of samples as an i32 value
#[must_use]
pub fn get_samples(settings: &render::Settings, size: i32) -> u32 {
    let quality = settings.get_quality();
    match quality {
        render::Quality::Unified => (size as f32 * 0.1).clamp(8.0, 20.0) as u32,
        render::Quality::Accurate => (size as f32 * 0.5).clamp(30.0, 100.0) as u32,
    }
}

/// Side of the tile of the shimmer pattern in texels, a power of two.
pub(crate) const SHIMMER_TILE_SIZE: usize = 1024;

/// Returns the direction of the shimmer bands in the round lens space (x, y), as long as the texels of the pattern per
/// pixel of that space, for a pattern that repeats after the shimmer scale times the frame width and bands turned
/// counterclockwise by the shimmer angle. The frame width is the render resolution's, or the full region's when that is
/// unset.
fn shimmer_axis(settings: &Settings, render_specs: &render::RenderSpecs) -> Vec2 {
    let width = match settings.render.resolution.x {
        0 => render_specs.full_region.z - render_specs.full_region.x,
        width => width as i32,
    };
    let aspect = pixel_aspect_scale(settings.defocus.circle_of_confusion.pixel_aspect);
    let shimmer = &settings.non_uniform.shimmer;
    let texels = SHIMMER_TILE_SIZE as f32 / (shimmer.scale * width.max(1) as f32 * aspect[0]);
    let (sine, cosine) = shimmer.angle.to_radians().sin_cos();
    Vec2::new(texels * cosine, -texels * sine)
}

#[must_use]
/// Builds the GPU convolution uniform from user settings.
/// `render_specs` gives the full and render regions as (x0, y0, x1, y1) in full-frame pixels, `filter_resolution` the filter size,
/// and `image_elements` is stored unchanged. In 2D mode the maximum radius is the constant size; otherwise it is the raw maximum.
pub fn settings_to_convolve_settings(
    settings: &Settings,
    render_specs: &render::RenderSpecs,
    filter_resolution: UVec2,
    image_elements: u32,
) -> ConvolveSettings {
    let max_size = if settings.defocus.defocus_mode() == DefocusMode::Twod {
        largest_radius(settings)
    } else {
        settings.defocus.get_raw_max_size()
    };
    let samples = get_samples(&settings.render, max_size.ceil() as i32);
    let filter_aspect_ratio = filter_resolution.x as f32 / filter_resolution.y as f32;
    let filter_aspect_ratio_normalizer = 1.0 / filter_aspect_ratio;
    let ring_distance = max_size / samples as f32;
    let pixel_aspect_normalizer = 1.0 / settings.defocus.circle_of_confusion.pixel_aspect;

    let non_uniform_flags = non_uniform_to_flags(&settings.non_uniform);
    let flags = settings_to_globalflags(settings, non_uniform_flags);

    ConvolveSettings {
        samples,
        center: settings.render.center.to_vec2(),
        process_region: render_specs.render_region.to_ivec4(),
        full_region: render_specs.full_region.to_ivec4(),
        resolution: settings.render.resolution.to_uvec2(),
        pixel_aspect: settings.defocus.circle_of_confusion.pixel_aspect,
        size: settings.defocus.get_size(),
        max_size,
        flags: flags.bits(),
        non_uniform_flags: non_uniform_flags.bits(),
        astigmatism_amount: settings.non_uniform.astigmatism.amount,
        astigmatism_gamma: settings.non_uniform.astigmatism.gamma,
        barndoors_amount: settings.non_uniform.barndoors.amount.abs(),
        barndoors_gamma: settings.non_uniform.barndoors.gamma,
        barndoors_top: settings.non_uniform.barndoors.top,
        barndoors_bottom: settings.non_uniform.barndoors.bottom,
        barndoors_left: settings.non_uniform.barndoors.left,
        barndoors_right: settings.non_uniform.barndoors.right,
        axial_aberration_amount: settings.non_uniform.axial_aberration.amount,
        axial_aberration_type: match settings.non_uniform.axial_aberration.color_type {
            // The settings enum is zero-based while AxialAberrationType in
            // ConvolveSettings reserves zero as its invalid/default sentinel.
            known @ 1..=3 => known + 1,
            // Zero and unknown values both map to 1.
            _ => 1,
        },
        filter_aspect_ratio_normalizer,
        filter_aspect_ratio,
        ring_distance,
        filter_resolution,
        pixel_aspect_normalizer,
        full_size_scale: 1.0 / settings.defocus.proxy_scale(),
        image_elements,
        spherical_amount: settings
            .non_uniform
            .spherical_aberration
            .amount
            .clamp(-1.0, 1.0),
        shimmer_axis: shimmer_axis(settings, render_specs),
        shimmer_amount: settings.non_uniform.shimmer.amount.clamp(0.0, 1.0),
        shimmer_seed: settings.non_uniform.shimmer.seed,
        shimmer_color: settings.non_uniform.shimmer.color.clamp(0.0, 1.0),
        shimmer_softness: settings.non_uniform.shimmer.softness.clamp(0.0, 1.0),
        shimmer_rainbow: settings.non_uniform.shimmer.rainbow.clamp(0.0, 1.0),
        coma_amount: settings.non_uniform.coma.amount.clamp(-1.0, 1.0),
        dirt_amount: settings.non_uniform.lens_dirt.amount.clamp(0.0, 1.0),
        dirt_size: settings.non_uniform.lens_dirt.size,
        dirt_shift: settings.non_uniform.lens_dirt.shift,
        ..Default::default()
    }
    .with_catseye(
        &settings.non_uniform.catseye,
        crate::iris::opening(settings),
    )
    .with_axial_scales(settings.non_uniform.axial_aberration.fringes())
}

#[cfg(test)]
/// Tests for settings conversion.
mod tests;
