//! Prepared layers as a gather takes them: on the GPU, with the summary that the host needs of them. After a preparation
//! `adaptive_summary.wgsl` computes that summary, because reading the layers back took longer than anything the host does
//! with them.
use super::{WgpuRunner, recorder::PassRecorder};
use crate::error::{Error, Result};
use crate::runners::adaptive::{
    LayerSummary, PIXELS_PER_WORD, PreparedLayers, TileSummary, tile_grid,
};
use ndarray::Array3;
use std::borrow::Cow;

/// Tile edge length in pixels.
const TILE_SIZE: i32 = 16;
/// Words of `crossings` and rows that one workgroup of the pixel pass covers.
const PIXEL_WORKGROUP: [u32; 2] = [4, 8];

#[derive(Clone, Debug)]
/// The two passes that summarize prepared layers.
pub(super) struct SummaryPipelines {
    /// Reach and counts per tile.
    tiles: wgpu::ComputePipeline,
    /// Focus crossings and silhouette distances per pixel.
    pixels: wgpu::ComputePipeline,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
/// Uniform `Params` of the summary shader.
struct SummaryParams {
    /// Width and height of the frame.
    size: [u32; 2],
    /// Columns and rows of tiles.
    tiles: [u32; 2],
    /// Position of the frame in its first tile.
    origin: [u32; 2],
    /// Radius at which discs are capped.
    max_radius: f32,
    /// Unused.
    padding: u32,
}

/// Prepared layers of a frame on the GPU.
pub(crate) struct GatherLayers<'a> {
    /// Width and height of the frame in pixels.
    pub(super) size: (u32, u32),
    /// The layer pixels, in the layout of [`AdaptiveLayerPixel`](crate::runners::adaptive::AdaptiveLayerPixel).
    pub(super) pixels: wgpu::Buffer,
    /// Distance of every near pixel to its silhouette, negative without one.
    pub(super) edge_distances: wgpu::Buffer,
    /// The source colour of the layers, as RGBA.
    pub(super) color: wgpu::Buffer,
    /// What the host needs to know about the layers.
    pub(super) summary: LayerSummary,
    /// The layers on the host, which the near map of eclipsed bokeh is built from.
    pub(super) host: Option<Cow<'a, PreparedLayers>>,
}

/// Summary that a recorded pass copies for reading back, available once its submission completes.
pub(super) struct PendingSummary {
    /// Mappable copy of the tiles, followed by the crossings.
    staging: wgpu::Buffer,
    /// Bytes of the tiles.
    tile_bytes: u64,
    /// Width and height of the frame.
    size: [usize; 2],
    /// Position of the frame in its first tile.
    tile_origin: glam::UVec2,
    /// Silhouette distances for the gather.
    pub(super) edge_distances: wgpu::Buffer,
    /// Completes when the copy is mapped.
    receiver: futures_channel::oneshot::Receiver<std::result::Result<(), wgpu::BufferAsyncError>>,
}

impl PendingSummary {
    /// Waits for the mapping and returns the summary with the buffer of the silhouette distances. The submission that
    /// copies it must have been made.
    ///
    /// # Errors
    /// Returns an error when the mapping fails.
    pub(super) async fn read(self) -> Result<(LayerSummary, wgpu::Buffer)> {
        self.receiver.await??;
        let view = self.staging.slice(..).get_mapped_range()?;
        let (tiles, crossings) = view.split_at(self.tile_bytes as usize);
        let summary = LayerSummary {
            size: self.size,
            tile_origin: self.tile_origin,
            tiles: bytemuck::cast_slice::<_, TileSummary>(tiles).to_vec(),
            crossings: bytemuck::cast_slice(crossings).to_vec(),
        };
        drop(view);
        self.staging.unmap();
        Ok((summary, self.edge_distances))
    }
}

/// Returns the position in its 16 px tile of a frame whose first pixel lies at `origin`.
pub(super) fn tile_origin(origin: [i32; 2]) -> glam::UVec2 {
    glam::UVec2::from(origin.map(|value| value.rem_euclid(TILE_SIZE) as u32))
}

