//! Renders a frame through the adaptive pipeline, splitting it into blocks when the frame exceeds the per-operation budget.
#[cfg(test)]
/// Hardware tests of non-square apertures.
mod aperture_aspect_tests;
#[cfg(test)]
/// Hardware test of Fast highlights behind a generated aperture.
mod aperture_highlight_tests;
#[cfg(test)]
/// Hardware test of axial aberration on a uniform surface crossing focus.
mod axial_flat_tests;
#[cfg(test)]
mod block_tests;
/// Block-wise executor: cores with halo, rendered one after the other.
mod blocked;
/// Block planning helpers for the adaptive renderer.
mod blocks;
#[cfg(test)]
/// Hardware tests of the range of the catseye and of the iris.
mod catseye_range_tests;
#[cfg(test)]
/// Hardware tests of coma.
mod coma_tests;
#[cfg(test)]
/// Hardware test of the background continuation's end behind a defocused near layer.
mod continuation_tests;
#[cfg(test)]
/// Hardware test of highlight energy in Fast's Depth mode.
mod depth_energy_tests;
/// Exact full-resolution gather of the regions that Fast's half-size render gets wrong.
mod exact_regions;
#[cfg(test)]
/// Hardware tests of field curvature.
mod focus_shape_tests;
/// Extension of a frame past its edges.
mod frame_edge;
/// Half-resolution path of the Fast quality.
mod half;
/// Gain on the highlights of the source before the blur.
mod highlight_boost;
/// Preparation of the CoC, aperture and RGBA inputs.
mod inputs;
#[cfg(test)]
/// Hardware test of the edge of a blurred lamp.
mod lamp_edge_tests;
#[cfg(test)]
/// Hardware tests of lateral chromatic aberration.
mod lateral_tests;
/// Several picture layers, each cut by those in front of it.
mod layers;
#[cfg(test)]
/// Hardware tests of several picture layers.
mod layers_tests;
#[cfg(test)]
/// Hardware tests of the centre of the lens effects.
mod lens_centre_tests;
#[cfg(test)]
/// Hardware tests of lens dirt.
mod lens_dirt_tests;
#[cfg(test)]
/// Hardware tests of Gamma of the lens effects.
mod lens_gamma_tests;
/// The bokeh alone and the bokeh grid.
mod lens_view;
#[cfg(test)]
/// Hardware tests of the views that show the lens.
mod lens_view_tests;
#[cfg(test)]
/// Hardware test of the cuts on the other side of focus.
mod mirror_tests;
#[cfg(test)]
/// Hardware tests of the onion rings of the generated bokeh.
mod onion_ring_tests;
#[cfg(test)]
/// Hardware tests of the source padding and the alpha range on random scenes.
mod padding_tests;
/// Request validation and the choice between blocks and the astigmatic stream.
mod plan;
/// Water drops, lateral chromatic aberration, diffusion and bloom after the gather.
mod post;
#[cfg(test)]
/// Hardware tests of the halo kernel.
mod post_kernel_tests;
#[cfg(test)]
/// Hardware tests of diffusion and bloom.
mod post_tests;
/// Rectangle maths and window copies.
mod region;
#[cfg(test)]
/// Tests for the adaptive render path.
mod render_tests;
mod scatter;
#[cfg(test)]
/// Hardware tests of shimmer.
mod shimmer_tests;
#[cfg(test)]
/// Hardware tests of sharp silhouettes over a blurred background.
mod silhouette_tests;
#[cfg(test)]
/// Hardware tests of spherical aberration.
mod spherical_tests;
/// Streamed executor for astigmatic frames that exceed the block limits.
mod streamed;
#[cfg(test)]
/// Hardware tests of the map of the water drops.
mod water_map_tests;
#[cfg(test)]
/// Hardware tests of water drops.
mod water_tests;
#[cfg(test)]
/// Hardware tests of the wet lens.
mod wet_lens_tests;

