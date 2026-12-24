//! Settings validation for the adaptive renderer. Rejects unsupported or invalid combinations before any GPU work is recorded.
use crate::datamodel;
use crate::datamodel::{
    defocus::DefocusMode,
    render::{FilterMode, Quality},
};
use crate::error::Error;
use crate::error::Result;
use crate::focus_shape::largest_radius;
use crate::post::wet_lens::{MAX_PLANES, MAX_VARIATION};
use crate::{MAX_EFFECTIVE_RADIUS, adaptive_filter_resolution, is_bokeh_filter_preview};

/// Builds the rejection error for an unsupported setting.
fn reject<T>(reason: &'static str) -> Result<T> {
    Err(Error::AdaptiveSettingsUnsupported(reason))
}

/// Validate the supported adaptive settings before preparing GPU resources.
/// Input depth, frame dimensions, and hardware availability are validated separately.
///
/// # Errors
///
/// Returns [`Error::AdaptiveSettingsUnsupported`] when a setting is non-finite, out of range, or uses an unknown enum value.
#[cfg(feature = "wgpu")]
pub fn validate_adaptive_settings(settings: &datamodel::Settings) -> Result<()> {
    if is_bokeh_filter_preview(settings) {
        if !settings.bokeh.aspect_ratio.is_finite()
            || settings.bokeh.aspect_ratio < 0.0
            || settings.render.filter.resolution == 0
        {
            return Err(Error::AdaptiveSettingsUnsupported(
                "filter resolution must be positive and aspect ratio nonnegative and finite",
            ));
        }
        return Ok(());
    }
    let defocus = &settings.defocus;
    let coc = &defocus.circle_of_confusion;
    let Ok(mode @ (DefocusMode::Depth | DefocusMode::Twod)) =
        DefocusMode::try_from(defocus.defocus_mode)
    else {
        return reject("only Depth and 2D defocus modes are supported");
    };
    let is_2d = mode == DefocusMode::Twod;
    if datamodel::render::ResultMode::try_from(settings.render.result_mode).is_err() {
        return reject("unknown render result mode");
    }
    if FilterMode::try_from(settings.render.filter.mode).is_err() {
        return reject("unknown aperture/filter mode");
    }
    let quality_value = if settings.render.gui {
        settings.render.quality
    } else {
        settings.render.farm_quality
    };
    if Quality::try_from(quality_value).is_err() {
        return reject("unknown renderer quality");
    }
    if !coc.pixel_aspect.is_finite() || coc.pixel_aspect <= 0.0 {
        return reject("pixel and aperture aspect ratios must be positive and finite");
    }
    let filter_mode = FilterMode::try_from(settings.render.filter.mode).ok();
    if filter_mode == Some(FilterMode::Simple)
        && (settings.non_uniform.inverse_foreground || settings.non_uniform.axial_aberration.enable)
        && (!settings.bokeh.aspect_ratio.is_finite()
            || settings.bokeh.aspect_ratio < 0.0
            || settings.render.filter.resolution == 0
            || adaptive_filter_resolution(settings).min_element() == 0)
    {
        return reject("simple-filter phase resolution must be positive");
    }
    if filter_mode == Some(FilterMode::BokehCreator)
        && (!settings.bokeh.aspect_ratio.is_finite()
            || settings.bokeh.aspect_ratio < 0.0
            || settings.render.filter.resolution == 0)
    {
        return reject("filter resolution must be positive");
    }
    let effective_radius = largest_radius(settings);
    if !coc.focal_plane.is_finite()
        || !coc.protect.is_finite()
        || coc.protect < 0.0
        || !effective_radius.is_finite()
        || effective_radius < 0.0
        || !defocus.size_multiplier.is_finite()
        || defocus.size_multiplier < 0.0
        || !defocus.proxy_scale.unwrap_or(1.0).is_finite()
        || defocus.proxy_scale.unwrap_or(1.0) <= 0.0
    {
        return reject("focus and effective radii must be finite and nonnegative");
    }
    // Beyond this the GPU work grows into minutes to hours; fail fast with a readable message.
    if effective_radius > MAX_EFFECTIVE_RADIUS {
        return reject(
            "effective defocus radius (max size x multiplier) is too large (limit 16384 px)",
        );
    }
    if (!is_2d && !defocus.use_direct_math && (!coc.size.is_finite() || coc.size < 0.0))
        || (is_2d && (!defocus.get_size().is_finite() || defocus.get_size() < 0.0))
    {
        return reject("CoC size must be finite and nonnegative");
    }
    if !is_2d && !defocus.use_direct_math {
        validate_camera_coc(defocus, coc)?;
    }
    if !settings.render.center.x.is_finite() || !settings.render.center.y.is_finite() {
        return reject("lens center must be finite");
    }
    validate_highlight_boost(&defocus.highlight_boost)?;
    let iris = &defocus.iris;
    if iris.enable && !(iris.wide_open_f_stop.is_finite() && iris.wide_open_f_stop > 0.0) {
        return reject("wide open f-stop must be positive and finite");
    }
    if iris.enable && !iris.rotation_per_stop.is_finite() {
        return reject("iris rotation must be finite");
    }
    validate_lens_effects(&settings.non_uniform)?;
    validate_post_effects(&settings.post)
}

