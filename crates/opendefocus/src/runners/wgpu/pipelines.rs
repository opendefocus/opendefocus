//! Compute pipeline creation for the adaptive shaders. Each builder loads one embedded WGSL source and returns its pipeline.
use super::{GatherPipelines, WgpuRunner};
use crate::kernel::adaptive_gather_sample_offsets;
pub(super) use specialization::{LensSpecialization, eclipses_bokeh, is_layered};
use wgpu::util::DeviceExt;

/// Lens flags of a specialized exact gather pipeline.
mod specialization;
/// Binding of the near map, or its placeholder, in the gather layouts.
pub(in crate::runners::wgpu) const NEAR_MAP_BINDING: u32 = 19;
/// Binding of the shimmer pattern.
pub(in crate::runners::wgpu) const SHIMMER_BINDING: u32 = 20;
/// Binding of the sampler that repeats the shimmer pattern.
pub(in crate::runners::wgpu) const SHIMMER_SAMPLER_BINDING: u32 = 21;
/// Binding of the lens dirt.
pub(in crate::runners::wgpu) const DIRT_BINDING: u32 = 28;
/// Binding of the sampler that mirrors the lens dirt.
pub(in crate::runners::wgpu) const DIRT_SAMPLER_BINDING: u32 = 29;

/// Layout of a filterable float texture binding with views of `view_dimension`.
fn float_texture(view_dimension: wgpu::TextureViewDimension) -> wgpu::BindingType {
    wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension,
        multisampled: false,
    }
}