use crate::abort::stop_if_aborted;
use crate::datamodel::{
    Settings,
    defocus::DefocusMode,
    post::WaterMap,
    render::{RenderSpecs, ResultMode},
};
use crate::layer::Layer;
use crate::{
    error::Result,
    is_bokeh_filter_preview,
    post::{vignetting::Vignetting, water::WaterDrops, wet_lens::WetLens},
    renders::resize::MipmapBuffer,
    runners::{Turn, WgpuRunner},
    validate_adaptive_settings,
    worker::adaptive_preview::render_adaptive_preview,
};
use blocked::render_blocks;
use blocks::adaptive_block_pixel_limit;
use glam::UVec2;
use inputs::{
    aperture_resolution, bound_coc, build_aperture, coc_from_depth, rgba_from_image,
    validated_max_radius,
};
use ndarray::{Array2, Array3, ArrayViewMut3};
use plan::{DeviceLimits, FrameGeometry, RenderPlan, Strategy, plan_render};
use streamed::render_streamed;

/// Bytes of GPU storage the preparation stage needs per source pixel: its largest per-pixel binding, 13 floats.
const ADAPTIVE_PREPARE_BYTES_PER_PIXEL: u64 = 13 * 4;
/// Pixel count of the CPU reference frame used by block-split tests.
#[cfg(test)]
const CPU_REFERENCE_FRAME_PIXELS: usize = 2_400_000;
/// Edge length in pixels of a classifier and gather tile. Block cores align to this grid.
const ADAPTIVE_TILE_SIZE: i32 = 16;
/// Halo in pixels around a region whose focus is repaired. Focus repair writes up to three pixels from a
/// crossing and reads its endpoints four pixels away, so those neighbours are gathered too.
const FOCUS_REPAIR_HALO: i32 = 7;

/// Read-only state shared by the block and streamed executors.
struct RenderContext<'a> {
    /// Runner that owns the device.
    runner: &'a WgpuRunner,
    /// Validated render settings.
    settings: &'a Settings,
    /// Decisions made before rendering.
    plan: &'a RenderPlan,
    /// Aperture texture with mips, or `None` for the simple disc.
    aperture: Option<&'a MipmapBuffer>,
    /// Aperture resolution passed to the lens settings.
    filter_resolution: UVec2,
    /// 8 px cells of the frame, from its full-region origin, that the gather writes; `None` writes every pixel.
    gather_cells: Option<&'a exact_regions::GatherCells>,
    /// When the render may submit its GPU stages.
    turn: Turn,
}

/// Where the picture that is rendered lies.
struct Scene {
    /// Depth of the picture.
    depth: Option<Array2<f32>>,
    /// The layers that the picture is made of, from back to front, or nothing when it is a single one.
    layers: Vec<Layer>,
}

/// Full-frame source data an executor renders from.
struct SourceFrame {
    /// Source image as RGBA.
    rgba: Array3<f32>,
    /// CoC clamped to the maximum radius.
    coc: Array2<f32>,
}

/// Render a frame through the shared adaptive pipeline. `image` covers
/// `render_specs.full_region`; only `render_specs.render_region` is written.
///
/// # Errors
/// Returns an error when the render inputs are invalid, a block cannot be planned, or GPU work fails.
pub(crate) async fn render(
    runner: &WgpuRunner,
    render_specs: &RenderSpecs,
    settings: &Settings,
    image: ArrayViewMut3<'_, f32>,
    depth: Option<Array2<f32>>,
    filter: Option<Array3<f32>>,
) -> Result<()> {
    render_with_block_limit(
        runner,
        render_specs,
        settings,
        image,
        depth,
        filter,
        adaptive_block_pixel_limit(runner),
    )
    .await
}

/// Renders `layers`, from back to front, into the picture `flat` that they add up to without defocus. As in [`render`],
/// only the render region is written.
///
/// # Errors
/// Returns an error when the render inputs are invalid, a block cannot be planned, or GPU work fails.
pub(crate) async fn render_layers(
    runner: &WgpuRunner,
    render_specs: &RenderSpecs,
    settings: &Settings,
    flat: Layer,
    mut layers: Vec<Layer>,
    filter: Option<Array3<f32>>,
) -> Result<Array3<f32>> {
    // One blur for the whole picture is the blur of the picture.
    if layers.len() == 1 || settings.defocus.defocus_mode() == DefocusMode::Twod {
        layers.clear();
    }
    let Layer { mut image, depth } = flat;
    render_scene(
        runner,
        render_specs,
        settings,
        image.view_mut(),
        Scene { depth, layers },
        filter,
        adaptive_block_pixel_limit(runner),
    )
    .await?;
    Ok(image)
}

