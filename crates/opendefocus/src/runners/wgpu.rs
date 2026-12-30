//! WGPU runner: adapter and device setup, the pipeline and buffer fields, and the uniform parameter structs
//! that mirror the WGSL shader layouts. Each stage's dispatch code lives in a submodule.
/// Adaptive pipeline construction and dispatch on the runner.
#[path = "adaptive_gpu.rs"]
mod adaptive_gpu;
/// Streaming of large frames as disjoint source cores with halos.
mod adaptive_streaming;
/// Reuse of the last built aperture across frames.
mod aperture_cache;
/// Tile classifier dispatch.
mod classify;
/// Compiling of several shaders at the same time.
mod compiling;
/// Dispatch of the bright discs of Unified.
mod discs;
/// Adaptive gather dispatch and integral-tree subtree ends.
mod gather;
/// Integral tree construction on the GPU.
mod integral_trees;
/// The dirt on the front glass as a texture.
mod lens_dirt;
/// Near map upload.
mod near_map;
/// Compute pipeline creation for the adaptive shaders.
mod pipelines;
/// Diffusion and bloom scatter dispatch.
mod post;
/// Layer preparation dispatch: near and far initialization, jump flooding and composition.
mod prepare;
/// Focal and bokeh preview dispatch.
mod preview;
/// Mip pyramid reduction and packing dispatch.
mod pyramid;
/// Command recording that notices passes the system aborted.
mod recorder;
/// Several users of one device.
mod share;
/// The shimmer pattern as a texture.
mod shimmer;
/// Work in small parts, for renders that have to stop soon.
mod short_stops;
/// Prepared layers on the GPU and their summary.
mod summary;
/// Large copies between the host and the GPU.
mod transfer;
/// Order of two renders that share the GPU.
mod turn;
/// Water drop dispatch.
mod water;
/// The map of the water drops as a texture.
mod water_map;
/// Dispatch of the water on the front glass.
mod wet_lens;
/// Buffers that only the GPU uses, kept between renders.
mod working;

pub(crate) use adaptive_streaming::{StreamGather, StreamSource};
use aperture_cache::CachedAperture;
pub(crate) use discs::{Disc, DiscScene};
pub(crate) use gather::GATHER_OUTPUT_CHANNELS;
use gather::GatherPipelines;
use pipelines::{
    DIRT_BINDING, DIRT_SAMPLER_BINDING, LensSpecialization, NEAR_MAP_BINDING, SHIMMER_BINDING,
    SHIMMER_SAMPLER_BINDING, eclipses_bokeh, is_layered,
};
use recorder::{PassRecorder, UncheckedPasses};
pub(crate) use summary::GatherLayers;
pub(crate) use turn::Turn;
use working::{Bindable, WorkingBuffer};
#[cfg(test)]
#[path = "adaptive_streaming_gpu_tests.rs"]
/// Hardware tests for streamed gathers.
mod adaptive_streaming_gpu_tests;
#[cfg(test)]
#[path = "adaptive_streaming_seam_gpu_tests.rs"]
/// Hardware tests for streamed gathers across a source core seam.
mod adaptive_streaming_seam_gpu_tests;
#[cfg(test)]
/// Tests for the tile classifier.
mod classifier_tests;
#[cfg(test)]
/// Hardware tests for the adaptive gather.
mod gather_tests;
#[cfg(test)]
/// Hardware tests for lens effects.
mod lens_tests;
#[cfg(test)]
/// Tests that compare GPU output with analytic probes instead of CPU oracles.
mod oracle_free_tests;
#[cfg(test)]
/// Hardware tests for layer preparation.
mod preparation_tests;

