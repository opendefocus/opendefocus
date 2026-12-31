//! The `GetRegionsOfInterest` action: maps the host's requested output window to the padded Source
//! (and Depth) window the renderer needs, in canonical coordinates.

use core::ffi::CStr;

use crate::layers::PluginKind;

use super::{
    CLIP_BOKEH, CLIP_LENS_DIRT, CLIP_OUTPUT, CLIP_WATER_MAP, Failure, FilterMode,
    OFX_IMAGE_CLIP_PROP_ROI_PREFIX, OFX_IMAGE_EFFECT_PROP_REGION_OF_DEFINITION,
    OFX_IMAGE_EFFECT_PROP_REGION_OF_INTEREST, OFX_PROP_TIME, OFX_STAT_FAILED, OFX_STAT_OK,
    OFX_STAT_REPLY_DEFAULT, OfxImageEffectHandle, OfxPropertySetHandle, OfxStatus, Outcome,
    PixelMap, Props, Rect, c_string, clip_handles, clip_pixel_aspect, clip_region_of_definition,
    connected_pictures, defocus_without_depth, fail, frame_region, instance_mut, intersect,
    is_connected, lens_frame, read_doubles, read_effect_settings, reads_remote_source,
    render_scale, report, set_frame, source_padding, source_request, stored_suites, uses_water_map,
};

/// Writes one clip's `RoI` into the `GetRegionsOfInterest` out-args, in canonical coordinates.
pub(super) fn set_roi(out: &Props<'_>, clip: &CStr, map: PixelMap, rect: Rect) -> Outcome<()> {
    set_roi_canonical(out, clip, map.to_canonical(rect))
}
/// Writes one clip's `RoI` as the given canonical rectangle.
fn set_roi_canonical(out: &Props<'_>, clip: &CStr, rect: [f64; 4]) -> Outcome<()> {
    let clip = clip.to_string_lossy();
    let name = c_string(&format!("{OFX_IMAGE_CLIP_PROP_ROI_PREFIX}{clip}"))?;
    for (i, value) in rect.into_iter().enumerate() {
        out.set_double(&name, i as i32, value)?;
    }
    Ok(())
}

/// The `GetRegionsOfInterest` action. Source and Depth both request the same padded window (see
/// [`source_request`]). Returns `kOfxStatFailed` on any error; never unwinds.
pub fn regions_of_interest(
    kind: PluginKind,
    effect: OfxImageEffectHandle,
    in_args: OfxPropertySetHandle,
    out_args: OfxPropertySetHandle,
) -> OfxStatus {
    match try_regions_of_interest(kind, effect, in_args, out_args) {
        Ok(()) => OFX_STAT_OK,
        Err(Failure::Aborted) => OFX_STAT_FAILED,
        Err(Failure::Message(text)) => {
            report(effect, &text);
            OFX_STAT_FAILED
        }
    }
}

