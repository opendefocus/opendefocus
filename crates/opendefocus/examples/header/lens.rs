//! The lens of the film: every effect here is OpenDefocus. Change these settings to photograph the scene differently.
use crate::motion::{LENGTH, turn};
use anyhow::Result;
use ndarray::{Array2, Array3};
use opendefocus::{
    OpenDefocusRenderer,
    datamodel::{
        Settings, bokeh_creator,
        defocus::DefocusMode,
        non_uniform, post,
        render::{FilterMode, Quality},
    },
};

/// Width in pixels that the sizes below are given for.
const REFERENCE_WIDTH: f32 = 1280.0;
/// Radius of the blur in pixels for a difference in focus of one dioptre (1/m): how wide open the lens is.
const APERTURE: f32 = 175.0;
/// Largest radius of the blur in pixels.
const LARGEST_BLUR: f32 = 110.0;
/// Radius in pixels of the blur of the logo when it is farthest out of focus.
const LOGO_BLUR: f32 = 70.0;
/// Light above which a lamp flares on the wet lens: only the harbour lamp and the lightning are brighter.
const FLARE_THRESHOLD: f32 = 310.0;

/// Radius of the blur in pixels per dioptre of a picture `width` pixels wide.
pub fn blur_per_diopter(width: f32) -> f32 {
    APERTURE * width / REFERENCE_WIDTH
}

/// The lens at `t` seconds for a picture `width` pixels wide.
fn settings(width: f32, t: f32, quality: Quality) -> Settings {
    let largest = LARGEST_BLUR * width / REFERENCE_WIDTH;
    let mut settings = Settings::default();
    settings.render.set_quality(quality);

    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.size = largest;
    settings.defocus.circle_of_confusion.max_size = largest;

    settings.render.filter.set_mode(FilterMode::BokehCreator);
    settings.bokeh = bokeh_creator::Settings {
        blades: 7,
        angle: 12.0,
        curvature: 0.55,
        ring_size: 0.08,
        ring_color: 1.0,
        inner_color: 0.72,
        outer_blur: 0.04,
        inner_blur: 0.08,
        ..settings.bokeh
    };
    settings
        .bokeh
        .set_filter_type(bokeh_creator::FilterType::Blade);

    settings.non_uniform.catseye.enable = true;
    settings.non_uniform.catseye.amount = 0.45;
    settings.non_uniform.axial_aberration.enable = true;
    settings.non_uniform.axial_aberration.amount = 0.20;
    settings.non_uniform.shimmer = non_uniform::Shimmer {
        enable: true,
        amount: 0.35,
        color: 0.35,
        ..Default::default()
    };

    settings.post = post::Settings {
        wet_lens: post::WetLens {
            enable: true,
            flares: 0.8,
            flare_size: 0.8,
            detail: 0.02,
            amount: 0.35,
            planes: 0.2,
            plane_count: 2,
            variation: 0.5,
            threshold: FLARE_THRESHOLD,
            // The water moves on and back again, so that the film loops.
            frame: 4.0 * LENGTH * (1.0 - turn(t).cos()),
            speed: 1.0,
            seed: 12,
            ..Default::default()
        },
        lateral_chromatic_aberration: post::LateralChromaticAberration {
            enable: true,
            amount: 0.0025,
            gamma: 1.5,
        },
        diffusion: post::Diffusion {
            enable: true,
            amount: 0.10,
            size: 0.03,
        },
        bloom: post::Bloom {
            enable: true,
            amount: 0.08,
            ..Default::default()
        },
        vignetting: post::Vignetting {
            enable: true,
            amount: 0.32,
            ..Default::default()
        },
        ..Default::default()
    };
    settings
}

/// Photographs the scene in `image` at `t` seconds, focused at one over `focus` metres.
///
/// # Errors
/// Returns an error when the render fails.
pub async fn photograph(
    renderer: &OpenDefocusRenderer,
    image: &mut Array3<f32>,
    distance: &Array2<f32>,
    (focus, t): (f32, f32),
    quality: Quality,
) -> Result<()> {
    let width = image.dim().1 as f32;
    let settings = settings(width, t, quality);
    let largest = settings.defocus.circle_of_confusion.max_size;
    let blur = distance.mapv(|distance| {
        (blur_per_diopter(width) * (1.0 / distance - focus)).clamp(-largest, largest)
    });
    renderer
        .render(settings, image.view_mut(), Some(blur), None)
        .await?;
    Ok(())
}

/// Puts the logo in `image` out of focus, `share` of the way.
///
/// # Errors
/// Returns an error when the render fails.
pub async fn blur_logo(
    renderer: &OpenDefocusRenderer,
    image: &mut Array3<f32>,
    share: f32,
    quality: Quality,
) -> Result<()> {
    let radius = LOGO_BLUR * share * image.dim().1 as f32 / REFERENCE_WIDTH;
    if radius <= 0.4 {
        return Ok(());
    }
    let mut settings = Settings::default();
    settings.render.set_quality(quality);
    settings.defocus.set_defocus_mode(DefocusMode::Twod);
    settings.defocus.circle_of_confusion.size = radius;
    settings.defocus.circle_of_confusion.max_size = radius;
    renderer
        .render(settings, image.view_mut(), None, None)
        .await?;
    Ok(())
}
