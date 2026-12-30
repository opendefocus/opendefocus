//! The OFX Render action: reads the render window and settings, checks the Source, Depth and Output
//! images, and draws the window through the Adaptive WGPU renderer.

use opendefocus::Layer;
use opendefocus::datamodel::post::WaterMap;

use super::compiling::compile_notice;
use super::{
    Array3, CLIP_BOKEH, CLIP_LENS_DIRT, CLIP_OUTPUT, CLIP_WATER_MAP, COMPONENTS_ALPHA,
    COMPONENTS_RGBA, DefocusMode, Failure, FetchedPicture, FilterMode, HostSuites, Image,
    InputEncoding, Instance, OFX_PROP_TIME, OFX_STAT_FAILED, OFX_STAT_OK, OfxImageClipHandle,
    OfxImageEffectHandle, OfxPropertySetHandle, OfxStatus, OfxTime, OpenDefocusRenderer, Outcome,
    Picture, PixelMap, Props, Rect, RenderSpecs, ResultMode, Settings, check_abort, check_image,
    clear_window, clip_handles, clip_pixel_aspect, connected_pictures, cover,
    defocus_without_depth, fail, fetch_image, instance_mut, is_connected, lens_frame, overlaps,
    read_effect_settings, read_input_encoding, read_window, reads_remote_source, rect_text,
    render_scale, render_window, report, run_until_aborted, s, set_frame, source_padding,
    source_request, stored_suites, take_turn, top_down, with_context, write_window,
};
use crate::layers::PluginKind;