impl WgpuRunner {
    /// Creates the pipelines of the summary shader.
    pub(super) fn create_adaptive_summary(device: &wgpu::Device) -> SummaryPipelines {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Adaptive layer summary"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_SUMMARY_WGSL,
                "adaptive_summary.wgsl",
            )),
        });
        let create = |entry_point| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry_point),
                layout: None,
                module: &shader,
                entry_point: Some(entry_point),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        SummaryPipelines {
            tiles: create("summarize_tiles"),
            pixels: create("summarize_pixels"),
        }
    }

    /// Records the summary of `layers`, the output of a preparation of a `size` (width, height) frame at `origin` in the
    /// full frame for discs up to `max_radius_px`, and its copy for reading back.
    ///
    /// # Errors
    /// Returns `AdaptiveClassifierUnavailable` without the pipelines.
    pub(super) fn encode_summary(
        &self,
        encoder: &mut PassRecorder<'_>,
        layers: &wgpu::Buffer,
        size: (u32, u32),
        origin: [i32; 2],
        max_radius_px: f32,
    ) -> Result<PendingSummary> {
        let pipelines = self
            .adaptive_summary
            .as_ref()
            .ok_or(Error::AdaptiveClassifierUnavailable)?;
        let tile_origin = tile_origin(origin);
        let frame = [size.0 as usize, size.1 as usize];
        let grid = tile_grid(frame, tile_origin).map(|count| count as u32);
        let words = size.0.div_ceil(PIXELS_PER_WORD as u32);
        let tile_bytes = u64::from(grid[0]) * u64::from(grid[1]) * size_of::<TileSummary>() as u64;
        let crossing_bytes = u64::from(words) * u64::from(size.1) * size_of::<u32>() as u64;
        let create = |label, size, usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let result = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
        let tiles = create("Adaptive layer tiles", tile_bytes, result);
        let crossings = create("Adaptive focus crossings", crossing_bytes, result);
        let edge_distances = create(
            "Adaptive resident edge distances",
            u64::from(size.0) * u64::from(size.1) * size_of::<f32>() as u64,
            result,
        );
        let staging = create(
            "Adaptive layer summary readback",
            tile_bytes + crossing_bytes,
            wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        );
        let params = self.uniform_buffer(
            "Adaptive layer summary parameters",
            bytemuck::bytes_of(&SummaryParams {
                size: size.into(),
                tiles: grid,
                origin: tile_origin.into(),
                max_radius: max_radius_px,
                padding: 0,
            }),
        );
        let tile_group = self.buffer_bind_group(
            "Adaptive tile summary bindings",
            &pipelines.tiles,
            &[(0, &params), (1, layers), (2, &tiles)],
        );
        let pixel_group = self.buffer_bind_group(
            "Adaptive pixel summary bindings",
            &pipelines.pixels,
            &[
                (0, &params),
                (1, layers),
                (3, &crossings),
                (4, &edge_distances),
            ],
        );
        encoder.dispatch("Adaptive tile summary", &pipelines.tiles, &tile_group, grid);
        encoder.dispatch(
            "Adaptive pixel summary",
            &pipelines.pixels,
            &pixel_group,
            [
                words.div_ceil(PIXEL_WORKGROUP[0]),
                size.1.div_ceil(PIXEL_WORKGROUP[1]),
            ],
        );
        encoder.copy_buffer_to_buffer(&tiles, 0, &staging, 0, tile_bytes);
        encoder.copy_buffer_to_buffer(&crossings, 0, &staging, tile_bytes, crossing_bytes);
        let (sender, receiver) = futures_channel::oneshot::channel();
        encoder.map_buffer_on_submit(&staging, wgpu::MapMode::Read, .., |result| {
            super::complete_readback(sender, result);
        });
        Ok(PendingSummary {
            staging,
            tile_bytes,
            size: frame,
            tile_origin,
            edge_distances,
            receiver,
        })
    }

    /// Uploads caller-provided layers `prepared` of `source`, whose first pixel lies at `tile_origin` in its tile, and
    /// summarizes them on the host for discs up to `max_radius_px`.
    ///
    /// # Errors
    /// Returns `InvalidDimensions` when the layers do not match their size or the source, `NonContiguousArray` for a
    /// source that cannot be uploaded as it is, and `SizeLimitExceeded` when the layers do not fit the device.
    pub(super) fn host_layers<'a>(
        &self,
        source: &Array3<f32>,
        prepared: &'a PreparedLayers,
        tile_origin: glam::UVec2,
        max_radius_px: f32,
    ) -> Result<GatherLayers<'a>> {
        if source.dim() != (prepared.height, prepared.width, 4) {
            return Err(Error::InvalidDimensions);
        }
        let pixels = self.upload_prepared_layers(prepared)?;
        let color = source.as_slice().ok_or(Error::NonContiguousArray)?;
        Ok(GatherLayers {
            size: (prepared.width as u32, prepared.height as u32),
            pixels,
            edge_distances: self.storage_buffer(
                "Adaptive resident edge distances",
                bytemuck::cast_slice(&prepared.near_edge_distance),
            ),
            color: self.storage_buffer("Adaptive gather source color", bytemuck::cast_slice(color)),
            summary: LayerSummary::of(prepared, tile_origin, max_radius_px),
            host: Some(Cow::Borrowed(prepared)),
        })
    }
}

#[cfg(test)]
/// Hardware tests of the summary shader.
mod tests;
