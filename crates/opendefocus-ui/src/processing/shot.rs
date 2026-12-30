//! Renders the parts of one shot: a draft from smaller inputs, or tiles at full size.

use super::{
    Output, Rendered,
    drafts::{Level, draft_settings},
    preview,
    threads::fill_rows,
    tiles,
};
use anyhow::Result;
use ndarray::{Array2, Array3, ArrayView3, Axis, s};
use opendefocus::{
    OpenDefocusRenderer,
    datamodel::{IVector4, Settings, render::RenderSpecs},
};
use std::time::Duration;
use web_time::Instant;

/// Everything that a render of the loaded image needs.
pub(super) struct Shot<'a> {
    /// Renderer with the images that it keeps.
    pub(super) renderer: &'a OpenDefocusRenderer,
    /// Source image as height x width x 4 RGBA.
    pub(super) image: &'a Array3<f32>,
    /// Depth map of the size of `image`, in Depth mode.
    pub(super) depth: Option<&'a Array2<f32>>,
    /// Bokeh filter image, when the filter mode uses one.
    pub(super) filter: Option<&'a Array3<f32>>,
    /// Render settings, with the size of `image` as the resolution.
    pub(super) settings: Settings,
    /// Whether `image` holds linear light.
    pub(super) linear: bool,
    /// Time spent creating the renderer.
    pub(super) initialization: Duration,
    /// Name of the device that renders.
    pub(super) device: &'a str,
}

impl Shot<'_> {
    /// Returns the tiles of `region`, nearest to the pixel `from` first. An effect that reads the whole frame for every
    /// part gives a single one.
    pub(super) fn tiles(&self, region: &IVector4, from: [i32; 2]) -> Vec<IVector4> {
        if self.renderer.stripe_height(&self.settings) >= self.settings.render.resolution.y {
            return vec![*region];
        }
        let quality = self.settings.render.get_quality();
        let padding = i32::try_from(self.renderer.padding(&self.settings)).unwrap_or(i32::MAX);
        tiles::tiles(region, quality, padding, from)
    }

    /// Renders `region` from `level`, the inputs at a `factor` smaller size.
    ///
    /// # Errors
    ///
    /// Returns an error if rendering fails.
    pub(super) async fn render_draft(
        &self,
        level: &Level,
        factor: usize,
        region: IVector4,
    ) -> Result<Output> {
        let start = Instant::now();
        let (height, width, _) = level.image.dim();
        let settings = draft_settings(&self.settings, factor, (width, height));
        let scale = factor as i32;
        let small = IVector4 {
            x: region.x / scale,
            y: region.y / scale,
            z: (region.z + scale - 1) / scale,
            w: (region.w + scale - 1) / scale,
        };
        // Direct maps hold the blur itself, in pixels of the full size.
        let depth_scale = if settings.defocus.use_direct_math {
            1.0 / factor as f32
        } else {
            1.0
        };
        let depth = self.depth.and(level.depth.as_ref());
        let depth = depth.map(|depth| (depth, depth_scale));
        let Some(pixels) = self.render(&settings, &level.image, depth, &small).await? else {
            return Ok(Output::Cancelled);
        };
        let preview = preview(&pixels, self.linear)?;
        Ok(Output::Render(Rendered {
            preview,
            region: IVector4 {
                x: small.x * scale,
                y: small.y * scale,
                z: small.z * scale,
                w: small.w * scale,
            },
            requested: region,
            progress: 1.0,
            elapsed: start.elapsed(),
            initialization: self.initialization,
            device: self.device.to_owned(),
        }))
    }

    /// Renders `tiles`, which make up `requested`. All but the last go to `update`, and the last is returned.
    ///
    /// # Errors
    ///
    /// Returns an error if rendering fails or `update` does.
    pub(super) async fn render_tiles(
        &self,
        tiles: &[IVector4],
        requested: IVector4,
        mut update: impl FnMut(Output) -> Result<()>,
    ) -> Result<Output> {
        let mut elapsed = Duration::ZERO;
        let mut last = Output::Cancelled;
        for (index, &region) in tiles.iter().enumerate() {
            if index > 0 {
                update(last)?;
            }
            let start = Instant::now();
            let depth = self.depth.map(|depth| (depth, 1.0));
            let Some(pixels) = self
                .render(&self.settings, self.image, depth, &region)
                .await?
            else {
                return Ok(Output::Cancelled);
            };
            elapsed += start.elapsed();
            last = Output::Render(Rendered {
                preview: preview(&pixels, self.linear)?,
                region,
                requested,
                progress: (index + 1) as f32 / tiles.len() as f32,
                elapsed,
                initialization: self.initialization,
                device: self.device.to_owned(),
            });
        }
        Ok(last)
    }

    /// Renders `region` of `image` and returns its pixels, or `None` when the abort flag was raised.
    ///
    /// The values of `depth` are multiplied by the number beside it.
    ///
    /// # Errors
    ///
    /// Returns an error if rendering fails.
    async fn render(
        &self,
        settings: &Settings,
        image: &Array3<f32>,
        depth: Option<(&Array2<f32>, f32)>,
        region: &IVector4,
    ) -> Result<Option<Array3<f32>>> {
        // The viewer raises the abort flag only to drop a stale render, so stopping is not an error.
        if opendefocus::abort::get_aborted() {
            return Ok(None);
        }
        let (width, height) = (image.dim().1 as i32, image.dim().0 as i32);
        let padding = self
            .renderer
            .padding(settings)
            .min(width.max(height) as u32) as i32;
        let full_region = IVector4 {
            x: region.x.saturating_sub(padding).max(0),
            y: region.y.saturating_sub(padding).max(0),
            z: region.z.saturating_add(padding).min(width),
            w: region.w.saturating_add(padding).min(height),
        };
        let (rows, columns) = (full_region.y..full_region.w, full_region.x..full_region.z);
        let mut pixels = copied(&image.slice(s![rows.clone(), columns.clone(), ..]));
        if opendefocus::abort::get_aborted() {
            return Ok(None);
        }
        let depth = depth.map(|(depth, scale)| {
            let mut depth = depth.slice(s![rows, columns]).to_owned();
            if scale < 1.0 {
                depth *= scale;
            }
            depth
        });
        let rendered = self
            .renderer
            .render_stripe(
                RenderSpecs {
                    full_region,
                    render_region: *region,
                },
                settings.clone(),
                pixels.view_mut(),
                depth,
                self.filter.cloned(),
            )
            .await;
        if let Err(error) = rendered {
            if opendefocus::abort::get_aborted() {
                return Ok(None);
            }
            anyhow::bail!("{error}");
        }
        Ok(Some(pixels.slice_move(s![
            region.y - full_region.y..region.w - full_region.y,
            region.x - full_region.x..region.z - full_region.x,
            ..
        ])))
    }
}

/// Returns a copy of `pixels`, made on the available threads: one alone took about 30 ms for a 4K picture.
fn copied(pixels: &ArrayView3<'_, f32>) -> Array3<f32> {
    let mut copy = Array3::zeros(pixels.dim());
    let length = pixels.dim().1 * pixels.dim().2;
    if let Some(items) = copy.as_slice_mut() {
        fill_rows(items, length, |y, row| {
            for (item, value) in row.iter_mut().zip(pixels.index_axis(Axis(0), y)) {
                *item = *value;
            }
        });
    }
    copy
}
