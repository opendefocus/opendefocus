//! Dispatches the water on the front glass: grains of light through the blobs of water, and the soft drops, the planes
//! and the flares over the finished picture.
use super::water::WaterParams;
use super::{Bindable, WgpuRunner, buffer_entry, view_entry};
use crate::compiling::Compilation;
use crate::error::Result;
use crate::post::water::ALIGNMENT;
use crate::post::wet_lens::{CaughtLight, Light, WetLens};
use ndarray::ArrayViewMut3;

/// Threads per workgroup edge of the passes over the picture.
const WORKGROUP_EDGE: u32 = 8;
/// Grains per workgroup, which every light has a multiple of.
const GRAIN_GROUP: u32 = 64;
/// Grains per row of dispatched workgroups.
const GRAIN_ROW: u32 = 65536;
/// Power of the brightness of a light by which it gets grains.
const GRAIN_POWER: f32 = 0.75;
/// Edge in pixels of a texel of the counts.
const TEXEL: u32 = 2;
/// Mean units of the counts in the brightest grain; a channel gets at most twice that. Even if every grain landed on one texel, its count would fit 32 bits.
const GRAIN_UNITS: f32 = 100.0;

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
/// Uniform parameters of the wet lens shader.
pub(super) struct WetLensParams {
    /// Width and height of the window, number of lights, and zero.
    window: [u32; 4],
    /// Full-frame pixel (x, y) of the window's first texel, and the factors (x, y) from pixels to physical pixels.
    place: [f32; 4],
    /// Frame size and reach of the flares in physical pixels, and radius in radii of the aperture of the glass around a
    /// light through which light can reach the aperture.
    frame: [f32; 4],
    /// Units of the counts per unit of light, share of the light in the flares, contrast of the streaks, and radii of
    /// the aperture that the view moves over the glass per physical pixel.
    amounts: [f32; 4],
    /// Numbers of grains, of planes and of soft drops, and texels per row of the counts.
    counts: [u32; 4],
    /// Mean RGB of the picture, and the power by which light that bends little bends even less.
    mean: [f32; 4],
}

/// The compute pipelines of the wet lens shader.
#[derive(Debug, Clone)]
pub(super) struct WetLensPipelines {
    /// Sends grains of light through the water and counts where they land.
    throw_light: wgpu::ComputePipeline,
    /// Smooths the counts.
    settle: wgpu::ComputePipeline,
    /// Writes the picture with the water in front.
    compose: wgpu::ComputePipeline,
}

impl WetLensPipelines {
    /// Compiles the shader once and creates one pipeline per entry point.
    fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native adaptive wet lens"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_WET_LENS_WGSL,
                "adaptive_wet_lens.wgsl",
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
            throw_light: make("throw_light"),
            settle: make("settle"),
            compose: make("compose"),
        }
    }
}

/// Gives every light its share of about `total` grains, writes the numbers into `lights`, and returns the number of
/// grains and the light in the brightest one.
fn share_grains(lights: &mut [Light], total: u32) -> (u32, f32) {
    let strength = |light: &Light| light.color[..3].iter().sum::<f32>().powf(GRAIN_POWER);
    // Between equal numbers and equal brightness: dim lights stay smooth, and bright ones get the most grains.
    let sum: f32 = lights.iter().map(strength).sum();
    let mut first = 0;
    let mut brightest = 0.0_f32;
    for light in lights {
        let share = strength(light) / sum.max(f32::MIN_POSITIVE);
        let grains = ((share * total as f32) as u32)
            .next_multiple_of(GRAIN_GROUP)
            .max(GRAIN_GROUP);
        light.place[3] = first as f32;
        light.color[3] = grains as f32;
        first += grains;
        brightest =
            brightest.max(light.color[..3].iter().copied().fold(0.0, f32::max) / grains as f32);
    }
    (first, brightest)
}

impl WgpuRunner {
    /// Returns the pipelines of this effect, compiling them on first use.
    pub(super) fn wet_lens_pipelines(&self) -> &WetLensPipelines {
        self.wet_lens
            .get_or_init(|| Compilation::during(|| WetLensPipelines::new(&self.device)))
    }

