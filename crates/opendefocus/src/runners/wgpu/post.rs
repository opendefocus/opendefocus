//! Dispatches the diffusion and bloom scatter passes on the WGPU runner.
use super::{PostParams, WgpuRunner};
use crate::abort::get_aborted;
use crate::error::{Error, Result};
use crate::post::{BLOOM_KNEE, Scatter, ScatterPass};
use crate::runners::wgpu::dispatch_pass;
use ndarray::ArrayViewMut3;

/// Threads per workgroup edge of the post shader.
const WORKGROUP_EDGE: u32 = 8;
/// Floats per RGBA pixel.
const RGBA_CHANNELS: usize = 4;
/// Bytes per RGBA pixel.
const PIXEL_BYTES: u64 = (RGBA_CHANNELS * std::mem::size_of::<f32>()) as u64;

/// The three compute pipelines of the post shader.
#[derive(Debug, Clone)]
pub(super) struct PostPipelines {
    /// Halves a level.
    downsample: wgpu::ComputePipeline,
    /// Adds the upsampled coarser level to a level.
    upsample: wgpu::ComputePipeline,
    /// Writes the frame from the original and the halo.
    composite: wgpu::ComputePipeline,
}

impl PostPipelines {
    /// Compiles the post shader once and creates one pipeline per entry point.
    fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native adaptive post"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_POST_WGSL,
                "adaptive_post.wgsl",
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
            downsample: make("downsample"),
            upsample: make("upsample_accumulate"),
            composite: make("composite"),
        }
    }
}

/// Returns `image` as RGBA floats, borrowed when it already is one contiguous RGBA block; channels the image does
/// not have are zero, and alpha is one.
fn rgba_from_view<'a>(image: &'a ndarray::ArrayView3<'_, f32>) -> std::borrow::Cow<'a, [f32]> {
    let (height, width, channels) = image.dim();
    if channels == RGBA_CHANNELS
        && let Some(values) = image.to_slice()
    {
        return values.into();
    }
    let mut rgba = Vec::with_capacity(height * width * RGBA_CHANNELS);
    for pixel in image.rows() {
        for channel in 0..RGBA_CHANNELS {
            rgba.push(match pixel.get(channel) {
                Some(value) => *value,
                None if channel == RGBA_CHANNELS - 1 => 1.0,
                None => 0.0,
            });
        }
    }
    rgba.into()
}

/// Copies `source` into `destination`, which has the same length, in bands on several threads: one thread copying a
/// full frame spends most of its time faulting memory in.
fn copy_in_bands<T: bytemuck::Pod + Send + Sync>(destination: &mut [T], source: &[T]) {
    crate::parallel::fill_bands(destination, 1, |start, band| {
        band.copy_from_slice(&source[start..start + band.len()]);
    });
}

/// Writes the channels `image` has from the RGBA floats `rgba`.
fn write_rgba(image: &mut ArrayViewMut3<'_, f32>, rgba: &[f32]) {
    let channels = image.dim().2;
    if channels == RGBA_CHANNELS
        && let Some(values) = image.as_slice_mut()
    {
        copy_in_bands(values, rgba);
        return;
    }
    for (mut pixel, scattered) in image
        .rows_mut()
        .into_iter()
        .zip(rgba.as_chunks::<RGBA_CHANNELS>().0)
    {
        for channel in 0..channels {
            pixel[channel] = scattered[channel];
        }
    }
}

/// Returns the size of the next coarser level.
fn halved((width, height): (u32, u32)) -> (u32, u32) {
    (width.div_ceil(2).max(1), height.div_ceil(2).max(1))
}

/// Everything one dispatch of the post shader needs besides its two buffers.
struct Step<'a> {
    /// Pipeline to run.
    pipeline: &'a wgpu::ComputePipeline,
    /// Label of the pass.
    label: &'static str,
    /// Source buffer, binding 1.
    source: &'a wgpu::Buffer,
    /// Target buffer, binding 2.
    target: &'a wgpu::Buffer,
    /// Source and target size in texels.
    sizes: [(u32, u32); 2],
    /// Weights of the target and of the source level, and the amount.
    weights: [f32; 3],
    /// True when the step reads the original frame, so that bloom selects its highlights there.
    reads_original: bool,
}