/// Renders with an explicit per-block pixel limit. [`render`] passes the device limit, so smaller limits split the frame into more blocks.
/// # Errors
/// Returns an error when the render inputs are invalid or GPU work fails.
async fn render_with_block_limit(
    runner: &WgpuRunner,
    render_specs: &RenderSpecs,
    settings: &Settings,
    image: ArrayViewMut3<'_, f32>,
    depth: Option<Array2<f32>>,
    filter: Option<Array3<f32>>,
    max_block_pixels: usize,
) -> Result<()> {
    let scene = Scene {
        depth,
        layers: Vec::new(),
    };
    render_scene(
        runner,
        render_specs,
        settings,
        image,
        scene,
        filter,
        max_block_pixels,
    )
    .await
}

/// Renders `scene`, whose picture is `image`, with blocks of at most `max_block_pixels`.
/// Vignetting is the last of the post effects and darkens the finished pixels.
/// # Errors
/// Returns an error when the render inputs are invalid or GPU work fails.
async fn render_scene(
    runner: &WgpuRunner,
    render_specs: &RenderSpecs,
    settings: &Settings,
    mut image: ArrayViewMut3<'_, f32>,
    scene: Scene,
    filter: Option<Array3<f32>>,
    max_block_pixels: usize,
) -> Result<()> {
    let settings = &*crate::view::resolved(settings);
    if settings.non_uniform.lens_dirt.enable && !runner.has_lens_dirt() {
        return Err(crate::error::Error::NoLensDirtProvided);
    }
    let water = &settings.post.water_drops;
    if water.enable && water.map() != WaterMap::None && !runner.has_water_map() {
        return Err(crate::error::Error::NoWaterMapProvided);
    }
    runner.compile_effects_ahead(settings);
    render_effects(
        runner,
        render_specs,
        settings,
        image.view_mut(),
        scene,
        filter,
        max_block_pixels,
    )
    .await?;
    if let Some(vignetting) = Vignetting::new(settings) {
        let requested = &render_specs.render_region;
        let (rows, columns) = region::window(requested, region::origin(&render_specs.full_region));
        vignetting.apply(
            &mut image.slice_mut(ndarray::s![rows, columns, ..]),
            [requested.x, requested.y],
        );
    }
    Ok(())
}

/// Renders the frame with every effect but vignetting. When water drops, a wet lens, lateral chromatic aberration,
/// diffusion or bloom are enabled, they run after the gather; otherwise the render is unchanged.
/// # Errors
/// Returns an error when the render inputs are invalid or GPU work fails.
async fn render_effects(
    runner: &WgpuRunner,
    render_specs: &RenderSpecs,
    settings: &Settings,
    image: ArrayViewMut3<'_, f32>,
    scene: Scene,
    filter: Option<Array3<f32>>,
    max_block_pixels: usize,
) -> Result<()> {
    let passes = crate::post::scatter_passes(settings);
    let lateral = crate::post::Aberration::new(settings);
    if passes.is_empty()
        && lateral.is_none()
        && WaterDrops::new(settings).is_none()
        && WetLens::new(settings).is_none()
    {
        return render_region(
            runner,
            render_specs,
            settings,
            image,
            scene,
            filter,
            max_block_pixels,
        )
        .await;
    }
    post::render_post(
        runner,
        render_specs,
        settings,
        image,
        scene,
        filter,
        max_block_pixels,
        lateral.as_ref(),
        &passes,
    )
    .await
}

