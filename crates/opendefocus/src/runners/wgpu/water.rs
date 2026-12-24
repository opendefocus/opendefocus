//! Dispatches the water drops: a mip chain of the picture before the blur, and what every drop shows of it.
use super::{Bindable, WgpuRunner, buffer_entry, recorder::PassRecorder, view_entry};
use crate::compiling::Compilation;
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
    /// Spread of the colours, darkness of the edges, use of the map (`WaterMap`), and zero.
    look: [f32; 4],
    /// Full-frame pixel (x, y) at which the map starts, and its width and height in pixels of the frame.
    map: [f32; 4],
}

impl WaterParams {
    /// Returns the parameters that the mip chain of a picture of `size` needs.
    pub(super) fn of_picture(size: [u32; 2]) -> Self {
        Self {
            window: [size[0], size[1], 0, 0],
            ..bytemuck::Zeroable::zeroed()
        }
    }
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
    /// Returns the pipelines of this effect, compiling them on first use.
    pub(super) fn water_pipelines(&self) -> &WaterPipelines {
        self.water
            .get_or_init(|| Compilation::during(|| WaterPipelines::new(&self.device)))
    }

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
        let bytes = self.picture_bytes(size)?;
        let rounded = size.map(|side| side.next_multiple_of(ALIGNMENT));
        let pipelines = self.water_pipelines();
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
            look: [
                water.dispersion,
                water.edges,
                i32::from(water.map) as f32,
                0.0,
            ],
            map: self.map_place(water),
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
        let mut encoder = self.recorder("Water drops");
        let (texture, sampler) = self.picture_levels(&mut encoder, &uniform, &frame, rounded);
        let sampler = wgpu::BindGroupEntry {
            binding: 3,
            resource: wgpu::BindingResource::Sampler(&sampler),
        };
        let picture = texture.create_view(&wgpu::TextureViewDescriptor::default());
        // Without a map the shader reads none, and any texture fills the binding.
        let map = self.water_map.as_ref().map_or(&picture, |map| &map.view);
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Water refract"),
            layout: &pipelines.refract.get_bind_group_layout(0),
            entries: &[
                buffer_entry(0, &uniform as &dyn Bindable),
                view_entry(2, &picture),
                sampler,
                buffer_entry(5, &layer),
                view_entry(6, map),
            ],
        });
        let groups = size.map(|side| side.div_ceil(WORKGROUP_EDGE));
        encoder.dispatch("Water refract", &pipelines.refract, &bind_group, groups);
        let pending = self.encode_readback(&mut encoder, "Water readback", &[(&layer, 0, bytes)]);
        encoder.submit();
        self.wait_for_gpu()?;
        let values = pending
            .read(|bytes| crate::parallel::copied::<f32>(bytemuck::cast_slice(bytes)))
            .await?;
        Array3::from_shape_vec((height, width, 4), values).map_err(|_| Error::InvalidDimensions)
    }

    /// Returns where the map of `water` lies in the frame, as [`WaterParams`] hold it.
    fn map_place(&self, water: &WaterDrops) -> [f32; 4] {
        let region = self.water_map.as_ref().and_then(|map| map.region);
        region.map_or_else(
            || [0.0, 0.0, water.frame[0] as f32, water.frame[1] as f32],
            |region| {
                [region.x, region.y, region.z - region.x, region.w - region.y]
                    .map(|value| value as f32)
            },
        )
    }

    /// Returns the size in bytes of the RGBA of a picture of `size`.
    ///
    /// # Errors
    /// Returns `SizeLimitExceeded` when the picture does not fit a buffer or, rounded up, a texture.
    pub(super) fn picture_bytes(&self, size: [u32; 2]) -> Result<u64> {
        let limits = self.device.limits();
        let bytes = u64::from(size[0]) * u64::from(size[1]) * PIXEL_BYTES;
        let too_wide = |side: &u32| *side > limits.max_texture_dimension_2d - ALIGNMENT;
        if bytes > limits.max_storage_buffer_binding_size || size.iter().any(too_wide) {
            return Err(Error::SizeLimitExceeded);
        }
        Ok(bytes)
    }

    /// Records the mip chain of `frame`, the RGBA of a window whose size the [`WaterParams`] in `uniform` hold, into a
    /// texture of the size `rounded`. Returns the texture and a sampler for it.
    pub(super) fn picture_levels(
        &self,
        encoder: &mut PassRecorder<'_>,
        uniform: &wgpu::Buffer,
        frame: &wgpu::Buffer,
        rounded: [u32; 2],
    ) -> (wgpu::Texture, wgpu::Sampler) {
        let pipelines = self.water_pipelines();
        let texture = self.picture_texture(rounded);
        let level_view = |level| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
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
        dispatch(
            &pipelines.fill,
            "Water fill",
            &[
                buffer_entry(0, uniform as &dyn Bindable),
                buffer_entry(1, frame),
                view_entry(4, &level_view(0)),
            ],
            rounded,
        );
        for level in 1..LEVELS {
            dispatch(
                &pipelines.halve,
                "Water halve",
                &[
                    view_entry(2, &level_view(level - 1)),
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                    view_entry(4, &level_view(level)),
                ],
                rounded.map(|side| side >> level),
            );
        }
        (texture, sampler)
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