/// Computes the Source and Depth regions of interest for one call and writes them to the out-args. A zero-size request leaves the host's default in place.
pub(super) fn try_regions_of_interest(
    kind: PluginKind,
    effect: OfxImageEffectHandle,
    in_args: OfxPropertySetHandle,
    out_args: OfxPropertySetHandle,
) -> Outcome<()> {
    if in_args.is_null() || out_args.is_null() {
        return fail("regions of interest arguments are missing");
    }
    let suites = stored_suites()?;
    let in_props = Props::new(in_args, suites.property);
    let out_props = Props::new(out_args, suites.property);
    let time = in_props.get_double(OFX_PROP_TIME, 0)?;
    let pictures = connected_pictures(&suites, effect, kind)?;
    let (scale_x, scale_y) = render_scale(&in_props);
    let map = PixelMap {
        scale_x,
        scale_y,
        par: clip_pixel_aspect(pictures[0].image_props, &suites),
    };
    let roi = map.to_pixels(read_doubles(
        &in_props,
        OFX_IMAGE_EFFECT_PROP_REGION_OF_INTEREST,
    )?);
    if roi.width() == 0 || roi.height() == 0 {
        return Ok(());
    }
    let instance = instance_mut(&suites, effect)?;
    let rod = map.to_pixels(frame_region(&suites, &pictures, time)?);
    // SAFETY: `effect` and `in_props` are this action's handles, valid for the call.
    let mut settings = unsafe { read_effect_settings(&suites, effect, &in_props, time) }?;
    defocus_without_depth(&mut settings, &pictures);
    let (_, output_props) = clip_handles(&suites, effect, CLIP_OUTPUT)?;
    set_frame(
        &mut settings,
        rod,
        lens_frame(&suites, effect, output_props, map),
    );
    let renderer = instance.renderer(&settings)?;
    let request = source_request(
        roi,
        rod,
        source_padding(renderer.padding(&settings), &settings, rod),
        reads_remote_source(&settings),
    );
    for picture in &pictures {
        // A layer may cover less than the frame. The host is not asked for pixels that it does not have.
        let request = match kind {
            PluginKind::Single => request,
            PluginKind::Layered => {
                let rod = clip_region_of_definition(&suites, picture.image, time)?;
                intersect(request, map.to_pixels(rod))
            }
        };
        if request.width() == 0 || request.height() == 0 {
            continue;
        }
        set_roi(&out_props, picture.input.image, map, request)?;
        if picture.depth.is_some() {
            set_roi(&out_props, picture.input.depth, map, request)?;
        }
    }
    // The images of the lens are the same for every tile, so the whole clips are requested.
    let lens_images = [
        (
            settings.render.filter.mode() == FilterMode::Image,
            CLIP_BOKEH,
        ),
        (settings.non_uniform.lens_dirt.enable, CLIP_LENS_DIRT),
        (uses_water_map(&settings), CLIP_WATER_MAP),
    ];
    for (_, name) in lens_images.into_iter().filter(|(needed, _)| *needed) {
        let (clip, props) = clip_handles(&suites, effect, name)?;
        if is_connected(&suites, props)? {
            let whole = clip_region_of_definition(&suites, clip, time)?;
            set_roi_canonical(&out_props, name, whole)?;
        }
    }
    Ok(())
}

/// The `GetRegionOfDefinition` action: the output is as large as the Source, or as all layers together. Without it the host
/// takes the union of all inputs, so a Bokeh image larger than the Source would enlarge the output.
/// Answers the host default when the Source region is unavailable, and never unwinds.
pub fn region_of_definition(
    kind: PluginKind,
    effect: OfxImageEffectHandle,
    in_args: OfxPropertySetHandle,
    out_args: OfxPropertySetHandle,
) -> OfxStatus {
    match try_region_of_definition(kind, effect, in_args, out_args) {
        Ok(()) => OFX_STAT_OK,
        Err(_) => OFX_STAT_REPLY_DEFAULT,
    }
}

/// Writes the region of definition of the pictures to the out-args.
fn try_region_of_definition(
    kind: PluginKind,
    effect: OfxImageEffectHandle,
    in_args: OfxPropertySetHandle,
    out_args: OfxPropertySetHandle,
) -> Outcome<()> {
    if in_args.is_null() || out_args.is_null() {
        return fail("region of definition arguments are missing");
    }
    let suites = stored_suites()?;
    let time = Props::new(in_args, suites.property).get_double(OFX_PROP_TIME, 0)?;
    let pictures = connected_pictures(&suites, effect, kind)?;
    let rod = frame_region(&suites, &pictures, time)?;
    let out = Props::new(out_args, suites.property);
    for (i, value) in rod.into_iter().enumerate() {
        out.set_double(OFX_IMAGE_EFFECT_PROP_REGION_OF_DEFINITION, i as i32, value)?;
    }
    Ok(())
}