/// Rejects an enabled highlight boost with a non-finite or negative parameter.
///
/// # Errors
/// Returns [`Error::AdaptiveSettingsUnsupported`] when a parameter is rejected.
fn validate_highlight_boost(boost: &datamodel::HighlightBoost) -> Result<()> {
    let valid = |value: f32| value.is_finite() && value >= 0.0;
    if boost.enable && !(valid(boost.amount) && valid(boost.threshold) && valid(boost.maximum)) {
        return reject(
            "highlight boost amount, threshold and maximum must be finite and nonnegative",
        );
    }
    if boost.enable && !(0.0..=1.0).contains(&boost.adapt) {
        return reject("highlight boost adapt must be between 0 and 1");
    }
    Ok(())
}

/// Largest magnitude of the lateral chromatic aberration amount, as a share of the frame diagonal.
const MAX_LATERAL_AMOUNT: f32 = 0.05;
/// Largest radius of a water drop, as a share of the frame width.
const MAX_WATER_SIZE: f32 = 0.25;
/// Largest reach of the flares and largest radius of the planes of a wet lens, as a share of the frame height.
const MAX_WET_SIZE: f32 = 2.0;
/// Largest share by which water drops bend blue more than green.
const MAX_WATER_DISPERSION: f32 = 0.25;
/// Largest lateral chromatic aberration gamma.
const MAX_LATERAL_GAMMA: f32 = 4.0;
/// Largest exponent of the vignetting fall-off.
const MAX_VIGNETTING_FALLOFF: f32 = 10.0;

/// Rejects wet lens parameters that are non-finite, negative or above their largest value. A disabled effect is not
/// checked.
///
/// # Errors
/// Returns [`Error::AdaptiveSettingsUnsupported`] naming the rejected settings.
fn validate_wet_lens(wet: &datamodel::post::WetLens) -> Result<()> {
    let limited = [
        (wet.streaks, 1.0),
        (wet.detail, 1.0),
        (wet.amount, 1.0),
        (wet.drops, 1.0),
        (wet.drop_size, MAX_WATER_SIZE),
        (wet.flare_size, MAX_WET_SIZE),
        (wet.plane_size, MAX_WET_SIZE),
        (wet.variation, MAX_VARIATION),
    ];
    let within = limited
        .iter()
        .all(|(value, largest)| (0.0..=*largest).contains(value));
    if wet.enable && !(within && wet.plane_count <= MAX_PLANES) {
        return reject(
            "wet lens amount, streaks, detail and drops must be between 0 and 1, drop size between 0 and 0.25, flare and plane size between 0 and 2, variation between 0 and 4, and at most 8 planes",
        );
    }
    let positive = [wet.threshold, wet.flares, wet.planes, wet.speed];
    if wet.enable
        && !(positive
            .iter()
            .all(|value| value.is_finite() && *value >= 0.0)
            && wet.frame.is_finite())
    {
        return reject(
            "wet lens threshold, flares, planes and speed must be finite and nonnegative, and frame finite",
        );
    }
    Ok(())
}

