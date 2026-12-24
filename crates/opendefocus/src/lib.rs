//! Crate root for the OpenDefocus renderer. Declares the internal modules and re-exports the adaptive
//! API, along with the sample-budget and CoC helpers used when a render is prepared.
#![warn(unused_extern_crates)]
#![doc=include_str!("../README.md")]
#![warn(clippy::print_stdout, clippy::print_stderr)]

/// Process-wide abort flag that long-running renders poll.
pub mod abort;
/// Map of the rays of a disc under coma.
mod coma;
/// Count of the shaders that compile.
mod compiling;
/// Error type and `Result` alias returned by the public API.
mod error;
/// Bend of the plane of focus towards the corners.
mod focus_shape;
/// What the f-stop does to the bokeh shape.
mod iris;
#[cfg(feature = "wgpu")]
/// Embedded WGSL shader sources and the kernel constants that name them.
mod kernel;
/// Picture layers of a layered render.
mod layer;
#[cfg(feature = "wgpu")]
/// The image of the dirt on the front glass, at every size.
mod lens_dirt;
/// Distances from the lens centre.
mod lens_field;
/// Ready-made lens looks.
mod lens_presets;
/// Band-wise work on several threads.
mod parallel;
/// Planning of the lateral chromatic aberration, diffusion and bloom post effects.
mod post;
/// Public renderer object and its render entry points.
mod renderer;
#[cfg(feature = "wgpu")]
/// Host-side preparation of filters, image resizing and mip chains.
mod renders;
/// Render backends: the WGPU runner and the adaptive pipeline stages.
mod runners;
#[cfg(feature = "wgpu")]
/// Soft, tinted bands inside defocused discs.
mod shimmer;
#[cfg(feature = "wgpu")]
/// Radial brightness profile of defocused discs under spherical aberration.
mod spherical;
#[cfg(test)]
/// Test modules for the crate.
mod tests;
#[cfg(feature = "wgpu")]
/// Settings validation for the adaptive renderer.
mod validation;
/// The views that show the lens in place of the shot.
mod view;
/// Background workers that execute adaptive blocks and previews.
mod worker;

pub use compiling::is_compiling_shaders;
pub use error::{Error, Result};
pub use layer::{Layer, MAX_LAYERS};
pub use lens_presets::{LENS_PRESETS, LensPreset};
#[cfg(feature = "wgpu")]
pub use runners::TileFeatures;
#[cfg(feature = "wgpu")]
pub use runners::adaptive;
#[cfg(feature = "wgpu")]
pub use runners::adaptive::{
    AdaptiveLayerPixel, AdaptiveSourcePyramid, CocPolarity, PreparedLayers,
};

#[cfg(feature = "wgpu")]
pub use validation::validate_adaptive_settings;
/// GPU convolution uniform, flag sets and sample weights.
mod convolve_settings;

/// Exported datastructure containing all settings for configuring the convolution
pub mod datamodel;

#[cfg(feature = "wgpu")]
use crate::kernel::{
    ACCURATE_DETAIL_OFFSET, ACCURATE_DETAIL_POINTS, ACCURATE_SMOOTH_OFFSET, ACCURATE_SMOOTH_POINTS,
    FAST_DETAIL_OFFSET, FAST_DETAIL_POINTS, FAST_SMOOTH_OFFSET, FAST_SMOOTH_POINTS,
};
#[cfg(feature = "wgpu")]
use crate::runners::WgpuRunner;
use datamodel::render::{FilterMode, Quality};
use ndarray::Array2;

/// Returns whether the settings request the generated bokeh filter preview: the preview flag is set and the filter mode is `BokehCreator`.
pub(crate) fn is_bokeh_filter_preview(settings: &datamodel::Settings) -> bool {
    settings.render.filter.preview
        && FilterMode::try_from(settings.render.filter.mode).ok() == Some(FilterMode::BokehCreator)
}