use crate::abort::get_aborted;
use crate::error::{Error, Result};
use crate::runners::adaptive::PreparedLayers;
use ndarray::Array3;
use wgpu::util::DeviceExt;
use wgpu::{ExperimentalFeatures, Limits};

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
/// Per-tile features from the classifier: eleven floats per 16x16 tile, documented on `values`.
pub struct TileFeatures {
    /// min/max signed `CoC`, min/max alpha, min/max luminance, max local contrast,
    /// peak luminance, reason bits, class (0 sharp, 1 smooth, 2 detail), max adjacent `CoC` step.
    pub values: [f32; 11],
}

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
/// Uniform parameters of the classifier pass.
struct ClassifierParams {
    /// Frame width in pixels.
    width: u32,
    /// Frame height in pixels.
    height: u32,
    /// Number of tile columns.
    tiles_x: u32,
    /// Number of tile rows.
    tiles_y: u32,
    /// Global x origin of the frame, which keeps tiles aligned for cropped frames.
    origin_x: i32,
    /// Global y origin of the frame, which keeps tiles aligned for cropped frames.
    origin_y: i32,
    /// Largest neighbour search reach in tiles.
    max_search_tiles: u32,
    /// Explicit padding that keeps the uniform layout aligned.
    padding: u32,
}

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
/// Uniform parameters of the layer preparation pass.
struct PrepareParams {
    /// Frame width in pixels.
    width: u32,
    /// Frame height in pixels.
    height: u32,
    /// Jump-flood step distance in pixels for the current pass.
    jump_step: u32,
    /// 1 when the input CoC is positive in front of focus, 0 when it is negative.
    foreground_positive: u32,
    /// Largest search radius in pixels.
    max_radius: f32,
    /// Explicit padding that keeps the uniform layout aligned.
    padding: [u32; 3],
}

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
/// Uniform parameters of one pyramid reduction step.
struct PyramidParams {
    /// Frame dimensions for the reduction step, packed into four words as the pyramid shader reads them.
    frame: [u32; 4],
}

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
/// Uniform parameters of one post pass dispatch.
struct PostParams {
    /// Source width and height, then target width and height, in texels.
    sizes: [u32; 4],
    /// Weight of the target level, weight of the coarser level, and the scattered share; for the aberration, the
    /// full-frame pixel of the window's first texel.
    weights: [f32; 4],
    /// Bloom threshold, knee, and 1 when only the light above the threshold scatters.
    bloom: [f32; 4],
    /// Lens centre in full-frame pixels, the shift of red at field height 1 in physical pixels, and half the diagonal.
    lens: [f32; 4],
    /// Gamma of the shift, and the factors from pixel offsets (x, y) to physical offsets.
    lateral: [f32; 4],
}

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
/// Uniform parameters of one gather dispatch.
struct GatherParams {
    /// Frame dimensions and origin, packed into four words as the gather shader reads them.
    frame: [u32; 4],
    /// Origin of the dispatched tile block in the frame.
    tile_origin: [u32; 2],
    /// 1 when the source alpha is opaque everywhere, which enables opaque coverage restore.
    source_opaque: u32,
    /// First pixel row of the band this dispatch covers.
    first_row: u32,
    /// Sample counts for the smooth and detail tiers, followed by their offsets in the sample table.
    samples: [u32; 4],
    /// Gather radii in pixels, in the order the gather shader reads them.
    radius: [f32; 4],
}

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
/// Uniform parameters of one preview dispatch.
struct PreviewParams {
    /// Preview image dimensions, packed as the preview shader reads them.
    dimensions: [u32; 4],
    /// Chunk parameters for chunked preview dispatch.
    chunk: [u32; 4],
    /// Lens shape parameters of the preview.
    shape: [f32; 4],
    /// Ring parameters of the preview lens.
    ring: [f32; 4],
    /// Colour parameters of the preview.
    color: [f32; 4],
    /// Onion ring count and intensity of the preview lens.
    onion: [f32; 4],
}

