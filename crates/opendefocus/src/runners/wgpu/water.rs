//! Dispatches the water drops: a mip chain of the finished picture, and what every drop shows of it.
use super::{Bindable, WgpuRunner, buffer_entry, view_entry};
use crate::error::{Error, Result};
use crate::post::water::{ALIGNMENT, LEVELS, WaterDrops};
use ndarray::{Array3, ArrayView3};

/// Threads per workgroup edge of the shader.
const WORKGROUP_EDGE: u32 = 8;
/// Bytes per RGBA pixel.
const PIXEL_BYTES: u64 = 16;

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
/// Uniform parameters of the water shader.
pub(super) struct WaterParams {
    /// Width and height of the window, seed, and zero.
    window: [u32; 4],
    /// Full-frame pixel (x, y) of the window's first texel, and the factors (x, y) from pixels to physical pixels.
    place: [f32; 4],
    /// Radius of the largest drops, share of places with a drop, reach of a steep edge, and gain.
    drops: [f32; 4],
    /// Time in frames at the speed of the drops, shares of running and of fine drops, and irregularity.
    motion: [f32; 4],
    /// Cosine and sine of the direction in which drops run, and the point (x, y) that the glass turns about.
    fall: [f32; 4],
    /// Spread of the colours, darkness of the edges, and zeros.
    look: [f32; 4],
}

/// The compute pipelines of the water shader.
#[derive(Debug, Clone)]
pub(super) struct WaterPipelines {
    /// Copies the picture into the first level.
    fill: wgpu::ComputePipeline,
    /// Halves a level.
    halve: wgpu::ComputePipeline,
    /// Writes what the drops show.
    refract: wgpu::ComputePipeline,
}

impl WaterPipelines {
    /// Compiles the shader once and creates one pipeline per entry point.
    fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native adaptive water"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_WATER_WGSL,
                "adaptive_water.wgsl",
            )),
        });
        let make = |entry_point| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry_point),
                layout: None,
                module: &shader,
                entry_point: Some(entry_point),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        Self {
            fill: make("fill"),
            halve: make("halve"),
            refract: make("refract"),
        }
    }
}

impl WgpuRunner {
    /// Returns what the drops of `water` show of `picture`, a window of the finished frame whose first texel is at the
    /// full-frame pixel `origin`: RGB times the share of the pixel under water, and that share as alpha.
    ///
    /// # Errors
    /// Returns `SizeLimitExceeded` when the window does not fit a buffer or a texture, `AdaptiveCancelled` when
    /// aborted, and a GPU error when the work or the readback fails.
    pub(crate) async fn water_layer(
        &self,
        picture: &ArrayView3<'_, f32>,
        water: &WaterDrops,
        origin: [i32; 2],
    ) -> Result<Array3<f32>> {
        let (height, width, _) = picture.dim();
        let size = [width, height].map(|side| u32::try_from(side).unwrap_or(u32::MAX));
        let limits = self.device.limits();
        let bytes = u64::from(size[0]) * u64::from(size[1]) * PIXEL_BYTES;
        if bytes > limits.max_storage_buffer_binding_size
            || size
                .iter()
                .any(|side| *side > limits.max_texture_dimension_2d - ALIGNMENT)
        {
            return Err(Error::SizeLimitExceeded);
        }
        let rounded = size.map(|side| side.next_multiple_of(ALIGNMENT));
        let pipelines = self.water.get_or_init(|| WaterPipelines::new(&self.device));
        let params = WaterParams {
            window: [size[0], size[1], water.seed, 0],
            place: [
                origin[0] as f32,
                origin[1] as f32,
                water.aspect[0],
                water.aspect[1],
            ],
            drops: [water.radius, water.amount, water.reach, water.brightness],
            motion: [water.time, water.running, water.fine, water.irregularity],
            fall: water.fall,
            look: [water.dispersion, water.edges, 0.0, 0.0],
        };
        let uniform = self.uniform_buffer("Water parameters", bytemuck::bytes_of(&params));
        let buffer = |label, usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes,
                usage: wgpu::BufferUsages::STORAGE | usage,
                mapped_at_creation: false,
            })
        };
        let frame = buffer("Water picture", wgpu::BufferUsages::COPY_DST);
        self.upload(
            &frame,
            bytemuck::cast_slice(&super::post::rgba_from_view(picture)),
        );
        let layer = buffer("Water layer", wgpu::BufferUsages::COPY_SRC);
        let texture = self.picture_texture(rounded);
        let level_view = |base_mip_level, mip_level_count| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level,
                mip_level_count,
                ..Default::default()
            })
        };
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Water picture sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let sampler = wgpu::BindGroupEntry {
            binding: 3,
            resource: wgpu::BindingResource::Sampler(&sampler),
        };
        let mut encoder = self.recorder("Water drops");
        let mut dispatch = |pipeline: &wgpu::ComputePipeline,
                            label,
                            entries: &[wgpu::BindGroupEntry<'_>],
                            size: [u32; 2]| {
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &pipeline.get_bind_group_layout(0),
                entries,
            });
            let groups = size.map(|side| side.div_ceil(WORKGROUP_EDGE));
            encoder.dispatch(label, pipeline, &bind_group, groups);
        };
        let uniform = buffer_entry(0, &uniform as &dyn Bindable);
        dispatch(
            &pipelines.fill,
            "Water fill",
            &[
                uniform.clone(),
                buffer_entry(1, &frame),
                view_entry(4, &level_view(0, Some(1))),
            ],
            rounded,
        );
        for level in 1..LEVELS {
            dispatch(
                &pipelines.halve,
                "Water halve",
                &[
                    view_entry(2, &level_view(level - 1, Some(1))),
                    sampler.clone(),
                    view_entry(4, &level_view(level, Some(1))),
                ],
                rounded.map(|side| side >> level),
            );
        }
        dispatch(
            &pipelines.refract,
            "Water refract",
            &[
                uniform,
                view_entry(2, &level_view(0, None)),
                sampler,
                buffer_entry(5, &layer),
            ],
            size,
        );
        let pending = self.encode_readback(&mut encoder, "Water readback", &[(&layer, 0, bytes)]);
        encoder.submit();
        self.wait_for_gpu()?;
        let values = pending
            .read(|bytes| crate::parallel::copied::<f32>(bytemuck::cast_slice(bytes)))
            .await?;
        Array3::from_shape_vec((height, width, 4), values).map_err(|_| Error::InvalidDimensions)
    }

    /// Creates the texture of `size` that holds the mip chain of the picture.
    fn picture_texture(&self, size: [u32; 2]) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Water picture levels"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: LEVELS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }
}
