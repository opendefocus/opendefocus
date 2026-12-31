//! Post effects after the gather: the requested region is rendered widened by the reach of each effect, the water drops,
//! the lateral chromatic aberration and the light scatter run on the GPU, and only the requested region is written back to the
//! caller's image.
use super::{
    Scene,
    blocks::{adaptive_block_pixel_limit, align_down},
    inputs::coc_from_depth,
    plan::FrameGeometry,
    region::{grow_clamped, origin, window},
    render_picture, render_region,
};
use crate::abort::stop_if_aborted;
use crate::datamodel::{
    IVector4, Settings,
    render::{Quality, RenderSpecs},
};
use crate::error::Result;
use crate::parallel::{band_rows, run_all};
use crate::post::{
    Aberration, ScatterPass, alignment,
    water::{self, WaterDrops},
    wet_lens::{self, CaughtLight, WetLens},
};
use crate::runners::WgpuRunner;
use ndarray::{Array2, Array3, ArrayViewMut3, Axis, s};

/// Grains of light that the flares of the wet lens are made of.
const GRAINS: u32 = 6_000_000;
/// The same in Accurate quality.
const ACCURATE_GRAINS: u32 = 16_000_000;

/// Returns the region to render so that the effects of `settings` can act on `requested`: it grows by the reach of the
/// water drops, of the aberration and of every pass,
/// stays inside `full`, and starts on the coarsest texel grid of the global frame, which keeps a ROI or stripe
/// identical to the same pixels of the whole frame.
pub(super) fn widened_region(
    requested: &IVector4,
    full: &IVector4,
    lateral: Option<&Aberration>,
    passes: &[ScatterPass],
    settings: &Settings,
) -> IVector4 {
    let reach = passes.iter().map(ScatterPass::reach).sum::<u32>()
        + lateral.map_or(0, Aberration::reach)
        + water::reach(settings)
        + wet_lens::reach(settings);
    let grown = grow_clamped(requested, i32::try_from(reach).unwrap_or(i32::MAX), full);
    let grid = i32::try_from(
        alignment(passes)
            .max(water::alignment(settings))
            .max(wet_lens::alignment(settings)),
    )
    .unwrap_or(1);
    IVector4 {
        x: align_down(grown.x, grid).max(full.x),
        y: align_down(grown.y, grid).max(full.y),
        ..grown
    }
}

/// Renders `render_specs.render_region` widened by the reach of the effects, runs the water drops of `settings`, the
/// aberration `lateral` and the scatter `passes`, and writes only the requested region into `image`. Pixels outside it keep the source context the caller supplied.
///
/// # Errors
/// Returns an error when the render or the scatter pass fails.
#[allow(
    clippy::too_many_arguments,
    reason = "the render entry point's arguments pass through unchanged"
)]
pub(super) async fn render_post(
    runner: &WgpuRunner,
    render_specs: &RenderSpecs,
    settings: &Settings,
    mut image: ArrayViewMut3<'_, f32>,
    scene: Scene,
    filter: Option<Array3<f32>>,
    max_block_pixels: usize,
    lateral: Option<&Aberration>,
    passes: &[ScatterPass],
) -> Result<()> {
    let requested = render_specs.render_region;
    let widened = widened_region(
        &requested,
        &render_specs.full_region,
        lateral,
        passes,
        settings,
    );
    let specs = RenderSpecs {
        render_region: widened,
        ..*render_specs
    };
    let (rows, columns) = window(&widened, origin(&render_specs.full_region));
    let context = (widened != requested).then(|| {
        image
            .slice(s![rows.clone(), columns.clone(), ..])
            .to_owned()
    });
    let wet = WetLens::new(settings);
    let caught = match &wet {
        Some(wet) => {
            let frame = FrameGeometry::new(render_specs, image.dim())?;
            Some(caught_light(
                wet,
                settings,
                &image,
                scene.depth.as_ref(),
                &frame,
            )?)
        }
        None => None,
    };
    let water = WaterDrops::new(settings).map(|water| {
        let sharp = image
            .slice(s![rows.clone(), columns.clone(), ..])
            .to_owned();
        (water, sharp, filter.clone())
    });
    stop_if_aborted()?;
    render_region(
        runner,
        &specs,
        settings,
        image.view_mut(),
        scene,
        filter,
        max_block_pixels,
    )
    .await?;
    let mut region = image.slice_mut(s![rows, columns, ..]);
    let window_origin = [widened.x, widened.y];
    if let Some((water, sharp, blur_filter)) = water {
        let layer = runner
            .water_layer(&sharp.view(), &water, window_origin)
            .await?;
        let layer = blurred_layer(runner, layer, &widened, settings, blur_filter).await?;
        put_over(&mut region, &layer);
    }
    if let (Some(wet), Some(caught)) = (&wet, caught) {
        let grains = match settings.render.quality() {
            Quality::Accurate => ACCURATE_GRAINS,
            Quality::Unified => GRAINS,
        };
        runner
            .wet_lens(&mut region, wet, window_origin, caught, grains)
            .await?;
    }
    if lateral.is_some() || !passes.is_empty() {
        runner
            .post_process(
                &mut region,
                lateral.map(|aberration| (aberration, window_origin)),
                passes,
            )
            .await?;
    }
    stop_if_aborted()?;
    if let Some(context) = context {
        let (rows, columns) = window(&requested, origin(&widened));
        let scattered = region
            .slice(s![rows.clone(), columns.clone(), ..])
            .to_owned();
        region.assign(&context);
        region.slice_mut(s![rows, columns, ..]).assign(&scattered);
    }
    Ok(())
}