#[derive(Debug, Clone)]
/// Owns the WGPU device and queue and the adaptive pipelines. The core stages are built by `new_adaptive`; the convolution and preview pipelines are built on first use.
pub struct WgpuRunner {
    /// The WGPU device the renderer allocates resources on.
    pub device: wgpu::Device,
    /// Command queue used for uploads and submissions.
    queue: wgpu::Queue,
    /// Tile classifier pipeline.
    adaptive_classifier: Option<wgpu::ComputePipeline>,
    /// Jump-flood propagation pipeline.
    adaptive_propagation: Option<wgpu::ComputePipeline>,
    /// Layer initialization pipeline of the prepare stage.
    adaptive_prepare_init: Option<wgpu::ComputePipeline>,
    /// Jump-flood step pipeline of the prepare stage.
    adaptive_prepare_jump: Option<wgpu::ComputePipeline>,
    /// Composition pipeline of the prepare stage.
    adaptive_prepare_compose: Option<wgpu::ComputePipeline>,
    /// Mip pyramid reduction pipeline.
    adaptive_pyramid: Option<wgpu::ComputePipeline>,
    /// Packing pipeline that writes the gather layout.
    adaptive_pack: Option<wgpu::ComputePipeline>,
    /// Pass that writes the source colour of the gather.
    adaptive_pack_source: Option<wgpu::ComputePipeline>,
    /// Passes that summarize prepared layers.
    adaptive_summary: Option<summary::SummaryPipelines>,
    /// Integral tree pipeline that sums one level of the near and far trees.
    adaptive_integral_tree: Option<wgpu::ComputePipeline>,
    /// Sampled gather pipelines for Fast, one per lens flag combination, built on first use. Clones of the runner
    /// share the cache.
    adaptive_convolution_sampled: std::sync::Arc<
        std::sync::Mutex<std::collections::HashMap<LensSpecialization, GatherPipelines>>,
    >,
    /// Exact Accurate gather pipelines, one per lens flag combination, built on first use. Clones of the runner
    /// share the cache.
    adaptive_convolution_high: std::sync::Arc<
        std::sync::Mutex<std::collections::HashMap<LensSpecialization, GatherPipelines>>,
    >,
    /// Exact plain-circle Accurate specializations without eclipses, with eclipsed bokeh and behind picture layers, built on first use.
    adaptive_convolution_circle: std::sync::Arc<[std::sync::OnceLock<GatherPipelines>; 3]>,
    /// Fused plain-circle Accurate specializations that walk the near tree once, for the same three cases, built
    /// on first use.
    adaptive_convolution_circle_fused: std::sync::Arc<[std::sync::OnceLock<GatherPipelines>; 3]>,
    /// Frame size and buffer of the last integral tree topology. Clones of the runner share it.
    integral_topology_cache: std::sync::Arc<std::sync::Mutex<Option<((u32, u32), wgpu::Buffer)>>>,
    /// Last apertures built and their inputs, most recently used first, reused while they are unchanged. Clones of
    /// the runner share them.
    aperture_cache: std::sync::Arc<std::sync::Mutex<Vec<CachedAperture>>>,
    /// Last shimmer pattern uploaded with its softness and rainbow, reused while those are unchanged. Clones of the runner share it.
    shimmer: std::sync::Arc<std::sync::Mutex<Option<([f32; 2], shimmer::ShimmerPattern)>>>,
    /// Dirt on the front glass, when the renderer was given an image of it.
    dirt: Option<lens_dirt::DirtTexture>,
    /// Map of the water drops, when the renderer was given one.
    water_map: Option<water_map::WaterMapTexture>,
    /// Last image of a water map and its texture, reused while it is unchanged. Clones of the runner share it.
    kept_water_map:
        std::sync::Arc<std::sync::Mutex<Option<(ndarray::Array3<f32>, wgpu::TextureView)>>>,
    /// Picture layers in front of the one that is rendered, when there are any.
    fronts: Option<std::sync::Arc<crate::runners::adaptive::Fronts>>,
    /// Pixels of the layers in front per pixel of the gather along one axis: two while a frame renders at half size.
    front_scale: i32,
    /// Whether the GPU work is submitted in small parts, so that a render stops soon.
    short_stops: bool,
    /// Held while a band of a gather with short stops runs. Clones of the runner share it.
    band_turn: std::sync::Arc<std::sync::Mutex<()>>,
    /// Last dirt image uploaded, reused while it is unchanged. Clones of the runner share it.
    kept_dirt:
        std::sync::Arc<std::sync::Mutex<Option<(ndarray::Array3<f32>, lens_dirt::DirtTexture)>>>,
    /// Accurate gather for streamed source cores, built on first use.
    adaptive_convolution_stream_high: std::sync::Arc<
        std::sync::Mutex<std::collections::HashMap<LensSpecialization, wgpu::ComputePipeline>>,
    >,
    /// Compaction pipeline that packs finalized RGBA into 16 bytes per pixel, built on first use.
    adaptive_stream_compact: std::sync::Arc<std::sync::OnceLock<wgpu::ComputePipeline>>,
    /// Focal and bokeh preview pipeline, built on first use.
    adaptive_preview: std::sync::Arc<std::sync::OnceLock<wgpu::ComputePipeline>>,
    /// Pipelines of the bright discs, one pair per lens flag combination and one for plain discs, built on first use.
    discs: std::sync::Arc<
        std::sync::Mutex<
            std::collections::HashMap<(LensSpecialization, bool), discs::DiscPipelines>,
        >,
    >,
    /// Diffusion and bloom pipelines, built on first use.
    post: std::sync::Arc<std::sync::OnceLock<post::PostPipelines>>,
    /// Water drop pipelines, built on first use.
    water: std::sync::Arc<std::sync::OnceLock<water::WaterPipelines>>,
    /// Pipelines of the water on the front glass, compiled on first use.
    wet_lens: std::sync::Arc<std::sync::OnceLock<wet_lens::WetLensPipelines>>,
    /// Pipeline that counts finished passes, built on first use.
    pass_mark: std::sync::Arc<std::sync::OnceLock<wgpu::ComputePipeline>>,
    /// Submitted passes that the next wait checks. Clones of the runner share them, except [`Self::with_own_checks`].
    unchecked_passes: std::sync::Arc<UncheckedPasses>,
    /// Whether the device was lost.
    device_state: share::DeviceState,
    /// Host-visible buffers kept for the next upload or readback. Clones of the runner share them.
    transfers: std::sync::Arc<transfer::Transfers>,
    /// Buffers that only the GPU uses, kept for the next render. Clones of the runner share them.
    working_buffers: std::sync::Arc<working::KeptWorkingBuffers>,
    /// Sample offset table buffer, created by `new_adaptive`.
    adaptive_sample_offsets: Option<wgpu::Buffer>,
    /// Threads that compile pipelines before a render needs them. Clones of the runner share them.
    #[cfg(not(target_arch = "wasm32"))]
    ahead: std::sync::Arc<compiling::Ahead>,
    /// Name of the graphics backend, such as Metal.
    backend_name: String,
    /// Name of the selected adapter as reported by WGPU.
    adapter_name: String,
}

