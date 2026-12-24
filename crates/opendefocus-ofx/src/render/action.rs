//! The OFX Render action: reads the render window and settings, checks the Source, Depth and Output
//! images, and draws the window through the Adaptive WGPU renderer.

use super::{
    Array2, Array3, CLIP_BOKEH, CLIP_DEPTH, CLIP_LENS_DIRT, CLIP_OUTPUT, CLIP_SOURCE,
    COMPONENTS_ALPHA, COMPONENTS_RGBA, DefocusMode, Failure, FilterMode, HostSuites, Image,
    InputEncoding, Instance, OFX_IMAGE_CLIP_PROP_CONNECTED, OFX_PROP_TIME, OFX_STAT_FAILED,
    OFX_STAT_OK, OfxImageClipHandle, OfxImageEffectHandle, OfxPropertySetHandle, OfxStatus,
    OfxTime, Outcome, PixelMap, Props, Rect, RenderSpecs, ResultMode, Settings, check_abort,
    check_format, check_image, clear_window, clip_handles, clip_pixel_aspect, fail, fetch_image,
    instance_mut, intersect, is_unpremultiplied, lens_frame, read_effect_settings,
    read_input_encoding, read_window, read_window_padded, reads_remote_source, rect_text,
    render_scale, render_window, report, run_until_aborted, s, set_frame, source_padding,
    source_request, stored_suites, take_turn, top_down, with_context, write_window,
};

/// The Render action. Returns `kOfxStatFailed` on any error; never unwinds.
pub fn render(effect: OfxImageEffectHandle, in_args: OfxPropertySetHandle) -> OfxStatus {
    match try_render(effect, in_args) {
        Ok(()) => OFX_STAT_OK,
        Err(Failure::Aborted) => OFX_STAT_FAILED,
        Err(Failure::Message(text)) => {
            report(effect, &text);
            OFX_STAT_FAILED
        }
    }
}
/// Whether the render reads the Depth clip: in Depth mode, but not to show the bokeh or the bokeh grid.
fn reads_depth(settings: &Settings) -> bool {
    settings.defocus.defocus_mode() == DefocusMode::Depth
        && !matches!(
            settings.render.result_mode(),
            ResultMode::Bokeh | ResultMode::BokehGrid
        )
}

