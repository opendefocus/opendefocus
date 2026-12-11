//! Post effects after the gather: the requested region is rendered widened by the reach of each effect, the lateral
//! chromatic aberration and the light scatter run on the GPU, and only the requested region is written back to the
//! caller's image.
use super::{
    blocks::align_down,
    region::{grow_clamped, origin, window},
    render_region,
};
use crate::datamodel::{IVector4, Settings, render::RenderSpecs};
use crate::error::Result;
use crate::post::{Aberration, ScatterPass, alignment};
use crate::runners::WgpuRunner;
use ndarray::{Array2, Array3, ArrayViewMut3, s};

/// Returns the region to render so that the effects can act on `requested`: it grows by the reach of the aberration
/// and of every pass,
/// stays inside `full`, and starts on the coarsest texel grid of the global frame, which keeps a ROI or stripe
/// identical to the same pixels of the whole frame.
pub(super) fn widened_region(
    requested: &IVector4,
    full: &IVector4,
    lateral: Option<&Aberration>,
    passes: &[ScatterPass],
) -> IVector4 {
    let reach =
        passes.iter().map(ScatterPass::reach).sum::<u32>() + lateral.map_or(0, Aberration::reach);
    let grown = grow_clamped(requested, i32::try_from(reach).unwrap_or(i32::MAX), full);
    let grid = i32::try_from(alignment(passes)).unwrap_or(1);
    IVector4 {
        x: align_down(grown.x, grid).max(full.x),
        y: align_down(grown.y, grid).max(full.y),
        ..grown
    }
}

/// Renders `render_specs.render_region` widened by the reach of the effects, runs the aberration `lateral` and the
/// scatter `passes`, and writes only the requested region into `image`. Pixels outside it keep the source context the caller supplied.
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
    depth: Option<Array2<f32>>,
    filter: Option<Array3<f32>>,
    max_block_pixels: usize,
    lateral: Option<&Aberration>,
    passes: &[ScatterPass],
) -> Result<()> {
    let requested = render_specs.render_region;
    let widened = widened_region(&requested, &render_specs.full_region, lateral, passes);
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
    render_region(
        runner,
        &specs,
        settings,
        image.view_mut(),
        depth,
        filter,
        max_block_pixels,
    )
    .await?;
    let mut region = image.slice_mut(s![rows, columns, ..]);
    let window_origin = [widened.x, widened.y];
    runner
        .post_process(
            &mut region,
            lateral.map(|aberration| (aberration, window_origin)),
            passes,
        )
        .await?;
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