/// Rejects non-finite or out-of-range prepared `CoC` (and non-finite source
/// pixels when `rgba` is given) before any GPU work is recorded.
///
/// # Errors
/// Returns `AdaptiveCocOutOfRange` when the CoC magnitude exceeds `max_radius_px`, or when any CoC or source value is not finite.
pub(crate) fn validate_adaptive_inputs(
    rgba: Option<&Array3<f32>>,
    coc: &ndarray::Array2<f32>,
    max_radius_px: f32,
) -> Result<()> {
    if !max_radius_px.is_finite()
        || max_radius_px < 0.0
        || any_value(&coc.view().into_dyn(), |value| {
            !value.is_finite() || value.abs() > max_radius_px + f32::EPSILON
        })
        || rgba.is_some_and(|rgba| any_value(&rgba.view().into_dyn(), |value| !value.is_finite()))
    {
        return Err(Error::AdaptiveCocOutOfRange);
    }
    Ok(())
}
/// Smallest alpha that counts as opaque.
const OPAQUE_ALPHA: f32 = 1.0 - 1.0e-6;

/// Returns true when `source` is RGBA and every pixel is opaque, which enables the opaque coverage restore. Rows are
/// scanned in bands at the same time: one thread took 4 ms per 1080p frame, before its gather could start.
pub(crate) fn source_is_opaque(source: &Array3<f32>) -> bool {
    const CHANNELS: usize = 4;
    if source.dim().2 != CHANNELS {
        return false;
    }
    match source.as_slice() {
        Some(values) => !crate::parallel::map_bands(values.len(), CHANNELS, |band| {
            values[band]
                .as_chunks::<CHANNELS>()
                .0
                .iter()
                .all(|pixel| pixel[CHANNELS - 1] >= OPAQUE_ALPHA)
        })
        .contains(&false),
        None => source
            .index_axis(ndarray::Axis(2), CHANNELS - 1)
            .iter()
            .all(|alpha| *alpha >= OPAQUE_ALPHA),
    }
}

