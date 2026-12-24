//! Renders picture layers from front to back, each cut by the layers in front of it, and composites them.
use super::{
    inputs::{bound_coc, coc_from_depth, validated_max_radius},
    plan::FrameGeometry,
    region::{origin, window},
    render_picture,
};
use crate::datamodel::{Settings, render::RenderSpecs};
use crate::error::Result;
use crate::layer::{Layer, put_over};
use crate::runners::{
    WgpuRunner,
    adaptive::{FrontLayer, Fronts},
};
use ndarray::{Array3, ArrayViewMut3, Axis, s};
use std::sync::Arc;

/// Index of the alpha channel.
const ALPHA: usize = 3;

/// Renders `layers`, from back to front, and writes `render_specs.render_region` of the composite into `image`.
///
/// An "over" is exact where a layer in front or the layer behind it is sharp, because all rays of a pixel then meet the
/// same point of it. Where both are blurred, every ray behind the front layer is tested on its own, and the layer behind
/// is normalised by the rays that remain, so that the "over" dims it by the part that is covered.
///
/// # Errors
/// Returns an error when the settings are invalid or GPU work fails.
pub(super) async fn render(
    runner: &WgpuRunner,
    render_specs: &RenderSpecs,
    settings: &Settings,
    image: &mut ArrayViewMut3<'_, f32>,
    layers: Vec<Layer>,
    filter: Option<Array3<f32>>,
    max_block_pixels: usize,
) -> Result<()> {
    let frame = FrameGeometry::new(render_specs, image.dim())?;
    let max_radius = validated_max_radius(settings)?;
    let mut behind = settings.clone();
    behind.non_uniform.eclipsed_bokeh = false;
    let mut fronts: Vec<Arc<FrontLayer>> = Vec::new();
    let mut composite: Option<Array3<f32>> = None;
    for Layer { image, depth } in layers.into_iter().rev() {
        if image.iter().all(|value| *value == 0.0) {
            continue;
        }
        let coc = bound_coc(coc_from_depth(depth.clone(), settings, &frame)?, max_radius);
        let front = FrontLayer::new(image.index_axis(Axis(2), ALPHA).to_owned(), coc);
        let cut = composite.as_ref().filter(|_| !fronts.is_empty());
        let cut = cut.map(|composite| {
            runner.with_fronts(Fronts {
                layers: fronts.clone(),
                open: composite
                    .index_axis(Axis(2), ALPHA)
                    .mapv(|alpha| (1.0 - alpha).clamp(0.0, 1.0)),
                origin: origin(&frame.image),
            })
        });
        let mut picture = image;
        render_picture(
            cut.as_ref().unwrap_or(runner),
            render_specs,
            if cut.is_some() { &behind } else { settings },
            picture.view_mut(),
            depth,
            filter.clone(),
            max_block_pixels,
        )
        .await?;
        if let Some(composite) = &composite {
            put_over(composite, &mut picture);
        }
        composite = Some(picture);
        fronts.extend(front.map(Arc::new));
    }
    let (rows, columns) = window(&frame.requested, origin(&frame.full));
    let mut target = image.slice_mut(s![rows.clone(), columns.clone(), ..]);
    match composite {
        Some(composite) => target.assign(&composite.slice(s![rows, columns, ..])),
        None => target.fill(0.0),
    }
    Ok(())
}