/// The Render action of the plugin `kind`. Returns `kOfxStatFailed` on any error; never unwinds.
pub fn render(
    kind: PluginKind,
    effect: OfxImageEffectHandle,
    in_args: OfxPropertySetHandle,
) -> OfxStatus {
    match try_render(kind, effect, in_args) {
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

/// Whether the render reads the `WaterMap` clip.
pub(super) fn uses_water_map(settings: &Settings) -> bool {
    let water = &settings.post.water_drops;
    water.enable && water.map() != WaterMap::None
}

/// Performs one Render call and returns the first failure. Checks the in-args, the window and the
/// connected Depth clip, then draws the window. On failure the output window is cleared.
pub(super) fn try_render(
    kind: PluginKind,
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
    let clips = connected_pictures(&suites, effect, kind)?;
    defocus_without_depth(&mut settings, &clips);
    let needs_depth = reads_depth(&settings);
    let depths = clips
        .iter()
        .map(|clips| clips.depth_input(&suites, effect, needs_depth, time))
        .collect::<Outcome<Vec<_>>>()?;

    let image_clip = |needed: bool, name: &core::ffi::CStr| {
        if !needed {
            return Ok(None);
        }
        let (clip, props) = clip_handles(&suites, effect, name)?;
        if !is_connected(&suites, props)? {
            return fail(format!("{} clip is not connected", name.to_string_lossy()));
        }
        Ok(Some(clip))
    };
    let bokeh_clip = image_clip(
        settings.render.filter.mode() == FilterMode::Image,
        CLIP_BOKEH,
    )?;
    let lens_dirt_clip = image_clip(settings.non_uniform.lens_dirt.enable, CLIP_LENS_DIRT)?;
    let water_map_clip = image_clip(uses_water_map(&settings), CLIP_WATER_MAP)?;

    let (output_clip, _) = clip_handles(&suites, effect, CLIP_OUTPUT)?;
    let map = PixelMap {
        scale_x,
        scale_y,
        par: clip_pixel_aspect(clips[0].image_props, &suites),
    };
    let pictures = clips
        .into_iter()
        .zip(depths)
        .map(|(clips, depth)| clips.fetch(&suites, depth, time, map, kind))
        .collect::<Outcome<Vec<_>>>()?;
    // Fetched before any check, so a failure below can clear the window the host gave us.
    let mut output = fetch_image(&suites, output_clip, time, "Output")?;
    let result = render_frame(
        &suites,
        effect,
        instance,
        &mut settings,
        pictures,
        FrameInputs {
            bokeh_clip,
            lens_dirt_clip,
            water_map_clip,
            time,
            window,
            encoding,
            map,
        },
        &mut output,
    );
    if result.is_err() {
        // A failed render must not leave the window to whatever the host had in memory.
        clear_window(&mut output, window);
    }
    result
}
/// The inputs of [`render_frame`] besides the pictures and the Output image.
#[derive(Clone, Copy)]
pub(super) struct FrameInputs {
    /// Handle of the Bokeh clip; set only when the Image filter type needs it.
    pub(super) bokeh_clip: Option<OfxImageClipHandle>,
    /// Handle of the `LensDirt` clip; set only when lens dirt is on.
    pub(super) lens_dirt_clip: Option<OfxImageClipHandle>,
    /// Handle of the `WaterMap` clip; set only when the water drops use it.
    pub(super) water_map_clip: Option<OfxImageClipHandle>,
    /// Render time, passed to every image fetch.
    pub(super) time: OfxTime,
    /// Output window in full-frame pixel coordinates.
    pub(super) window: Rect,
    /// How the colours of the Source and the Output are encoded.
    pub(super) encoding: InputEncoding,
    /// Render scale and pixel aspect ratio.
    pub(super) map: PixelMap,
}

/// The checks and the render of one Render call, after the images of the `pictures` and the Output are asked for.
#[allow(
    clippy::too_many_arguments,
    reason = "the render step takes the independent host handles, instance state and frame inputs it needs"
)]
pub(super) fn render_frame(
    suites: &HostSuites,
    effect: OfxImageEffectHandle,
    instance: &mut Instance,
    settings: &mut Settings,
    pictures: Vec<FetchedPicture<'_>>,
    inputs: FrameInputs,
    output: &mut Image<'_>,
) -> Outcome<()> {
    let FrameInputs {
        bokeh_clip,
        lens_dirt_clip,
        water_map_clip,
        time,
        window,
        encoding,
        map,
    } = inputs;
    // The frame is the region in which the pictures are defined, in pixels. The window must lie inside it, because the
    // renderer's frame coordinates are defined there.
    let Some(rod) = pictures.iter().map(|picture| picture.rod).reduce(cover) else {
        return fail("there is no picture");
    };
    let regions: String = pictures.iter().map(FetchedPicture::regions_text).collect();
    let PixelMap {
        scale_x,
        scale_y,
        par,
    } = map;
    let context = format!(
        "(window {}{regions}, render scale {scale_x} {scale_y}, PAR {par})",
        rect_text(window),
    );
    if !rod.contains(window) {
        let names: Vec<_> = pictures.iter().map(FetchedPicture::name).collect();
        let what = names.join(", ");
        return fail(format!(
            "render window must lie inside the {what} region of definition {context}"
        ));
    }
    let (_, output_props) = clip_handles(suites, effect, CLIP_OUTPUT)?;
    let lens_frame = set_frame(settings, rod, lens_frame(suites, effect, output_props, map));
    let mut prepared = Vec::with_capacity(pictures.len());
    for picture in pictures {
        let (rod, needed) = (picture.rod, overlaps(picture.rod, window));
        let picture = picture
            .prepare(suites, time, window)
            .map_err(|error| with_context(error, &context));
        // A host may have nothing of a layer that only the edge of the blur could need.
        prepared.push(if needed {
            (rod, Ok(picture?))
        } else {
            (rod, picture)
        });
    }
    let read = |clip: Option<OfxImageClipHandle>, name| {
        clip.map(|clip| {
            read_whole(suites, clip, name, time).map_err(|error| with_context(error, &context))
        })
        .transpose()
    };
    let images = LensImages {
        bokeh: read(bokeh_clip, "Bokeh")?.map(|(_, image)| image),
        dirt: read(lens_dirt_clip, "LensDirt")?.map(|(_, image)| image),
        water: read(water_map_clip, "WaterMap")?,
    };
    draw(
        suites,
        effect,
        instance,
        settings,
        prepared,
        images,
        output,
        Frame {
            window,
            rod,
            origin: lens_frame,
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
    /// Map of the water drops and its bounds in pixels, when they use one.
    water: Option<(Rect, Array3<f32>)>,
}

/// The geometry of one Render call, in pixels.
#[derive(Clone, Copy)]
pub(super) struct Frame<'a> {
    /// Output window in full-frame pixel coordinates.
    pub(super) window: Rect,
    /// Region in which the pictures are defined; the frame the renderer's coordinates are defined in.
    pub(super) rod: Rect,
    /// Origin of the renderer's frame coordinates; see `set_frame`.
    pub(super) origin: Rect,
    /// How the colours of the Source and the Output are encoded.
    pub(super) encoding: InputEncoding,
    /// Diagnostics appended to error messages.
    pub(super) context: &'a str,
}
/// Renders the window into `output`. The request is the window grown by the renderer's padding and
/// clamped to the region of definition and to the bounds of the images, so an image a pixel smaller than
/// the padded request still renders the window. Depth outside its own bounds reads as zero. Pictures that the request
/// does not touch are left out.
#[allow(
    clippy::too_many_arguments,
    reason = "the draw step takes the independent host handles, instance state and frame inputs it needs"
)]
pub(super) fn draw(
    suites: &HostSuites,
    effect: OfxImageEffectHandle,
    instance: &mut Instance,
    settings: &Settings,
    pictures: Vec<(Rect, Outcome<Picture<'_>>)>,
    images: LensImages,
    output: &mut Image<'_>,
    frame: Frame<'_>,
) -> Outcome<()> {
    let Frame {
        window,
        rod,
        origin,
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
    let mapped = images
        .water
        .map(|(bounds, map)| renderer.with_water_map(&map, Some(top_down(bounds, origin))))
        .transpose()
        .map_err(|error| Failure::Message(format!("WaterMap image: {error} {context}")))?;
    if let Some(mapped) = &mapped {
        renderer = mapped;
    }
    // The renderer needs pristine source context around the window; see `source_request`.
    let mut request = source_request(
        window,
        rod,
        source_padding(renderer.padding(settings), settings, rod),
        reads_remote_source(settings),
    );
    let pictures = pictures
        .into_iter()
        .filter(|(rod, _)| overlaps(*rod, request))
        .map(|(_, picture)| picture)
        .collect::<Outcome<Vec<_>>>()?;
    for picture in &pictures {
        request = picture
            .limit(request, window)
            .map_err(|error| with_context(error, context))?;
    }
    check_abort(suites, effect)?;
    // Each image goes back to the host as soon as it is read.
    let layers: Vec<Layer> = pictures
        .into_iter()
        .map(|picture| picture.read(request, encoding))
        .collect();
    let turn = take_turn(|| check_abort(suites, effect))?;
    check_abort(suites, effect)?;

    // Frame coordinates follow the CLI `--render-mode striped` split: the layers cover the padded
    // request, and only `render_region` is written.
    let specs = RenderSpecs {
        full_region: top_down(request, origin),
        render_region: top_down(window, origin),
    };
    let empty = (request.height(), request.width(), 4);
    let notice = compile_notice(suites, effect);
    let result = run_until_aborted(
        &turn,
        || {
            notice.update(opendefocus::is_compiling_shaders());
            check_abort(suites, effect)
        },
        || {
            pollster::block_on(render_pictures(
                renderer,
                specs,
                settings.clone(),
                layers,
                images.bokeh,
            ))
        },
    )?
    .map_err(|error| Failure::Message(format!("OpenDefocus render failed: {error} {context}")))?
    .unwrap_or_else(|| Array3::zeros(empty));
    drop(notice);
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

/// Renders `layers`, from back to front. Returns nothing when there is none.
///
/// # Errors
///
/// Returns the error of the renderer.
async fn render_pictures(
    renderer: &OpenDefocusRenderer,
    specs: RenderSpecs,
    settings: Settings,
    mut layers: Vec<Layer>,
    bokeh: Option<Array3<f32>>,
) -> opendefocus::Result<Option<Array3<f32>>> {
    match layers.pop() {
        None => Ok(None),
        // The renderer works in place: the colour input goes in and the rendered result comes out.
        Some(Layer { mut image, depth }) if layers.is_empty() => {
            renderer
                .render_stripe(specs, settings, image.view_mut(), depth, bokeh)
                .await?;
            Ok(Some(image))
        }
        Some(front) => {
            layers.push(front);
            renderer
                .render_layers(specs, settings, layers, bokeh)
                .await
                .map(Some)
        }
    }
}

/// Reads the whole clip called `name` as a top-down RGBA array, whatever window is rendered. An
/// alpha-only clip is spread over all four channels.
fn read_whole(
    suites: &HostSuites,
    clip: OfxImageClipHandle,
    name: &'static str,
    time: OfxTime,
) -> Outcome<(Rect, Array3<f32>)> {
    let image = fetch_image(suites, clip, time, name)?;
    let bounds = image.bounds;
    if bounds.width() == 0 || bounds.height() == 0 {
        return fail(format!("{name} image is empty"));
    }
    let channels = check_image(&image, name, bounds, &[COMPONENTS_RGBA, COMPONENTS_ALPHA])?;
    // SAFETY: the image was fetched in this action, `bounds` is its own bounds, and it is only read.
    let values = unsafe { read_window(&image, bounds, channels) };
    if channels == 4 {
        return Ok((bounds, values));
    }
    let mut rgba = Array3::<f32>::zeros((bounds.height(), bounds.width(), 4));
    for channel in 0..4 {
        rgba.slice_mut(s![.., .., channel])
            .assign(&values.slice(s![.., .., 0]));
    }
    Ok((bounds, rgba))
}
