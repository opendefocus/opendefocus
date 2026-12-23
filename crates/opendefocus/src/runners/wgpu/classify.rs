//! Dispatches the adaptive tile classifier and reads back per-tile features.
use super::validate_adaptive_inputs;
use super::{ClassifierParams, PassRecorder, TileFeatures, WgpuRunner, transfer::PendingReadback};
use crate::error::{Error, Result};
use ndarray::Array3;
use wgpu::util::DeviceExt;
impl WgpuRunner {
    /// Classifies the frame into 16x16 tiles and returns their features, in the order documented on [`TileFeatures`].
    /// The inputs are linear premultiplied RGBA32F, signed CoC in full-resolution pixels, the frame origin for offset regions and the maximum radius in pixels.
    /// # Errors
    /// Returns `AdaptiveClassifierUnavailable` when the classifier pipeline was not created, or a GPU error when dispatch or readback fails.
    pub async fn classify_tiles(
        &self,
        rgba: &Array3<f32>,
        coc: &ndarray::Array2<f32>,
        origin: [i32; 2],
        max_radius_px: f32,
    ) -> Result<Vec<TileFeatures>> {
        let (height, width, channels) = rgba.dim();
        if channels != 4 || coc.dim() != (height, width) || width == 0 || height == 0 {
            return Err(Error::InvalidDimensions);
        }
        validate_adaptive_inputs(None, coc, max_radius_px)?;
        let input_color = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Adaptive classifier color"),
                contents: bytemuck::cast_slice(rgba.as_slice().ok_or(Error::NonContiguousArray)?),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let input_coc = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Adaptive classifier CoC"),
                contents: bytemuck::cast_slice(coc.as_slice().ok_or(Error::NonContiguousArray)?),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let mut encoder = self.recorder("Adaptive classifier encoder");
        let pending = self.encode_classification(
            &mut encoder,
            [&input_color, &input_coc],
            (width, height),
            origin,
            max_radius_px,
        )?;
        encoder.submit();
        self.wait_for_gpu()?;
        pending.read().await
    }

    /// Records the classifier and blur-reach propagation passes into `encoder` and the copy of their tile features
    /// for reading back. `inputs` are the GPU buffers of the RGBA and the CoC of a `size` (width, height) frame; see
    /// [`Self::classify_tiles`] for the other arguments.
    ///
    /// # Errors
    /// Returns `AdaptiveClassifierUnavailable` when the classifier pipelines were not created.
    pub(crate) fn encode_classification(
        &self,
        encoder: &mut PassRecorder<'_>,
        [input_color, input_coc]: [&wgpu::Buffer; 2],
        (width, height): (usize, usize),
        origin: [i32; 2],
        max_radius_px: f32,
    ) -> Result<PendingFeatures> {
        /// Tile edge length in pixels used by the classifier dispatch.
        const TILE: u32 = 16;
        let classifier = self
            .adaptive_classifier
            .as_ref()
            .ok_or(Error::AdaptiveClassifierUnavailable)?;
        let propagation = self
            .adaptive_propagation
            .as_ref()
            .ok_or(Error::AdaptiveClassifierUnavailable)?;
        let tiles_x = (width as u32 + (origin[0].rem_euclid(TILE as i32) as u32))
            .div_ceil(TILE)
            .max(1);
        let tiles_y = (height as u32 + (origin[1].rem_euclid(TILE as i32) as u32))
            .div_ceil(TILE)
            .max(1);
        let params = ClassifierParams {
            width: width as u32,
            height: height as u32,
            tiles_x,
            tiles_y,
            origin_x: origin[0],
            origin_y: origin[1],
            max_search_tiles: (max_radius_px.max(0.0) / TILE as f32).ceil() as u32 + 1,
            padding: 0,
        };
        let params_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Adaptive classifier params"),
                contents: bytemuck::bytes_of(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let output_size = (tiles_x as u64) * (tiles_y as u64) * 11 * 4;
        let raw = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Adaptive classifier raw features"),
            size: output_size,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let output = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Adaptive propagated tile features"),
            size: output_size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Adaptive classifier bindings"),
            layout: &classifier.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: input_color.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: input_coc.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: raw.as_entire_binding(),
                },
            ],
        });
        let propagation_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Adaptive propagation bindings"),
            layout: &propagation.get_bind_group_layout(1),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: raw.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: output.as_entire_binding(),
                },
            ],
        });
        encoder.dispatch(
            "Adaptive classifier pass",
            classifier,
            &bind_group,
            [tiles_x, tiles_y],
        );
        encoder.pass("Adaptive blur reach propagation", |pass| {
            pass.set_pipeline(propagation);
            pass.set_bind_group(1, &propagation_bind_group, &[]);
            pass.dispatch_workgroups(tiles_x, tiles_y, 1);
        });
        Ok(PendingFeatures(self.encode_readback(
            encoder,
            "Adaptive classifier readback",
            &[(&output, 0, output_size)],
        )))
    }
}

/// Tile features that a recorded classification copies for reading back, available once its submission completes.
pub(crate) struct PendingFeatures(PendingReadback);

impl PendingFeatures {
    /// Waits for the mapping and returns the tile features. The submission that copies them must have been made.
    ///
    /// # Errors
    /// Returns an error when the mapping fails.
    pub(crate) async fn read(self) -> Result<Vec<TileFeatures>> {
        self.0
            .read(|bytes| bytemuck::cast_slice(bytes).to_vec())
            .await
    }
}