#[cfg(feature = "wgpu")]
/// Per-tile sample counts for the adaptive gather.
///
/// Fast selects sampled gathers. The Accurate budget identifies exact
/// source-pixel integration; its nominal counts are diagnostic metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdaptiveSampleBudget {
    /// Samples of the far probe and of the far disc around the destination.
    smooth: u32,
    /// Samples per pixel of the main gather.
    detail: u32,
    /// Offset of the smooth sample pattern in the shared gather offset table.
    smooth_offset: u32,
    /// Offset of the detail sample pattern in the shared gather offset table.
    detail_offset: u32,
}

#[cfg(feature = "wgpu")]
impl AdaptiveSampleBudget {
    /// Select the fixed adaptive gather budget for a renderer quality.
    #[must_use]
    pub const fn for_quality(quality: Quality) -> Self {
        match quality {
            Quality::Unified => Self {
                smooth: FAST_SMOOTH_POINTS,
                detail: FAST_DETAIL_POINTS,
                smooth_offset: FAST_SMOOTH_OFFSET,
                detail_offset: FAST_DETAIL_OFFSET,
            },
            Quality::Accurate => Self {
                smooth: ACCURATE_SMOOTH_POINTS,
                detail: ACCURATE_DETAIL_POINTS,
                smooth_offset: ACCURATE_SMOOTH_OFFSET,
                detail_offset: ACCURATE_DETAIL_OFFSET,
            },
        }
    }

    /// Smooth-tile sample count, also used as the diagnostic report value.
    #[must_use]
    pub const fn smooth_samples(self) -> u32 {
        self.smooth
    }

    /// Detail-tile sample count, also used as the diagnostic report value.
    #[must_use]
    pub const fn detail_samples(self) -> u32 {
        self.detail
    }

    /// Packs the budget as the four `u32` values the GPU kernel reads, in the order `[smooth, detail, smooth_offset, detail_offset]`.
    pub(crate) const fn kernel_params(self) -> [u32; 4] {
        [
            self.smooth,
            self.detail,
            self.smooth_offset,
            self.detail_offset,
        ]
    }
}

#[cfg(feature = "wgpu")]
/// Returns the filter box size in pixels as `(width, height)` for the current filter and bokeh aspect ratio.
fn adaptive_filter_resolution(settings: &datamodel::Settings) -> glam::UVec2 {
    let bounds = settings
        .render
        .filter
        .calculate_filter_box(settings.bokeh.aspect_ratio);
    glam::UVec2::new(bounds[2] - bounds[0], bounds[3] - bounds[1])
}

#[cfg(feature = "wgpu")]
/// Largest accepted effective defocus radius in pixels.
const MAX_EFFECTIVE_RADIUS: f32 = 16384.0;

#[derive(Debug, Clone)]
/// `OpenDefocus` rendering instance that stores the device configuration
pub struct OpenDefocusRenderer {
    #[cfg(feature = "wgpu")]
    /// WGPU runner that performs the adaptive GPU rendering for this renderer.
    runner: WgpuRunner,
}

/// Fixed source context of an Accurate render in pixels: seeds of the background continuation and the edges beside them,
/// and the pixels focus repair reads.
const ACCURATE_CONTEXT: u32 = 16;
/// Fixed source context of a Unified render in pixels. The same steps run at half size and so reach twice as far, the
/// jump flood that finds the background starts at a larger step than the radius, and hard tiles are chosen and blended
/// from whole 16 px tiles. Measured on random scenes: with 48 px a tile could still differ from the full frame.
const UNIFIED_CONTEXT: u32 = 56;

/// Returns how many pixels the largest disc reaches without astigmatism, widened for axial aberration and coma.
pub(crate) fn adaptive_aperture_padding(settings: &datamodel::Settings) -> u32 {
    let mut aperture_padding = focus_shape::largest_radius(settings).ceil() as u32;
    if settings.non_uniform.axial_aberration.enable {
        // Large axial amounts can reverse and enlarge a color channel's CoC.
        let scale = (1.0 - settings.non_uniform.axial_aberration.amount.abs() * 0.25)
            .abs()
            .max(1.0);
        aperture_padding = (aperture_padding as f64 * scale as f64).ceil() as u32;
    }
    (aperture_padding as f32 * settings.non_uniform.coma.reach()).ceil() as u32
}