/// Renders `render_specs.render_region` of `image` without any post effect.
/// # Errors
/// Returns an error when the render inputs are invalid or GPU work fails.
async fn render_region(
    runner: &WgpuRunner,
    render_specs: &RenderSpecs,
    settings: &Settings,
    mut image: ArrayViewMut3<'_, f32>,
    scene: Scene,
    filter: Option<Array3<f32>>,
    max_block_pixels: usize,
) -> Result<()> {
    // The views that show the lens or the focus have no layers.
    let has_layers = !scene.layers.is_empty()
        && settings.render.result_mode() == ResultMode::Result
        && !is_bokeh_filter_preview(settings);
    if !has_layers {
        let depth = scene.depth;
        return render_picture(
            runner,
            render_specs,
            settings,
            image,
            depth,
            filter,
            max_block_pixels,
        )
        .await;
    }
    layers::render(
        runner,
        render_specs,
        settings,
        &mut image,
        scene.layers,
        filter,
        max_block_pixels,
    )
    .await
}

/// Renders `render_specs.render_region` of the single picture `image`, which any layers in front that `runner` knows
/// cut.
/// # Errors
/// Returns an error when the render inputs are invalid or GPU work fails.
async fn render_picture(
    runner: &WgpuRunner,
    render_specs: &RenderSpecs,
    settings: &Settings,
    mut image: ArrayViewMut3<'_, f32>,
    depth: Option<Array2<f32>>,
    filter: Option<Array3<f32>>,
    max_block_pixels: usize,
) -> Result<()> {
    if is_bokeh_filter_preview(settings) {
        render_adaptive_preview(runner, settings, image.view_mut(), None).await?;
        return Ok(());
    }
    validate_adaptive_settings(settings)?;
    let frame = FrameGeometry::new(render_specs, image.dim())?;
    if settings.render.result_mode() == ResultMode::Bokeh {
        return lens_view::render_bokeh(runner, settings, &frame, &mut image, filter).await;
    }
    let (rgba, coc) = if settings.render.result_mode() == ResultMode::BokehGrid {
        lens_view::grid_source(settings, &frame)?
    } else {
        (
            rgba_from_image(&image.view())?,
            coc_from_depth(depth, settings, &frame)?,
        )
    };
    if render_adaptive_preview(runner, settings, image.view_mut(), Some(coc.view())).await? {
        return Ok(());
    }
    stop_if_aborted()?;
    let mut source = SourceFrame { rgba, coc };
    highlight_boost::apply(settings, &mut source)?;
    let (frame, source) =
        frame_edge::extend(frame, source, settings, validated_max_radius(settings)?);
    stop_if_aborted()?;
    if half::applies(settings, &frame, &source.coc) {
        return exact_regions::render_fast(
            runner,
            settings,
            frame,
            &mut image,
            source,
            filter,
            max_block_pixels,
        )
        .await;
    }
    render_planned(
        runner,
        settings,
        frame,
        &mut image,
        source,
        filter,
        max_block_pixels,
        Turn::Alone,
    )
    .await
}

/// Plans and renders `source` at its own resolution, writing the requested region of `frame` into `image`. Blocks submit
/// their GPU stages on `turn`.
///
/// # Errors
/// Returns an error when the settings are invalid, a block cannot be planned, or GPU work fails.
async fn render_planned(
    runner: &WgpuRunner,
    settings: &Settings,
    frame: FrameGeometry,
    image: &mut ArrayViewMut3<'_, f32>,
    source: SourceFrame,
    filter: Option<Array3<f32>>,
    max_block_pixels: usize,
    turn: Turn,
) -> Result<()> {
    let max_radius = validated_max_radius(settings)?;
    let source = SourceFrame {
        coc: bound_coc(source.coc, max_radius),
        ..source
    };
    let limits = DeviceLimits::of(runner);
    let plan = plan_render(frame, settings, max_radius, limits, max_block_pixels)?;
    let aperture = build_aperture(runner, filter, settings)?;
    let context = RenderContext {
        runner,
        settings,
        plan: &plan,
        aperture: aperture.as_deref(),
        filter_resolution: aperture_resolution(aperture.as_deref(), settings),
        gather_cells: None,
        turn,
    };
    match plan.strategy {
        Strategy::Streamed => render_streamed(&context, image, source).await,
        Strategy::Blocks(blocks) => render_blocks(&context, blocks, image, &source).await,
    }
}