/// Returns true when `test` holds for any of `values`.
fn any_value(values: &ndarray::ArrayViewD<'_, f32>, test: impl Fn(f32) -> bool + Sync) -> bool {
    match values.as_slice() {
        Some(slice) => crate::parallel::map_bands(slice.len(), 1, |band| {
            slice[band].iter().any(|value| test(*value))
        })
        .contains(&true),
        None => values.iter().any(|value| test(*value)),
    }
}

/// Returns the display name of a WGPU backend as shown in device descriptions.
fn backend_label(backend: wgpu::Backend) -> &'static str {
    match backend {
        wgpu::Backend::Vulkan => "Vulkan",
        wgpu::Backend::Metal => "Metal",
        wgpu::Backend::Dx12 => "DirectX 12",
        wgpu::Backend::Gl => "OpenGL",
        wgpu::Backend::BrowserWebGpu => "WebGPU",
        wgpu::Backend::Noop => "Unknown",
    }
}

/// Hands a mapped-buffer result to the reader waiting on `sender`. The reader is gone when the render
/// future was dropped before the map finished, and then nobody is left to inform.
pub(crate) fn complete_readback<T>(sender: futures_channel::oneshot::Sender<T>, result: T) {
    sender.send(result).ok();
}

/// Returns the sub-texel shift applied to the bokeh shape when the lens inverts the foreground shape.
pub(crate) fn disc_shift(lens: Option<&crate::convolve_settings::ConvolveSettings>) -> glam::Vec2 {
    lens.filter(|lens| {
        crate::convolve_settings::GlobalFlags::from_bits_retain(lens.flags)
            .contains(crate::convolve_settings::GlobalFlags::INVERSE_FOREGROUND_BOKEH_SHAPE)
    })
    .map_or(glam::Vec2::ZERO, |lens| {
        2.0 / lens.filter_resolution.as_vec2()
    })
}

/// Binds `buffer` at `binding`.
pub(crate) fn buffer_entry(binding: u32, buffer: &dyn Bindable) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: buffer.binding(),
    }
}