impl WgpuRunner {
    /// Scatters a share of the light of `image`, a window of the frame, into the halo of each of `passes` in turn.
    /// Only RGB changes. Light beyond the window is not scattered into it, and texels outside it do not count.
    ///
    /// # Errors
    /// Returns `SizeLimitExceeded` when the window does not fit a storage buffer, `AdaptiveCancelled` when aborted,
    /// and a GPU error when the work or the readback fails.
    pub(crate) async fn scatter_light(
        &self,
        image: &mut ArrayViewMut3<'_, f32>,
        passes: &[ScatterPass],
    ) -> Result<()> {
        let (height, width, _) = image.dim();
        if width == 0 || height == 0 {
            return Err(Error::InvalidDimensions);
        }
        let size = (
            u32::try_from(width).map_err(|_| Error::SizeLimitExceeded)?,
            u32::try_from(height).map_err(|_| Error::SizeLimitExceeded)?,
        );
        let bytes = u64::from(size.0) * u64::from(size.1) * PIXEL_BYTES;
        if bytes > self.device.limits().max_storage_buffer_binding_size {
            return Err(Error::SizeLimitExceeded);
        }
        if get_aborted() {
            return Err(Error::AdaptiveCancelled);
        }
        let pipelines = self.post.get_or_init(|| PostPipelines::new(&self.device));
        let view = image.view();
        let rgba = rgba_from_view(&view);
        let frame = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Post frame"),
            size: bytes,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&frame, 0, bytemuck::cast_slice(&rgba));
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Scatter light"),
            });
        let mut keep_alive = Vec::new();
        for pass in passes {
            self.encode_scatter(&mut encoder, pipelines, &frame, size, pass, &mut keep_alive);
        }
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Post readback"),
            size: bytes,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_buffer_to_buffer(&frame, 0, &staging, 0, bytes);
        let (sender, receiver) = futures_channel::oneshot::channel();
        encoder.map_buffer_on_submit(&staging, wgpu::MapMode::Read, .., |result| {
            crate::runners::wgpu::complete_readback(sender, result);
        });
        self.queue.submit([encoder.finish()]);
        self.wait_for_gpu()?;
        receiver.await??;
        let view = staging.slice(..).get_mapped_range()?;
        write_rgba(image, bytemuck::cast_slice(&view));
        drop(view);
        staging.unmap();
        drop(keep_alive);
        Ok(())
    }

    /// Records the pyramid of one pass over `frame`: downsample to the coarsest level, add the levels back up
    /// from the coarsest, and composite into `frame`. Buffers and bind groups that the recorded passes use are
    /// pushed on `keep_alive`.
    fn encode_scatter(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipelines: &PostPipelines,
        frame: &wgpu::Buffer,
        frame_size: (u32, u32),
        pass: &ScatterPass,
        keep_alive: &mut Vec<Box<dyn std::any::Any>>,
    ) {
        let mut sizes = vec![frame_size];
        for _ in 0..pass.levels {
            let last = sizes.last().copied().unwrap_or(frame_size);
            sizes.push(halved(last));
        }
        let levels: Vec<wgpu::Buffer> = sizes[1..]
            .iter()
            .map(|(width, height)| {
                self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Post level"),
                    size: u64::from(*width) * u64::from(*height) * PIXEL_BYTES,
                    usage: wgpu::BufferUsages::STORAGE,
                    mapped_at_creation: false,
                })
            })
            .collect();
        let top = pass.levels as usize;
        let buffer_of = |index: usize| {
            if index == 0 {
                frame
            } else {
                &levels[index - 1]
            }
        };
        let mut steps = Vec::new();
        for index in 1..=top {
            steps.push(Step {
                pipeline: &pipelines.downsample,
                label: "Post downsample",
                source: buffer_of(index - 1),
                target: buffer_of(index),
                sizes: [sizes[index - 1], sizes[index]],
                weights: [0.0; 3],
                reads_original: index == 1,
            });
        }
        for index in (1..top).rev() {
            let coarse = if index + 1 == top {
                pass.weight(pass.levels)
            } else {
                1.0
            };
            steps.push(Step {
                pipeline: &pipelines.upsample,
                label: "Post upsample",
                source: buffer_of(index + 1),
                target: buffer_of(index),
                sizes: [sizes[index + 1], sizes[index]],
                weights: [pass.weight(index as u32), coarse, 0.0],
                reads_original: false,
            });
        }
        steps.push(Step {
            pipeline: &pipelines.composite,
            label: "Post composite",
            source: buffer_of(1),
            target: frame,
            sizes: [sizes[1], sizes[0]],
            weights: [0.0, 0.0, pass.amount],
            reads_original: true,
        });
        for step in &steps {
            let params = post_params(pass, step);
            let uniform = self.uniform_buffer("Post parameters", bytemuck::bytes_of(&params));
            let bind_group = self.buffer_bind_group(
                step.label,
                step.pipeline,
                &[(0, &uniform), (1, step.source), (2, step.target)],
            );
            dispatch_pass(
                encoder,
                step.label,
                step.pipeline,
                &bind_group,
                [
                    step.sizes[1].0.div_ceil(WORKGROUP_EDGE),
                    step.sizes[1].1.div_ceil(WORKGROUP_EDGE),
                ],
            );
            keep_alive.push(Box::new((uniform, bind_group)));
        }
        keep_alive.push(Box::new(levels));
    }
}

/// Builds the uniform parameters of one step. Only the steps that read the original frame select the highlights.
fn post_params(pass: &ScatterPass, step: &Step<'_>) -> PostParams {
    let [source, target] = step.sizes;
    let threshold = match pass.scatter {
        Scatter::Highlights { threshold } if step.reads_original => Some(threshold),
        _ => None,
    };
    PostParams {
        sizes: [source.0, source.1, target.0, target.1],
        weights: [step.weights[0], step.weights[1], step.weights[2], 0.0],
        bloom: [
            threshold.unwrap_or(0.0),
            threshold.map_or(0.0, |value| value * BLOOM_KNEE),
            f32::from(u8::from(threshold.is_some())),
            0.0,
        ],
    }
}