/// Rejects post effect parameters that are non-finite or outside their range: water drop shares, a lateral aberration amount within
/// plus or minus 0.05 and a gamma above 0 up to 4, diffusion and bloom amounts from 0 to 1, sizes from 0 to 1 of the
/// frame width, a nonnegative threshold, and the vignetting. Disabled effects are not checked.
///
/// # Errors
/// Returns [`Error::AdaptiveSettingsUnsupported`] naming the rejected setting.
fn validate_post_effects(post: &datamodel::post::Settings) -> Result<()> {
    let unit = |value: f32| (0.0..=1.0).contains(&value);
    let water = &post.water_drops;
    if water.enable
        && !([
            water.amount,
            water.fine_drops,
            water.irregularity,
            water.running,
            water.refraction,
            water.edges,
        ]
        .into_iter()
        .all(unit)
            && (0.0..=MAX_WATER_SIZE).contains(&water.size)
            && (0.0..=MAX_WATER_DISPERSION).contains(&water.dispersion))
    {
        return reject(
            "water drop shares must be between 0 and 1, and size and dispersion between 0 and 0.25",
        );
    }
    if water.enable
        && !([water.blur, water.brightness, water.speed]
            .iter()
            .all(|value| value.is_finite() && *value >= 0.0)
            && water.distance.is_finite()
            && water.distance > 0.0
            && water.angle.is_finite()
            && water.frame.is_finite())
    {
        return reject(
            "water drop blur, brightness and speed must be finite and nonnegative, distance above 0, and angle and frame finite",
        );
    }
    if water.enable && datamodel::post::WaterMap::try_from(water.map).is_err() {
        return reject("unknown use of the water map");
    }
    validate_wet_lens(&post.wet_lens)?;
    let lateral = &post.lateral_chromatic_aberration;
    if lateral.enable
        && !((-MAX_LATERAL_AMOUNT..=MAX_LATERAL_AMOUNT).contains(&lateral.amount)
            && lateral.gamma > 0.0
            && lateral.gamma <= MAX_LATERAL_GAMMA)
    {
        return reject(
            "lateral chromatic aberration amount must be within 0.05 and gamma within 0 and 4",
        );
    }
    if post.diffusion.enable && !(unit(post.diffusion.amount) && unit(post.diffusion.size)) {
        return reject("diffusion amount and size must be between 0 and 1");
    }
    if post.bloom.enable && !(unit(post.bloom.amount) && unit(post.bloom.size)) {
        return reject("bloom amount and size must be between 0 and 1");
    }
    if post.bloom.enable && !(post.bloom.threshold.is_finite() && post.bloom.threshold >= 0.0) {
        return reject("bloom threshold must be finite and nonnegative");
    }
    let vignetting = &post.vignetting;
    if vignetting.enable
        && !(unit(vignetting.amount)
            && (0.0..1.0).contains(&vignetting.start)
            && vignetting.falloff > 0.0
            && vignetting.falloff <= MAX_VIGNETTING_FALLOFF)
    {
        return reject(
            "vignetting amount must be between 0 and 1, start from 0 to below 1 and falloff above 0 up to 10",
        );
    }
    Ok(())
}

/// Rejects an unknown CoC depth math or an invalid physical camera.
///
/// # Errors
/// Returns [`Error::AdaptiveSettingsUnsupported`] naming the rejected setting.
fn validate_camera_coc(
    defocus: &datamodel::defocus::Settings,
    coc: &datamodel::circle_of_confusion::Settings,
) -> Result<()> {
    if datamodel::circle_of_confusion::Math::try_from(coc.math).is_err() {
        return reject("unknown camera CoC depth math");
    }
    if let Some(camera) = &coc.camera_data {
        if !coc.focal_plane.is_finite() || coc.focal_plane <= 0.0 {
            return reject("focal plane must be positive when the physical camera is used");
        }
        if !camera.focal_length.is_finite()
            || camera.focal_length <= 0.0
            || !camera.f_stop.is_finite()
            || camera.f_stop <= 0.0
            || !camera.filmback.width.is_finite()
            || camera.filmback.width <= 0.0
            || !camera.filmback.height.is_finite()
            || camera.filmback.height <= 0.0
            || (!defocus.use_camera_focal
                && (camera.resolution.width == 0 || camera.resolution.height == 0))
        {
            return reject("physical camera dimensions and f-stop must be positive and finite");
        }
        if datamodel::circle_of_confusion::WorldUnit::try_from(camera.world_unit).is_err() {
            return reject("unknown physical camera world unit");
        }
    }
    Ok(())
}