/// Returns the source context in pixels that a render region needs without astigmatism: twice the aperture padding, for
/// the gather and for the background continued behind the sources it reads, plus the fixed reach of the quality.
pub(crate) fn adaptive_unwarped_padding(settings: &datamodel::Settings) -> u32 {
    let context = match settings.render.get_quality() {
        Quality::Unified => UNIFIED_CONTEXT,
        Quality::Accurate => ACCURATE_CONTEXT,
    };
    adaptive_aperture_padding(settings)
        .saturating_mul(2)
        .saturating_add(context)
}

/// Returns the pristine source context in pixels needed around any render region (see [`adaptive_unwarped_padding`]).
/// With astigmatism it is at least the larger resolution side, because a strong warp folds distant sources into a disc.
pub(crate) fn adaptive_source_padding(settings: &datamodel::Settings) -> u32 {
    let padding = adaptive_unwarped_padding(settings);
    if settings.non_uniform.astigmatism.enable && settings.non_uniform.astigmatism.amount != 0.0 {
        padding.max(
            settings
                .render
                .resolution
                .x
                .max(settings.render.resolution.y),
        )
    } else {
        padding
    }
}

/// Extra source context in pixels around a region: the blur of a light at the edge of the ordinary context, which decides
/// how far the boost gives way there.
pub(crate) fn highlight_boost_padding(settings: &datamodel::Settings) -> u32 {
    let boost = settings.defocus.highlight_boost;
    if boost.enable && boost.adapt > 0.0 {
        settings.defocus.get_padding()
    } else {
        0
    }
}

/// Prepare the `CoC` input used by the adaptive path with the same depth
/// conversion and 2D constant as the established renderer. Camera-derived
/// values use the legacy-compatible sign: positive is foreground and negative
/// is background. The gather applies its configured maximum reach separately.
/// In 2D mode this returns the synthetic 1x1 constant-CoC plane; the public
/// rendering entry point should pass it through layer preparation unchanged.
#[must_use]
pub fn adaptive_coc_from_depth(depth: &Array2<f32>, settings: &datamodel::Settings) -> Array2<f32> {
    if settings.defocus.defocus_mode() == datamodel::defocus::DefocusMode::Twod {
        return Array2::from_elem((1, 1), settings.defocus.get_size());
    }
    adaptive_coc_from_owned_depth(depth.clone(), settings, settings.defocus.get_max_size())
}

/// Like [`adaptive_coc_from_depth`], but converts the owned `depth` in place instead of a copy, and limits the CoC to
/// `max_size` pixels.
#[must_use]
pub(crate) fn adaptive_coc_from_owned_depth(
    depth: Array2<f32>,
    settings: &datamodel::Settings,
    max_size: f32,
) -> Array2<f32> {
    if settings.defocus.defocus_mode() == datamodel::defocus::DefocusMode::Twod {
        return Array2::from_elem((1, 1), settings.defocus.get_size());
    }

    if settings.defocus.use_direct_math {
        return depth;
    }

    let mut coc_settings = settings.defocus.circle_of_confusion;
    coc_settings.max_size = max_size;
    coc_settings.size = settings.defocus.get_size();
    if settings.defocus.use_camera_focal
        && let Some(camera_data) = coc_settings.camera_data.as_mut()
    {
        camera_data.resolution = datamodel::circle_of_confusion::Resolution {
            width: settings.render.resolution.x,
            height: settings.render.resolution.y,
        };
    }
    coc_settings.math = match coc_settings.math() {
        datamodel::circle_of_confusion::Math::OneDividedByZ => {
            datamodel::circle_of_confusion::Math::OneDividedByZ.into()
        }
        datamodel::circle_of_confusion::Math::Real => {
            datamodel::circle_of_confusion::Math::Real.into()
        }
    };
    let calculator = datamodel::circle_of_confusion::Calculator::new(coc_settings);
    let mut coc = if depth.is_standard_layout() {
        depth
    } else {
        depth.as_standard_layout().into_owned()
    };
    let convert = |value: f32| -datamodel::circle_of_confusion::calculate(&calculator, value);
    match coc.as_slice_mut() {
        Some(values) => parallel::fill_bands(values, 1, |_, band| {
            for value in band {
                *value = convert(*value);
            }
        }),
        None => coc.mapv_inplace(convert),
    }
    coc
}