    /// Puts the water of `wet` in front of `picture`, a window of the finished frame whose first texel is at the
    /// full-frame pixel `origin`. `caught` is the light of the whole frame, which about `grains` grains carry.
    ///
    /// # Errors
    /// Returns `SizeLimitExceeded` when the window does not fit a buffer or a texture, `AdaptiveCancelled` when
    /// aborted, and a GPU error when the work or the readback fails.
    pub(crate) async fn wet_lens(
        &self,
        picture: &mut ArrayViewMut3<'_, f32>,
        wet: &WetLens,
        origin: [i32; 2],
        mut caught: CaughtLight,
        grains: u32,
    ) -> Result<()> {
        let (height, width, _) = picture.dim();
        let size = [width, height].map(|side| u32::try_from(side).unwrap_or(u32::MAX));
        let bytes = self.picture_bytes(size)?;
        let rounded = size.map(|side| side.next_multiple_of(ALIGNMENT));
        let texels = size.map(|side| side.div_ceil(TEXEL));
        let planes = wet.planes(&caught.lights);
        let smudges = wet.smudges();
        let blobs = wet.blobs_before(&mut caught.lights);
        let (count, brightest) = if wet.flares > 0.0 && !caught.lights.is_empty() {
            share_grains(&mut caught.lights, grains)
        } else {
            (0, 0.0)
        };
        let units =
            GRAIN_UNITS / (brightest * wet.flares * wet.lit_glass().powi(2)).max(f32::MIN_POSITIVE);
        let [red, green, blue] = caught.mean;
        let params = WetLensParams {
            window: [size[0], size[1], caught.lights.len() as u32, 0],
            place: [
                origin[0] as f32,
                origin[1] as f32,
                wet.aspect[0],
                wet.aspect[1],
            ],
            frame: [wet.frame[0], wet.frame[1], wet.flare_reach, wet.lit_glass()],
            amounts: [units, wet.flares, wet.streaks, wet.glass_per_pixel()],
            counts: [count, planes.len() as u32, smudges.len() as u32, texels[0]],
            mean: [red, green, blue, wet.film()],
        };
        let pipelines = self.wet_lens_pipelines();
        let uniform = self.uniform_buffer("Wet lens parameters", bytemuck::bytes_of(&params));
        let water = WaterParams::of_picture(size);
        let water = self.uniform_buffer("Wet lens picture", bytemuck::bytes_of(&water));
        let buffer = |label, size, usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::STORAGE | usage,
                mapped_at_creation: false,
            })
        };
        let area = u64::from(texels[0]) * u64::from(texels[1]);
        let counted = buffer("Wet lens counts", area * 12, wgpu::BufferUsages::empty());
        let settled = buffer("Wet lens flares", area * 16, wgpu::BufferUsages::empty());
        let result = buffer("Wet lens result", bytes, wgpu::BufferUsages::COPY_SRC);
        let frame = buffer("Wet lens frame", bytes, wgpu::BufferUsages::COPY_DST);
        self.upload(
            &frame,
            bytemuck::cast_slice(&super::post::rgba_from_view(&picture.view())),
        );
        let mut encoder = self.recorder("Wet lens");
        let (levels, sampler) = self.picture_levels(&mut encoder, &water, &frame, rounded);
        let mut dispatch = |pipeline: &wgpu::ComputePipeline,
                            label,
                            entries: &[wgpu::BindGroupEntry<'_>],
                            groups: [u32; 2]| {
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &pipeline.get_bind_group_layout(0),
                entries,
            });
            encoder.dispatch(label, pipeline, &bind_group, groups);
        };
        let uniform = buffer_entry(0, &uniform as &dyn Bindable);
        if count > 0 {
            let lights = self.list_buffer("Wet lens lights", &caught.lights);
            let blobs = self.list_buffer("Wet lens blobs", &blobs);
            dispatch(
                &pipelines.throw_light,
                "Wet lens light",
                &[
                    uniform.clone(),
                    buffer_entry(1, &lights),
                    buffer_entry(2, &blobs),
                    buffer_entry(3, &counted),
                ],
                [
                    count.min(GRAIN_ROW) / GRAIN_GROUP,
                    count.div_ceil(GRAIN_ROW),
                ],
            );
            dispatch(
                &pipelines.settle,
                "Wet lens settle",
                &[
                    uniform.clone(),
                    buffer_entry(3, &counted),
                    buffer_entry(4, &settled),
                ],
                texels.map(|side| side.div_ceil(WORKGROUP_EDGE)),
            );
        }
        let planes = self.list_buffer("Wet lens planes", &planes);
        let smudges = self.list_buffer("Wet lens drops", &smudges);
        dispatch(
            &pipelines.compose,
            "Wet lens compose",
            &[
                uniform,
                buffer_entry(4, &settled),
                buffer_entry(5, &planes),
                buffer_entry(6, &smudges),
                view_entry(
                    7,
                    &levels.create_view(&wgpu::TextureViewDescriptor::default()),
                ),
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                buffer_entry(9, &frame),
                buffer_entry(10, &result),
            ],
            size.map(|side| side.div_ceil(WORKGROUP_EDGE)),
        );
        let pending =
            self.encode_readback(&mut encoder, "Wet lens readback", &[(&result, 0, bytes)]);
        encoder.submit();
        self.wait_for_gpu()?;
        pending
            .read(|bytes| super::post::write_rgba(picture, bytemuck::cast_slice(bytes)))
            .await
    }

    /// Returns a buffer with `items`, or with one empty item if there are none, as a binding cannot be empty.
    fn list_buffer<T: bytemuck::Pod>(&self, label: &'static str, items: &[T]) -> wgpu::Buffer {
        let empty = [T::zeroed()];
        let items = if items.is_empty() { &empty } else { items };
        let contents: &[u8] = bytemuck::cast_slice(items);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: contents.len() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&buffer, 0, contents);
        buffer
    }
}