/// Rejects lens effect parameters that are non-finite, negative or otherwise unusable. Amounts may be negative: they
/// reverse the effect.
///
/// # Errors
/// Returns [`Error::AdaptiveSettingsUnsupported`] naming the rejected setting.
fn validate_lens_effects(lens: &datamodel::non_uniform::Settings) -> Result<()> {
    if lens.catseye.enable && !lens.catseye.amount.is_finite() {
        return reject("catseye amount must be finite");
    }
    if lens.catseye.enable && (!lens.catseye.softness.is_finite() || lens.catseye.softness < 0.0) {
        return reject("catseye softness must be finite and nonnegative");
    }
    if lens.catseye.enable && (!lens.catseye.gamma.is_finite() || lens.catseye.gamma <= 0.0) {
        return reject("catseye gamma must be positive");
    }
    if lens.catseye.enable
        && ![lens.catseye.start, lens.catseye.end]
            .iter()
            .all(|distance| distance.is_finite() && *distance >= 0.0)
    {
        return reject("catseye start and end must be finite and nonnegative");
    }
    if lens.barndoors.enable && !lens.barndoors.amount.is_finite() {
        return reject("barndoor amount must be finite");
    }
    if lens.barndoors.enable
        && [
            lens.barndoors.top,
            lens.barndoors.bottom,
            lens.barndoors.left,
            lens.barndoors.right,
        ]
        .iter()
        .any(|value| !value.is_finite() || *value < 0.0)
    {
        return reject("barndoor sides must be finite and nonnegative");
    }
    if lens.barndoors.enable && (!lens.barndoors.gamma.is_finite() || lens.barndoors.gamma <= 0.0) {
        return reject("barndoor gamma must be positive");
    }
    if lens.astigmatism.enable && !lens.astigmatism.amount.is_finite() {
        return reject("astigmatism amount must be finite");
    }
    if lens.astigmatism.enable
        && (!lens.astigmatism.gamma.is_finite() || lens.astigmatism.gamma <= 0.0)
    {
        return reject("astigmatism gamma must be positive");
    }
    if lens.spherical_aberration.enable && !lens.spherical_aberration.amount.is_finite() {
        return reject("spherical aberration amount must be finite");
    }
    if lens.coma.enable && !lens.coma.amount.is_finite() {
        return reject("coma amount must be finite");
    }
    if lens.shimmer.enable
        && ![
            lens.shimmer.amount,
            lens.shimmer.color,
            lens.shimmer.rainbow,
            lens.shimmer.softness,
            lens.shimmer.angle,
        ]
        .iter()
        .all(|value| value.is_finite())
    {
        return reject("shimmer amount, color, rainbow, softness and angle must be finite");
    }
    if lens.shimmer.enable && !(lens.shimmer.scale.is_finite() && lens.shimmer.scale > 0.0) {
        return reject("shimmer scale must be positive");
    }
    let dirt = &lens.lens_dirt;
    if dirt.enable && !(dirt.amount.is_finite() && dirt.shift.is_finite()) {
        return reject("lens dirt amount and shift must be finite");
    }
    if dirt.enable && !(dirt.size.is_finite() && dirt.size > 0.0) {
        return reject("lens dirt size must be positive");
    }
    if lens.field_curvature.enable && !lens.field_curvature.amount.is_finite() {
        return reject("field curvature amount must be finite");
    }
    if lens.focus_tilt.enable
        && !(lens.focus_tilt.amount.is_finite() && lens.focus_tilt.angle.is_finite())
    {
        return reject("focus tilt amount and angle must be finite");
    }
    if lens.axial_aberration.enable {
        if !lens.axial_aberration.amount.is_finite() {
            return reject("axial aberration amount must be finite");
        }
        if !(0..=3).contains(&lens.axial_aberration.color_type) {
            return reject("unknown axial aberration color type");
        }
        let axial = &lens.axial_aberration;
        if !(axial.front_color.iter().chain(&axial.back_color))
            .all(|channel| channel.is_finite() && *channel >= 0.0)
        {
            return reject("axial aberration colors must be finite and nonnegative");
        }
    }
    Ok(())
}