/// Binds `view` at `binding`.
pub(crate) fn view_entry(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

impl WgpuRunner {
    /// Creates a read-only storage buffer holding `contents`.
    pub(crate) fn storage_buffer(&self, label: &'static str, contents: &[u8]) -> wgpu::Buffer {
        let aligned = contents
            .len()
            .is_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT as usize);
        if contents.is_empty() || !aligned {
            return self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents,
                    usage: wgpu::BufferUsages::STORAGE,
                });
        }
        // A buffer mapped at creation is zero-filled before the copy; a queued write of the whole buffer is not. The
        // layer and tree uploads are tens of megabytes per frame.
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: contents.len() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.upload(&buffer, contents);
        buffer
    }

    /// Creates a uniform buffer holding `contents`.
    pub(crate) fn uniform_buffer(&self, label: &'static str, contents: &[u8]) -> wgpu::Buffer {
        self.device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage: wgpu::BufferUsages::UNIFORM,
            })
    }

    /// Creates a bind group for `pipeline` that binds each of `buffers` at its binding index.
    pub(crate) fn buffer_bind_group(
        &self,
        label: &'static str,
        pipeline: &wgpu::ComputePipeline,
        buffers: &[(u32, &dyn Bindable)],
    ) -> wgpu::BindGroup {
        let entries: Vec<_> = buffers
            .iter()
            .map(|(binding, buffer)| buffer_entry(*binding, *buffer))
            .collect();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        })
    }

    /// Blocks until the GPU work of this runner has finished, and checks that every pass ran to its end. With short
    /// stops it returns as soon as the caller asks to stop, so that the next render can prepare meanwhile.
    ///
    /// # Errors
    /// Returns `GpuWorkIncomplete` when the system aborted a pass, `AdaptiveCancelled` when the caller asked to stop, or
    /// an error when the device cannot be polled.
    pub(crate) fn wait_for_gpu(&self) -> Result<()> {
        let completed = self.unchecked_passes.wait(&self.device, self.short_stops)?;
        self.unchecked_passes.check(completed)?;
        if get_aborted() {
            return Err(Error::AdaptiveCancelled);
        }
        Ok(())
    }

    /// Creates a runner on the first suitable WGPU adapter. On macOS only the Metal backend is used; elsewhere all backends are tried.
    ///
    /// The high-performance adapter is tried first, then the fallback adapter. The device requests `FLOAT32_FILTERABLE`, a 16384 texture dimension limit and a buffer limit of 512 MiB or the adapter maximum, whichever is smaller.
    ///
    /// # Errors
    /// Returns `NoAdapter` when no adapter is found, or a wgpu error when the device cannot be created.
    pub async fn new() -> Result<Self> {
        #[cfg(target_os = "macos")]
        let backends = wgpu::Backends::METAL;

        #[cfg(not(target_os = "macos"))]
        let backends = wgpu::Backends::all();

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });

        let adapter = match instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
                apply_limit_buckets: false,
            })
            .await
        {
            Ok(adapter) => adapter,
            Err(_) => instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    force_fallback_adapter: true,
                    compatible_surface: None,
                    apply_limit_buckets: false,
                })
                .await
                .map_err(|_| Error::NoAdapter)?,
        };

        let info = adapter.get_info();
        let backend_name = backend_label(info.backend).to_string();
        let adapter_name = info.name.clone();

        // Raising a limit does not allocate a buffer. Retain enough capability
        // for complete 4K spatial context while bounding individual allocations.
        let supported_limits = adapter.limits();
        let adaptive_buffer_limit = (512_u64 * 1024 * 1024)
            .min(supported_limits.max_buffer_size)
            .min(supported_limits.max_storage_buffer_binding_size);
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("GPU Device"),
                experimental_features: ExperimentalFeatures::disabled(),
                required_limits: Limits {
                    max_storage_buffer_binding_size: adaptive_buffer_limit,
                    max_buffer_size: adaptive_buffer_limit,
                    max_texture_dimension_2d: supported_limits.max_texture_dimension_2d.min(16_384),
                    ..Default::default()
                },
                required_features: wgpu::Features::FLOAT32_FILTERABLE,
                default_queue: wgpu::QueueDescriptor::default(),
                memory_hints: wgpu::MemoryHints::default(),
                trace: wgpu::Trace::default(),
            })
            .await?;
        let device_state = share::DeviceState::watch(&device);

        Ok(Self {
            device,
            queue,
            adaptive_classifier: None,
            adaptive_propagation: None,
            adaptive_prepare_init: None,
            adaptive_prepare_jump: None,
            adaptive_prepare_compose: None,
            adaptive_pyramid: None,
            adaptive_pack: None,
            adaptive_pack_source: None,
            adaptive_summary: None,
            adaptive_integral_tree: None,
            adaptive_convolution_sampled: std::sync::Arc::default(),
            adaptive_convolution_high: std::sync::Arc::default(),
            adaptive_convolution_circle: std::sync::Arc::default(),
            adaptive_convolution_circle_fused: std::sync::Arc::default(),
            integral_topology_cache: std::sync::Arc::default(),
            aperture_cache: std::sync::Arc::default(),
            shimmer: std::sync::Arc::default(),
            dirt: None,
            water_map: None,
            kept_water_map: std::sync::Arc::default(),
            fronts: None,
            front_scale: 1,
            short_stops: false,
            band_turn: std::sync::Arc::default(),
            kept_dirt: std::sync::Arc::default(),
            adaptive_convolution_stream_high: std::sync::Arc::default(),
            adaptive_stream_compact: std::sync::Arc::default(),
            adaptive_preview: std::sync::Arc::default(),
            discs: std::sync::Arc::default(),
            post: std::sync::Arc::default(),
            water: std::sync::Arc::default(),
            wet_lens: std::sync::Arc::default(),
            pass_mark: std::sync::Arc::default(),
            unchecked_passes: std::sync::Arc::default(),
            device_state,
            transfers: std::sync::Arc::default(),
            working_buffers: std::sync::Arc::default(),
            adaptive_sample_offsets: None,
            #[cfg(not(target_arch = "wasm32"))]
            ahead: std::sync::Arc::default(),
            backend_name,
            adapter_name,
        })
    }

    /// Creates a runner and builds the classifier, prepare, pyramid, pack, integral tree and sample offset pipelines.
    /// # Errors
    /// Returns the errors from [`Self::new`].
    pub async fn new_adaptive() -> Result<Self> {
        let mut runner = Self::new().await?;
        let _compilation = crate::compiling::Compilation::start();
        runner.adaptive_classifier = Some(Self::create_adaptive_classifier(&runner.device));
        runner.adaptive_propagation = Some(Self::create_adaptive_propagation(&runner.device));
        let (initialize, jump_flood, compose_layers) =
            Self::create_adaptive_prepare_pipelines(&runner.device);
        runner.adaptive_prepare_init = Some(initialize);
        runner.adaptive_prepare_jump = Some(jump_flood);
        runner.adaptive_prepare_compose = Some(compose_layers);
        runner.adaptive_pyramid = Some(Self::create_adaptive_pyramid(&runner.device));
        runner.adaptive_pack = Some(Self::create_adaptive_pack(&runner.device));
        runner.adaptive_pack_source = Some(Self::create_adaptive_pack_source(&runner.device));
        runner.adaptive_summary = Some(Self::create_adaptive_summary(&runner.device));
        runner.adaptive_integral_tree = Some(Self::create_adaptive_integral_tree(&runner.device));
        runner.adaptive_sample_offsets = Some(Self::create_adaptive_sample_offsets(&runner.device));
        Ok(runner)
    }

    /// Returns the adapter and backend description, such as `Name - Metal`.
    pub(crate) fn device_description(&self) -> String {
        format!("{} - {}", self.adapter_name, self.backend_name)
    }
}

#[cfg(test)]
/// Tests for the WGPU backend display names.
mod tests {
    use super::backend_label;

    #[test]
    /// Verifies every WGPU backend maps to its readable device-description name.
    fn backend_label_names_every_backend() {
        assert_eq!(backend_label(wgpu::Backend::Vulkan), "Vulkan");
        assert_eq!(backend_label(wgpu::Backend::Metal), "Metal");
        assert_eq!(backend_label(wgpu::Backend::Dx12), "DirectX 12");
        assert_eq!(backend_label(wgpu::Backend::Gl), "OpenGL");
        assert_eq!(backend_label(wgpu::Backend::BrowserWebGpu), "WebGPU");
        assert_eq!(backend_label(wgpu::Backend::Noop), "Unknown");
    }
}