/// Performs one Render call and returns the first failure. Checks the in-args, the window and the
/// connected Depth clip, then draws the window. On failure the output window is cleared.
pub(super) fn try_render(
    effect: OfxImageEffectHandle,
    in_args: OfxPropertySetHandle,
) -> Outcome<()> {
    if in_args.is_null() {
        return fail("render arguments are missing");
    }
    let suites = stored_suites()?;
    let in_props = Props::new(in_args, suites.property);
    let window = render_window(&in_props)?;
    if window.width() == 0 || window.height() == 0 {
        return fail("render window is empty");
    }
    let time = in_props.get_double(OFX_PROP_TIME, 0)?;
    let (scale_x, scale_y) = render_scale(&in_props);
    let instance = instance_mut(&suites, effect)?;
    // SAFETY: `effect` and `in_props` are this action's handles, valid for the call.
    let mut settings = unsafe { read_effect_settings(&suites, effect, &in_props, time) }?;
    // SAFETY: as above.
    let encoding = unsafe { read_input_encoding(&suites, effect, time) }?;
    let depth_mode = reads_depth(&settings);

    let (depth_clip, depth_props) = clip_handles(&suites, effect, CLIP_DEPTH)?;
    let depth_connected =
        Props::new(depth_props, suites.property).get_int(OFX_IMAGE_CLIP_PROP_CONNECTED, 0)? != 0;
    if depth_mode && !depth_connected {
        return fail("Depth clip is not connected");
    }

    let image_clip = |needed: bool, name: &core::ffi::CStr| {
        if !needed {
            return Ok(None);
        }
        let (clip, props) = clip_handles(&suites, effect, name)?;
        if Props::new(props, suites.property).get_int(OFX_IMAGE_CLIP_PROP_CONNECTED, 0)? == 0 {
            return fail(format!("{} clip is not connected", name.to_string_lossy()));
        }
        Ok(Some(clip))
    };
    let bokeh_clip = image_clip(
        settings.render.filter.mode() == FilterMode::Image,
        CLIP_BOKEH,
    )?;
    let lens_dirt_clip = image_clip(settings.non_uniform.lens_dirt.enable, CLIP_LENS_DIRT)?;

    let (source_clip, source_props) = clip_handles(&suites, effect, CLIP_SOURCE)?;
    let (output_clip, _) = clip_handles(&suites, effect, CLIP_OUTPUT)?;
    let par = clip_pixel_aspect(source_props, &suites);

    let source = fetch_image(&suites, source_clip, time, "Source")?;
    // Fetched before any check, so a failure below can clear the window the host gave us.
    let mut output = fetch_image(&suites, output_clip, time, "Output")?;
    let result = render_frame(
        &suites,
        effect,
        instance,
        &mut settings,
        &source,
        FrameInputs {
            depth_mode,
            depth_clip,
            bokeh_clip,
            lens_dirt_clip,
            time,
            window,
            source_props,
            encoding,
            par,
            scale: (scale_x, scale_y),
        },
        &mut output,
    );
    if result.is_err() {
        // A failed render must not leave the window to whatever the host had in memory.
        clear_window(&mut output, window);
    }
    result
}
/// The inputs of [`render_frame`] besides the Source and Output images.
#[derive(Clone, Copy)]
pub(super) struct FrameInputs {
    /// Whether the Depth clip drives the defocus.
    pub(super) depth_mode: bool,
    /// Handle of the Depth clip; only fetched when `depth_mode` is set.
    pub(super) depth_clip: OfxImageClipHandle,
    /// Handle of the Bokeh clip; set only when the Image filter type needs it.
    pub(super) bokeh_clip: Option<OfxImageClipHandle>,
    /// Handle of the `LensDirt` clip; set only when lens dirt is on.
    pub(super) lens_dirt_clip: Option<OfxImageClipHandle>,
    /// Render time, passed to every image fetch.
    pub(super) time: OfxTime,
    /// Output window in full-frame pixel coordinates.
    pub(super) window: Rect,
    /// Properties of the Source clip.
    pub(super) source_props: OfxPropertySetHandle,
    /// How the colours of the Source and the Output are encoded.
    pub(super) encoding: InputEncoding,
    /// Pixel aspect ratio of the Source clip.
    pub(super) par: f64,
    /// Render scale in x and y, from the render-scale in-args.
    pub(super) scale: (f64, f64),
}