/// Returns the light of `image`, the source that covers `frame`, that the glass with the water `wet` catches. `depth`
/// and `settings` decide how large its bokeh is.
///
/// # Errors
/// Returns an error when depth is required but missing or does not match the frame.
fn caught_light(
    wet: &WetLens,
    settings: &Settings,
    image: &ArrayViewMut3<'_, f32>,
    depth: Option<&Array2<f32>>,
    frame: &FrameGeometry,
) -> Result<CaughtLight> {
    let image = image.view();
    let mut lights = Vec::new();
    if wet.needs_lights() {
        let coc = coc_from_depth(depth.cloned(), settings, frame)?;
        lights = wet.lights(&image, &coc.view(), origin(&frame.image));
    }
    Ok(CaughtLight {
        lights,
        mean: wet_lens::mean(&image),
    })
}

/// Returns the `layer` of the water drops, which covers `region` of the frame, blurred by the bokeh of the lens where
/// `settings` put the drops out of focus. It renders like a flat picture of the drops with their cover as alpha.
///
/// # Errors
/// Returns an error when the render fails.
pub(super) async fn blurred_layer(
    runner: &WgpuRunner,
    mut layer: Array3<f32>,
    region: &IVector4,
    settings: &Settings,
    filter: Option<Array3<f32>>,
) -> Result<Array3<f32>> {
    if let Some(blur) = water::blur_settings(settings) {
        let specs = RenderSpecs {
            full_region: *region,
            render_region: *region,
        };
        let limit = adaptive_block_pixel_limit(runner);
        let filter = filter.map(|image| {
            if water::turns_bokeh(settings) {
                image.slice_move(s![..;-1, ..;-1, ..])
            } else {
                image
            }
        });
        render_picture(runner, &specs, &blur, layer.view_mut(), None, filter, limit).await?;
    }
    Ok(layer)
}

/// Puts the RGB of `layer`, which is multiplied by its alpha, over `picture`, whose alpha stays.
fn put_over(picture: &mut ArrayViewMut3<'_, f32>, layer: &Array3<f32>) {
    let rows = band_rows(picture.dim());
    let bands = picture
        .axis_chunks_iter_mut(Axis(0), rows)
        .zip(layer.axis_chunks_iter(Axis(0), rows))
        .map(|(mut picture, layer)| {
            move || {
                for (mut pixel, drop) in picture.rows_mut().into_iter().zip(layer.rows()) {
                    if drop[3] > 0.0 {
                        for channel in 0..pixel.len().min(3) {
                            pixel[channel] = pixel[channel] * (1.0 - drop[3]) + drop[channel];
                        }
                    }
                }
            }
        })
        .collect();
    run_all(bands);
}