impl WgpuRunner {
    /// Creates the focal and bokeh preview compute pipeline.
    pub(super) fn create_adaptive_preview(device: &wgpu::Device) -> wgpu::ComputePipeline {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("WGPU preview rendering"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_PREVIEW_WGSL,
                "adaptive_preview.wgsl",
            )),
        });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Adaptive preview renderer"),
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    }

    /// Uploads the adaptive gather sample offset table to a GPU buffer.
    pub(super) fn create_adaptive_sample_offsets(device: &wgpu::Device) -> wgpu::Buffer {
        let offsets = adaptive_gather_sample_offsets();
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Adaptive circular gather sample pattern"),
            contents: bytemuck::cast_slice(&offsets),
            usage: wgpu::BufferUsages::STORAGE,
        })
    }

    /// Creates the pipelines of one gather variant: the sampled gather, or the exact Accurate gather with its far
    /// occlusion pass. The fused specialization applies only to the plain-circle case.
    /// The lens flags become constants of the sampled and the other exact pipelines; see [`LensSpecialization`].
    pub(super) fn create_gather_pipelines(
        device: &wgpu::Device,
        high: bool,
        plain_circle: bool,
        use_fused_capped_circle: bool,
        lens: LensSpecialization,
    ) -> GatherPipelines {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native adaptive convolution"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_CONVOLUTION_WGSL,
                "adaptive_convolution.wgsl",
            )),
        });
        let layout = Self::create_adaptive_convolution_layout(device);
        let create = |entry_point| {
            Self::create_adaptive_convolution(
                device,
                &shader,
                &layout,
                entry_point,
                plain_circle,
                use_fused_capped_circle,
                (!plain_circle).then_some(lens),
                [lens.eclipsed, lens.layered],
            )
        };
        if high {
            let (gather, far_occlusion) = join_compiles(
                || create("adaptive_convolution_high"),
                || create("adaptive_far_occlusion"),
            );
            GatherPipelines {
                gather,
                far_occlusion: Some(far_occlusion),
            }
        } else {
            GatherPipelines {
                gather: create("adaptive_convolution_sampled"),
                far_occlusion: None,
            }
        }
    }

    /// Creates the explicit pipeline layout shared by every adaptive convolution entry point.
    fn create_adaptive_convolution_layout(device: &wgpu::Device) -> wgpu::PipelineLayout {
        // Keep one resource contract for circular and spatial aperture kernels.
        let entries: Vec<_> = (0..16)
            .chain([
                NEAR_MAP_BINDING,
                SHIMMER_BINDING,
                SHIMMER_SAMPLER_BINDING,
                DIRT_BINDING,
                DIRT_SAMPLER_BINDING,
            ])
            .map(|binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: match binding {
                    0 | 11 => wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    1 | SHIMMER_SAMPLER_BINDING | DIRT_SAMPLER_BINDING => {
                        wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)
                    }
                    3..=7 | DIRT_BINDING => float_texture(wgpu::TextureViewDimension::D2),
                    14 | NEAR_MAP_BINDING | SHIMMER_BINDING => {
                        float_texture(wgpu::TextureViewDimension::D2Array)
                    }
                    _ => wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage {
                            read_only: binding != 2,
                        },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                },
                count: None,
            })
            .collect();
        let bindings = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Native adaptive convolution bindings"),
            entries: &entries,
        });
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Native adaptive convolution layout"),
            bind_group_layouts: &[Some(&bindings)],
            immediate_size: 0,
        })
    }

    /// Creates the adaptive convolution pipeline for `entry_point` of `shader` with the plain-circle and fused
    /// specializations.
    fn create_adaptive_convolution(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        layout: &wgpu::PipelineLayout,
        entry_point: &str,
        plain_circle: bool,
        use_fused_capped_circle: bool,
        lens: Option<LensSpecialization>,
        [eclipsed, layered]: [bool; 2],
    ) -> wgpu::ComputePipeline {
        let flags = lens.unwrap_or_default();
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Native adaptive convolution"),
            layout: Some(layout),
            module: shader,
            entry_point: Some(entry_point),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &[
                    ("PLAIN_CIRCLE", if plain_circle { 1.0 } else { 0.0 }),
                    (
                        "FUSED_CAPPED_CIRCLE",
                        if use_fused_capped_circle { 1.0 } else { 0.0 },
                    ),
                    ("LENS_SPECIALIZED", if lens.is_some() { 1.0 } else { 0.0 }),
                    ("ECLIPSED", if eclipsed { 1.0 } else { 0.0 }),
                    ("LAYERED", if layered { 1.0 } else { 0.0 }),
                    ("LENS_FLAGS", f64::from(flags.flags)),
                    ("NON_UNIFORM_FLAGS", f64::from(flags.non_uniform_flags)),
                ],
                ..Default::default()
            },
            cache: None,
        })
    }

    /// Creates the streamed Accurate gather pipeline, which binds 18 storage resources, with the lens feature
    /// switches of `lens` as constants.
    pub(super) fn create_adaptive_streaming_convolution(
        device: &wgpu::Device,
        lens: LensSpecialization,
    ) -> wgpu::ComputePipeline {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native adaptive streaming convolution"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_CONVOLUTION_WGSL,
                "adaptive_convolution.wgsl",
            )),
        });
        let entries: Vec<_> = (0..16)
            .chain([
                17,
                NEAR_MAP_BINDING,
                SHIMMER_BINDING,
                SHIMMER_SAMPLER_BINDING,
                DIRT_BINDING,
                DIRT_SAMPLER_BINDING,
            ])
            .map(|binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: match binding {
                    0 | 11 | 17 => wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    1 | SHIMMER_SAMPLER_BINDING | DIRT_SAMPLER_BINDING => {
                        wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)
                    }
                    3..=7 | DIRT_BINDING => float_texture(wgpu::TextureViewDimension::D2),
                    14 | NEAR_MAP_BINDING | SHIMMER_BINDING => {
                        float_texture(wgpu::TextureViewDimension::D2Array)
                    }
                    _ => wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage {
                            read_only: binding != 2,
                        },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                },
                count: None,
            })
            .collect();
        let bindings = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Native adaptive streaming convolution bindings"),
            entries: &entries,
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Native adaptive streaming convolution layout"),
            bind_group_layouts: &[Some(&bindings)],
            immediate_size: 0,
        });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Native adaptive streaming convolution"),
            layout: Some(&layout),
            module: &shader,
            entry_point: Some("adaptive_convolution_stream_high"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &[
                    ("PLAIN_CIRCLE", 0.0),
                    ("STREAMED", 1.0),
                    ("LENS_SPECIALIZED", 1.0),
                    ("ECLIPSED", if lens.eclipsed { 1.0 } else { 0.0 }),
                    ("LAYERED", if lens.layered { 1.0 } else { 0.0 }),
                    ("LENS_FLAGS", f64::from(lens.flags)),
                    ("NON_UNIFORM_FLAGS", f64::from(lens.non_uniform_flags)),
                ],
                ..Default::default()
            },
            cache: None,
        })
    }

    /// Creates the pipeline of the disc pass `entry_point` for `lens`, or for `plain` discs without one.
    pub(super) fn create_disc_pipeline(
        device: &wgpu::Device,
        entry_point: &str,
        lens: LensSpecialization,
        plain: bool,
    ) -> wgpu::ComputePipeline {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native adaptive discs"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_CONVOLUTION_WGSL,
                "adaptive_convolution.wgsl",
            )),
        });
        let switch = |on: bool| if on { 1.0 } else { 0.0 };
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(entry_point),
            layout: None,
            module: &shader,
            entry_point: Some(entry_point),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &[
                    ("PLAIN_CIRCLE", switch(plain)),
                    ("LENS_SPECIALIZED", switch(!plain)),
                    ("ECLIPSED", switch(lens.eclipsed)),
                    ("LAYERED", switch(lens.layered)),
                    ("LENS_FLAGS", f64::from(lens.flags)),
                    ("NON_UNIFORM_FLAGS", f64::from(lens.non_uniform_flags)),
                ],
                ..Default::default()
            },
            cache: None,
        })
    }

    /// Creates the pipeline that compacts streamed output into 16 bytes per pixel.
    pub(super) fn create_adaptive_stream_compact(device: &wgpu::Device) -> wgpu::ComputePipeline {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Adaptive streamed output compaction"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_CONVOLUTION_WGSL,
                "adaptive_convolution.wgsl",
            )),
        });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Adaptive streamed output compaction"),
            layout: None,
            module: &shader,
            entry_point: Some("adaptive_stream_compact"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    }

    /// Creates the layer pyramid reduction pipeline (entry point `reduce_layers`).
    pub(super) fn create_adaptive_pyramid(device: &wgpu::Device) -> wgpu::ComputePipeline {
        Self::create_native_layer_pipeline(device, "reduce_layers")
    }

    /// Creates the layer packing pipeline (entry point `pack_layers`).
    pub(super) fn create_adaptive_pack(device: &wgpu::Device) -> wgpu::ComputePipeline {
        Self::create_native_layer_pipeline(device, "pack_layers")
    }

    /// Creates the source colour pipeline (entry point `pack_source`).
    pub(super) fn create_adaptive_pack_source(device: &wgpu::Device) -> wgpu::ComputePipeline {
        Self::create_native_layer_pipeline(device, "pack_source")
    }

    /// Creates the integral tree pipeline (entry point `build_tree_level`).
    pub(super) fn create_adaptive_integral_tree(device: &wgpu::Device) -> wgpu::ComputePipeline {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native adaptive integral tree"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_INTEGRAL_TREE_WGSL,
                "adaptive_integral_tree.wgsl",
            )),
        });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Adaptive integral tree level"),
            layout: None,
            module: &shader,
            entry_point: Some("build_tree_level"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    }

    /// Creates the pipeline that counts a finished pass (entry point `mark_pass`).
    pub(super) fn create_pass_mark(device: &wgpu::Device) -> wgpu::ComputePipeline {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Finished pass mark"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_PASS_MARK_WGSL,
                "adaptive_pass_mark.wgsl",
            )),
        });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Finished pass mark"),
            layout: None,
            module: &shader,
            entry_point: Some("mark_pass"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    }

    /// Creates a compute pipeline from the pyramid shader for the given entry point.
    fn create_native_layer_pipeline(device: &wgpu::Device, entry: &str) -> wgpu::ComputePipeline {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native adaptive layer pyramid"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_PYRAMID_WGSL,
                "adaptive_pyramid.wgsl",
            )),
        });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(entry),
            layout: None,
            module: &shader,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    }

    /// Creates the three layer preparation pipelines: initialization, jump-flood step and composition.
    pub(super) fn create_adaptive_prepare_pipelines(
        device: &wgpu::Device,
    ) -> (
        wgpu::ComputePipeline,
        wgpu::ComputePipeline,
        wgpu::ComputePipeline,
    ) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native adaptive layer preparation"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_PREPARE_WGSL,
                "adaptive_prepare.wgsl",
            )),
        });
        let make = |label, entry_point| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: None,
                module: &shader,
                entry_point: Some(entry_point),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        (
            make("Adaptive layer seed initialization", "initialize"),
            make("Adaptive bounded background jump flood", "jump_flood"),
            make("Adaptive near/far layer preparation", "compose_layers"),
        )
    }

    /// Creates the tile classifier compute pipeline.
    pub(super) fn create_adaptive_classifier(device: &wgpu::Device) -> wgpu::ComputePipeline {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native adaptive tile classifier"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_CLASSIFIER_WGSL,
                "adaptive_classifier.wgsl",
            )),
        });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Adaptive tile feature classifier"),
            layout: None,
            module: &shader,
            entry_point: Some("classify"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    }

    /// Creates the jump-flood propagation compute pipeline.
    pub(super) fn create_adaptive_propagation(device: &wgpu::Device) -> wgpu::ComputePipeline {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Native adaptive tile classifier"),
            source: wgpu::ShaderSource::Wgsl(crate::kernel::wgsl(
                crate::kernel::ADAPTIVE_CLASSIFIER_WGSL,
                "adaptive_classifier.wgsl",
            )),
        });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Adaptive blur reach propagation"),
            layout: None,
            module: &shader,
            entry_point: Some("propagate"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    }
}

/// Runs two pipeline compilations at the same time and returns both pipelines. They take several hundred milliseconds
/// each on first use, and the driver compiles them independently.
#[cfg(not(target_arch = "wasm32"))]
fn join_compiles<T: Send>(first: impl FnOnce() -> T, second: impl FnOnce() -> T + Send) -> (T, T) {
    std::thread::scope(|scope| {
        let second = scope.spawn(second);
        let first = first();
        match second.join() {
            Ok(second) => (first, second),
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
}

/// Runs two pipeline compilations one after the other: the web has no threads.
#[cfg(target_arch = "wasm32")]
fn join_compiles<T>(first: impl FnOnce() -> T, second: impl FnOnce() -> T) -> (T, T) {
    (first(), second())
}