/// The checks and the render of one Render call, after the Source and Output are fetched.
#[allow(
    clippy::too_many_arguments,
    reason = "the render step takes the independent host handles, instance state and frame inputs it needs"
)]
pub(super) fn render_frame(
    suites: &HostSuites,
    effect: OfxImageEffectHandle,
    instance: &mut Instance,
    settings: &mut Settings,
    source: &Image<'_>,
    inputs: FrameInputs,
    output: &mut Image<'_>,
) -> Outcome<()> {
    let FrameInputs {
        depth_mode,
        depth_clip,
        bokeh_clip,
        lens_dirt_clip,
        time,
        window,
        source_props,
        encoding,
        par,
        scale: (scale_x, scale_y),
    } = inputs;
    // The frame is the Source region of definition, in pixels from the image. The window must
    // lie inside it, because the renderer's frame coordinates are defined there.
    let rod = source.region_of_definition;
    let context = format!(
        "(window {}, Source region of definition {}, Source bounds {}, render scale {scale_x} {scale_y}, PAR {par})",
        rect_text(window),
        rect_text(rod),
        rect_text(source.bounds)
    );
    if !rod.contains(window) {
        return fail(format!(
            "render window must lie inside the Source region of definition {context}"
        ));
    }
    let map = PixelMap {
        scale_x,
        scale_y,
        par,
    };
    let (_, output_props) = clip_handles(suites, effect, CLIP_OUTPUT)?;
    let lens_frame = set_frame(settings, rod, lens_frame(suites, effect, output_props, map));
    check_image(source, "Source", window, &[COMPONENTS_RGBA])
        .map_err(|e| with_context(e, &context))?;
    let unpremultiplied = is_unpremultiplied(source, source_props, "Source")?;
    let depth_image = if depth_mode {
        let image = fetch_image(suites, depth_clip, time, "Depth")?;
        // Depth need not cover the window: pixels outside its bounds read as zero in `draw`.
        check_format(&image, "Depth", &[COMPONENTS_RGBA, COMPONENTS_ALPHA])
            .map_err(|e| with_context(e, &context))?;
        Some(image)
    } else {
        None
    };
    let read = |clip: Option<OfxImageClipHandle>, name| {
        clip.map(|clip| {
            read_whole(suites, clip, name, time).map_err(|error| with_context(error, &context))
        })
        .transpose()
    };
    let images = LensImages {
        bokeh: read(bokeh_clip, "Bokeh")?,
        dirt: read(lens_dirt_clip, "LensDirt")?,
    };
    draw(
        suites,
        effect,
        instance,
        settings,
        source,
        depth_image.as_ref(),
        images,
        output,
        Frame {
            window,
            rod,
            origin: lens_frame,
            unpremultiplied,
            encoding,
            context: &context,
        },
    )
}

/// The whole images that shape the lens, top-down.
pub(super) struct LensImages {
    /// Shape of the bokeh, with the Image filter type.
    bokeh: Option<Array3<f32>>,
    /// Dirt on the front glass, when lens dirt is on.
    dirt: Option<Array3<f32>>,
}

