//! Draws the views that show the lens in place of the shot: the bokeh alone, and the points of light of the bokeh grid,
//! which the normal render then blurs.
use ndarray::{Array2, Array3, ArrayViewMut3, s};

use super::{inputs::coc_from_depth, plan::FrameGeometry};
use crate::{
    WgpuRunner,
    convolve_settings::pixel_aspect_scale,
    datamodel::{
        Settings,
        bokeh_creator::{self, FilterType},
        render::FilterMode,
    },
    error::{Error, Result},
    renders::resize::{ResizeFilter, resize_to_resolution},
    view::{Grid, grid_radius},
};

/// Share of the frame that the bokeh fills along its tightest side.
const BOKEH_SHARE: f32 = 0.9;

/// Returns the image and the CoC of the bokeh grid in the full region of `frame`: points of light on opaque black, at the
/// one blur size that `settings` (from `view::resolved`) name, with field curvature and focus tilt.
///
/// # Errors
/// Returns an error when the CoC does not fit the frame.
pub(super) fn grid_source(
    settings: &Settings,
    frame: &FrameGeometry,
) -> Result<(Array3<f32>, Array2<f32>)> {
    let shape = (frame.height, frame.width);
    let flat = Array2::from_elem(shape, grid_radius(settings));
    let coc = coc_from_depth(Some(flat), settings, frame)?;
    let grid = Grid::new(settings);
    let mut image = Array3::zeros((frame.height, frame.width, 4));
    image.slice_mut(s![.., .., 3]).fill(1.0);
    let limit = settings.defocus.get_max_size();
    for [x, y] in grid.positions() {
        let inside = x >= frame.full.x && x < frame.full.z && y >= frame.full.y && y < frame.full.w;
        if inside {
            let at = [(y - frame.full.y) as usize, (x - frame.full.x) as usize];
            let light = grid.light(coc[at].abs().min(limit));
            image.slice_mut(s![at[0], at[1], ..3]).fill(light);
        }
    }
    Ok((image, coc))
}

/// Draws the bokeh shape in the middle of the frame, as large as fits, into the requested region of `image`. The rest of
/// the region is cleared.
///
/// # Errors
/// Returns `NoFilterProvided` without the image of an image bokeh, and an error when it cannot be resized or GPU work
/// fails.
pub(super) async fn render_bokeh(
    runner: &WgpuRunner,
    settings: &Settings,
    frame: &FrameGeometry,
    image: &mut ArrayViewMut3<'_, f32>,
    filter: Option<Array3<f32>>,
) -> Result<()> {
    let resolution = &settings.render.resolution;
    let aspect = pixel_aspect_scale(settings.defocus.circle_of_confusion.pixel_aspect);
    let sides = [
        resolution.x as f32 * aspect[0],
        resolution.y as f32 * aspect[1],
    ];
    let shape = match filter {
        _ if settings.render.filter.mode() != FilterMode::Image => {
            let side = (sides[0].min(sides[1]) * BOKEH_SHARE).max(1.0) as usize;
            let mut shape = Array3::zeros((side, side, 4));
            runner
                .render_preview(&shape_settings(settings), shape.view_mut(), None)
                .await?;
            shape
        }
        Some(shape) => shape,
        None => return Err(Error::NoFilterProvided),
    };
    let (height, width, channels) = shape.dim();
    let fit = (sides[0] / width as f32).min(sides[1] / height as f32) * BOKEH_SHARE;
    let size = if settings.render.filter.mode() == FilterMode::Image {
        [width as f32 * fit, height as f32 * fit]
    } else {
        [width as f32, height as f32]
    };
    let drawn = [0, 1].map(|axis| (size[axis] / aspect[axis]).round().max(1.0) as usize);
    let shape = if drawn == [width, height] {
        shape
    } else {
        resize_to_resolution(
            &shape.view(),
            glam::USizeVec2::from(drawn),
            ResizeFilter::Mitchell,
        )?
    };
    let corner = [
        (resolution.x as i32 - drawn[0] as i32) / 2,
        (resolution.y as i32 - drawn[1] as i32) / 2,
    ];
    for y in frame.requested.y..frame.requested.w {
        for x in frame.requested.x..frame.requested.z {
            let (row, column) = (y - corner[1], x - corner[0]);
            let inside =
                (0..drawn[1] as i32).contains(&row) && (0..drawn[0] as i32).contains(&column);
            for channel in 0..frame.channels {
                let at = [
                    (y - frame.image.y) as usize,
                    (x - frame.image.x) as usize,
                    channel,
                ];
                image[at] = if inside && channel < channels {
                    shape[[row as usize, column as usize, channel]].max(0.0)
                } else {
                    0.0
                };
            }
        }
    }
    Ok(())
}

/// Returns the settings that draw the shape of `settings` alone. The simple filter has none, so an even disc stands in.
fn shape_settings(settings: &Settings) -> Settings {
    let mut shape = settings.clone();
    if shape.render.filter.mode() == FilterMode::Simple {
        shape.bokeh = bokeh_creator::Settings {
            radius: 1.0,
            ring_color: 1.0,
            inner_color: 1.0,
            ring_size: 0.0,
            outer_blur: 0.0,
            inner_blur: 0.0,
            aspect_ratio: 1.0,
            ..bokeh_creator::Settings::default()
        };
        shape.bokeh.set_filter_type(FilterType::Disc);
        shape.bokeh.noise.intensity = 0.0;
        shape.bokeh.rings.intensity = 0.0;
    }
    shape.render.filter.mode = FilterMode::BokehCreator.into();
    shape.render.filter.preview = true;
    shape
}