/// The geometry of one Render call, in pixels.
#[derive(Clone, Copy)]
pub(super) struct Frame<'a> {
    /// Output window in full-frame pixel coordinates.
    pub(super) window: Rect,
    /// Source region of definition; the frame the renderer's coordinates are defined in.
    pub(super) rod: Rect,
    /// Origin of the renderer's frame coordinates; see `set_frame`.
    pub(super) origin: Rect,
    /// Whether the Source still has to be multiplied by its alpha.
    pub(super) unpremultiplied: bool,
    /// How the colours of the Source and the Output are encoded.
    pub(super) encoding: InputEncoding,
    /// Diagnostics appended to error messages.
    pub(super) context: &'a str,
}
/// Renders the window into `output`. The request is the window grown by the renderer's padding and
/// clamped to the region of definition and to the Source bounds, so a Source a pixel smaller than
/// the padded request still renders the window. Depth outside its own bounds reads as zero.
#[allow(
    clippy::too_many_arguments,
    reason = "the draw step takes the independent host handles, instance state and frame inputs it needs"
)]
pub(super) fn draw(
    suites: &HostSuites,
    effect: OfxImageEffectHandle,
    instance: &mut Instance,
    settings: &Settings,
    source: &Image<'_>,
    depth_image: Option<&Image<'_>>,
    images: LensImages,
    output: &mut Image<'_>,
    frame: Frame<'_>,
) -> Outcome<()> {
    let Frame {
        window,
        rod,
        origin,
        unpremultiplied,
        encoding,
        context,
    } = frame;
    check_image(output, "Output", window, &[COMPONENTS_RGBA])
        .map_err(|e| with_context(e, context))?;
    let mut renderer = instance.renderer(settings)?;
    let dirty = images
        .dirt
        .map(|dirt| renderer.with_lens_dirt(&dirt))
        .transpose()
        .map_err(|error| Failure::Message(format!("LensDirt image: {error} {context}")))?;
    if let Some(dirty) = &dirty {
        renderer = dirty;
    }
    // The renderer needs pristine source context around the window; see `source_request`.
    let padded = source_request(
        window,
        rod,
        source_padding(renderer.padding(settings), settings, rod),
        reads_remote_source(settings),
    );
    let request = intersect(padded, source.bounds);
    if !request.contains(window) {
        return fail(format!(
            "Source image bounds do not cover the requested region {context}"
        ));
    }
    let source_channels = check_image(source, "Source", request, &[COMPONENTS_RGBA])
        .map_err(|e| with_context(e, context))?;
    let depth_channels = match depth_image {
        Some(image) => Some(
            check_format(image, "Depth", &[COMPONENTS_RGBA, COMPONENTS_ALPHA])
                .map_err(|e| with_context(e, context))?,
        ),
        None => None,
    };
    check_abort(suites, effect)?;

    // SAFETY: each image was fetched in this action and its bounds cover the request, which is
    // only read here.
    let mut color = unsafe { read_window(source, request, source_channels) };
    encoding.decode_image(&mut color, unpremultiplied);
    let depth: Option<Array2<f32>> = match (depth_image, depth_channels) {
        // The first channel is used verbatim, like the CLI `--depth` input.
        (Some(image), Some(channels)) => {
            // SAFETY: as above; the depth image is fetched, and the padded read stays inside its
            // bounds and zero-fills the rest of the request.
            let values = unsafe { read_window_padded(image, request, channels) };
            Some(values.slice(s![.., .., 0]).to_owned())
        }
        _ => None,
    };
    let turn = take_turn(|| check_abort(suites, effect))?;
    check_abort(suites, effect)?;

    // Frame coordinates follow the CLI `--render-mode striped` split: `color` covers the padded
    // request, and only `render_region` is written.
    let specs = RenderSpecs {
        full_region: top_down(request, origin),
        render_region: top_down(window, origin),
    };
    // The renderer works in place: the colour input goes in and the rendered result comes out.
    let mut result = color;
    run_until_aborted(
        &turn,
        || check_abort(suites, effect),
        || {
            pollster::block_on(renderer.render_stripe(
                specs,
                settings.clone(),
                result.view_mut(),
                depth,
                images.bokeh,
            ))
        },
    )?
    .map_err(|error| Failure::Message(format!("OpenDefocus render failed: {error} {context}")))?;
    drop(turn);
    check_abort(suites, effect)?;

    let top = (request.y2 - window.y2) as usize;
    let left = (window.x1 - request.x1) as usize;
    let mut rendered = result
        .slice(s![
            top..top + window.height(),
            left..left + window.width(),
            ..
        ])
        .to_owned();
    encoding.encode_image(&mut rendered);
    // SAFETY: the output image was checked to cover the window, and the host allows writes to
    // the output of a render.
    unsafe { write_window(output, window, &rendered) };
    Ok(())
}

/// Reads the whole clip called `name` as a top-down RGBA array, whatever window is rendered. An
/// alpha-only clip is spread over all four channels.
fn read_whole(
    suites: &HostSuites,
    clip: OfxImageClipHandle,
    name: &'static str,
    time: OfxTime,
) -> Outcome<Array3<f32>> {
    let image = fetch_image(suites, clip, time, name)?;
    let bounds = image.bounds;
    if bounds.width() == 0 || bounds.height() == 0 {
        return fail(format!("{name} image is empty"));
    }
    let channels = check_image(&image, name, bounds, &[COMPONENTS_RGBA, COMPONENTS_ALPHA])?;
    // SAFETY: the image was fetched in this action, `bounds` is its own bounds, and it is only read.
    let values = unsafe { read_window(&image, bounds, channels) };
    if channels == 4 {
        return Ok(values);
    }
    let mut rgba = Array3::<f32>::zeros((bounds.height(), bounds.width(), 4));
    for channel in 0..4 {
        rgba.slice_mut(s![.., .., channel])
            .assign(&values.slice(s![.., .., 0]));
    }
    Ok(rgba)
}
