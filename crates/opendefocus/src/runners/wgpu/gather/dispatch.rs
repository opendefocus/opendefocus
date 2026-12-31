//! Binds the adaptive gather resources, selects its pipeline and runs the pass with readback.
use super::super::{
    DIRT_BINDING, DIRT_SAMPLER_BINDING, GatherParams, LensSpecialization, NEAR_MAP_BINDING,
    SHIMMER_BINDING, SHIMMER_SAMPLER_BINDING, Turn, WgpuRunner, WorkingBuffer, buffer_entry,
    view_entry,
};
use super::{completion, short_bands::ShortBands};
use crate::compiling::Compilation;
use crate::error::Result;
use ndarray::Array3;
use std::time::{Duration, Instant};

/// Work of the first band of an exact gather, in the unit of [`exact_gather_work`]: about 50 ms on an M1 Max.
const FIRST_BAND_WORK: f32 = 2.0e7;
/// Work of one source pixel under an image aperture, relative to one pixel of the radius of a disc.
const APERTURE_PIXEL_WORK: f32 = 8.0;
/// Time a band of an exact gather should take. Each band is its own submission: macOS aborts submissions that run for
/// longer than about 0.6 s, and a cancelled render stops after the band that runs. Every band costs about a millisecond.
const BAND_TIME: Duration = Duration::from_millis(100);
/// Pixels under which a band leaves much of the GPU idle: it then takes as long as its slowest pixels, however few rows
/// it has. Bands that kept shrinking towards [`BAND_TIME`] ended at 8 rows and took up to four times as long per frame.
const SHORT_BAND_PIXELS: u32 = 1 << 17;
/// Time a band of up to [`SHORT_BAND_PIXELS`] may take, well under the time at which macOS aborts it.
const SHORT_BAND_TIME: Duration = Duration::from_millis(250);
/// Largest growth from one band to the next beyond [`BAND_TIME`]. With [`BAND_GROWTH`] a band took rows from the next
/// ones, which would have been faster together.
const SHORT_BAND_GROWTH: f32 = 2.0;
/// Largest growth from one band to the next, since the rows seen so far may be cheaper than those that follow.
const BAND_GROWTH: f32 = 8.0;

/// Estimates the work of an exact gather of `pixels` pixels. A disc is summed along its edge, but an image aperture may
/// read every source pixel within `max_radius_px`.
pub(super) fn exact_gather_work(pixels: usize, max_radius_px: f32, image_aperture: bool) -> f32 {
    let radius = max_radius_px.max(1.0);
    let per_pixel = if image_aperture {
        APERTURE_PIXEL_WORK * radius * radius
    } else {
        radius
    };
    pixels as f32 * per_pixel
}

/// Returns the rows of the first band of a gather of `height` rows and `work`: all of them when the work is short.
fn first_band_rows(height: u32, work: f32) -> u32 {
    let rows = height as f32 * (FIRST_BAND_WORK / work.max(1.0)).min(1.0);
    (rows as u32).div_ceil(completion::GROUP_SIDE).max(1) * completion::GROUP_SIDE
}

/// Returns the rows of the band after one of `rows` rows of `width` pixels that took `elapsed`.
fn next_band_rows(rows: u32, width: u32, elapsed: Duration) -> u32 {
    let groups_within = |time: Duration, growth: f32| {
        let factor = time.as_secs_f32() / elapsed.as_secs_f32().max(f32::EPSILON);
        ((rows / completion::GROUP_SIDE) as f32 * factor.min(growth)) as u32
    };
    let short = SHORT_BAND_PIXELS / (width.max(1) * completion::GROUP_SIDE);
    let groups = groups_within(BAND_TIME, BAND_GROWTH)
        .max(groups_within(SHORT_BAND_TIME, SHORT_BAND_GROWTH).min(short));
    groups.max(1) * completion::GROUP_SIDE
}

/// Every resource the gather shader binds, borrowed for the lifetime of one dispatch.
pub(super) struct GatherBindings<'a> {
    /// Frame, tile and sample parameters; every band binds its own copy (binding 0).
    pub(super) params: GatherParams,
    /// Clamped linear sampler (binding 1).
    pub(super) sampler: &'a wgpu::Sampler,
    /// Output storage buffer, all zeros (binding 2).
    pub(super) output: &'a WorkingBuffer,
    /// Source image view (binding 3, and 14 when there is no aperture).
    pub(super) source_view: &'a wgpu::TextureView,
    /// Near layer colour view (binding 4).
    pub(super) near_color_view: &'a wgpu::TextureView,
    /// Far layer colour view (binding 5).
    pub(super) far_color_view: &'a wgpu::TextureView,
    /// Near layer metadata view (binding 6).
    pub(super) near_metadata_view: &'a wgpu::TextureView,
    /// Far layer metadata view (binding 7).
    pub(super) far_metadata_view: &'a wgpu::TextureView,
    /// Tile classes (binding 8).
    pub(super) classes: &'a wgpu::Buffer,
    /// Sample offset table (binding 9).
    pub(super) sample_offsets: &'a wgpu::Buffer,
    /// Packed near/far search radii per tile (binding 10).
    pub(super) search_radii: &'a wgpu::Buffer,
    /// Lens uniform (binding 11).
    pub(super) lens: &'a wgpu::Buffer,
    /// Near and far integral hierarchies (bindings 12 and 13).
    pub(super) integral_nodes: [&'a WorkingBuffer; 2],
    /// Aperture mip chain view, or the source view when there is no aperture (binding 14).
    pub(super) aperture_view: &'a wgpu::TextureView,
    /// Exclusive subtree end of each integral node (binding 15).
    pub(super) topology: &'a wgpu::Buffer,
    /// Near map view, or the source as an array without eclipsed bokeh and layers in front (binding 19).
    pub(super) near_map_view: &'a wgpu::TextureView,
    /// Shimmer pattern, or the aperture view without shimmer (binding 20).
    pub(super) shimmer_view: &'a wgpu::TextureView,
    /// Sampler of the shimmer pattern, or the gather's without shimmer (binding 21).
    pub(super) shimmer_sampler: &'a wgpu::Sampler,
    /// Lens dirt, or the source view without it (binding 28).
    pub(super) dirt_view: &'a wgpu::TextureView,
    /// Sampler of the lens dirt, or the gather's without it (binding 29).
    pub(super) dirt_sampler: &'a wgpu::Sampler,
}

impl GatherBindings<'_> {
    /// Returns the bind group entries in binding order, with the parameters of one band.
    fn entries<'b>(&'b self, params: &'b wgpu::Buffer) -> Vec<wgpu::BindGroupEntry<'b>> {
        vec![
            buffer_entry(0, params),
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(self.sampler),
            },
            buffer_entry(2, self.output),
            view_entry(3, self.source_view),
            view_entry(4, self.near_color_view),
            view_entry(5, self.far_color_view),
            view_entry(6, self.near_metadata_view),
            view_entry(7, self.far_metadata_view),
            buffer_entry(8, self.classes),
            buffer_entry(10, self.search_radii),
            buffer_entry(9, self.sample_offsets),
            buffer_entry(11, self.lens),
            view_entry(14, self.aperture_view),
            buffer_entry(12, self.integral_nodes[0]),
            buffer_entry(13, self.integral_nodes[1]),
            buffer_entry(15, self.topology),
            view_entry(NEAR_MAP_BINDING, self.near_map_view),
            view_entry(SHIMMER_BINDING, self.shimmer_view),
            wgpu::BindGroupEntry {
                binding: SHIMMER_SAMPLER_BINDING,
                resource: wgpu::BindingResource::Sampler(self.shimmer_sampler),
            },
            view_entry(DIRT_BINDING, self.dirt_view),
            wgpu::BindGroupEntry {
                binding: DIRT_SAMPLER_BINDING,
                resource: wgpu::BindingResource::Sampler(self.dirt_sampler),
            },
        ]
    }
}

/// The pipelines of one gather variant.
#[derive(Debug, Clone)]
pub(in crate::runners::wgpu) struct GatherPipelines {
    /// The gather over every requested pixel.
    pub(in crate::runners::wgpu) gather: wgpu::ComputePipeline,
    /// The exact far occlusion pass, run before the gather: it leaves in each pixel's output slots the far sources
    /// that a nearer far surface hides there, which the gather subtracts. It is a separate pipeline so that the
    /// exact gather keeps its register budget; Fast has none.
    pub(in crate::runners::wgpu) far_occlusion: Option<wgpu::ComputePipeline>,
}

impl WgpuRunner {
    /// Returns the convolution pipelines for the gather variant, creating them on first use.
    /// Exact Accurate gathers use the integral traversal, with specialisations for the plain circle.
    pub(super) fn gather_pipeline(
        &self,
        use_integrals: bool,
        plain_circle: bool,
        fused_capped_circle: bool,
        lens: LensSpecialization,
    ) -> GatherPipelines {
        let (cell, high, plain, fused) = if use_integrals && plain_circle {
            if fused_capped_circle {
                (&self.adaptive_convolution_circle_fused, true, true, true)
            } else {
                (&self.adaptive_convolution_circle, true, true, false)
            }
        } else {
            let cache = if use_integrals {
                &self.adaptive_convolution_high
            } else {
                &self.adaptive_convolution_sampled
            };
            // A poisoned lock still holds a valid cache: entries are inserted whole.
            let mut specialized = cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            return specialized
                .entry(lens)
                .or_insert_with(|| {
                    if !use_integrals {
                        // Fast also draws highlights as discs, and gathers the pixels near the focus exactly.
                        self.compile_ahead(move |runner| {
                            runner.disc_pipelines(lens, plain_circle);
                        });
                        self.compile_ahead(move |runner| {
                            runner.gather_pipeline(true, plain_circle, false, lens);
                        });
                    }
                    Compilation::during(|| {
                        Self::create_gather_pipelines(
                            &self.device,
                            use_integrals,
                            false,
                            false,
                            lens,
                        )
                    })
                })
                .clone();
        };
        cell[usize::from(lens.eclipsed) + usize::from(lens.layered)]
            .get_or_init(|| {
                Compilation::during(|| {
                    Self::create_gather_pipelines(&self.device, high, plain, fused, lens)
                })
            })
            .clone()
    }

    /// Returns the streamed Accurate gather pipeline specialized for `lens`, creating it on first use.
    pub(in crate::runners::wgpu) fn stream_pipeline(
        &self,
        lens: LensSpecialization,
    ) -> wgpu::ComputePipeline {
        // A poisoned lock still holds a valid cache: entries are inserted whole.
        self.adaptive_convolution_stream_high
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(lens)
            .or_insert_with(|| {
                Compilation::during(|| {
                    Self::create_adaptive_streaming_convolution(&self.device, lens)
                })
            })
            .clone()
    }

    /// Submits the gather of `rows` pixel rows from `first_row` of a frame `width` pixels wide.
    fn submit_band(
        &self,
        pipelines: &GatherPipelines,
        bindings: &GatherBindings<'_>,
        width: u32,
        (first_row, rows): (u32, u32),
    ) {
        let params = self.uniform_buffer(
            "Adaptive gather parameters",
            bytemuck::bytes_of(&GatherParams {
                first_row,
                ..bindings.params
            }),
        );
        // Both pipelines of a variant share one explicit layout, so one bind group serves them.
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Adaptive gather bindings"),
            layout: &pipelines.gather.get_bind_group_layout(0),
            entries: &bindings.entries(&params),
        });
        let mut encoder = self.recorder("Adaptive gather band");
        encoder.pass("Adaptive smooth/detail gathers", |pass| {
            // The gather of a pixel reads what the far occlusion pass leaves in its output slots, so that pass runs
            // first.
            for pipeline in pipelines.far_occlusion.iter().chain([&pipelines.gather]) {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &bind_group, &[]);
                pass.dispatch_workgroups(
                    width.div_ceil(completion::GROUP_SIDE),
                    rows.div_ceil(completion::GROUP_SIDE),
                    1,
                );
            }
        });
        encoder.submit();
    }

    /// Dispatches the gather over a `width` by `height` frame and reads the five-channel result of `output_size` bytes
    /// back. The more `work` the gather is (see [`exact_gather_work`]), the smaller the band of rows it starts with. With
    /// `short` bands their sizes come from there. The first band is submitted on `turn`.
    ///
    /// # Errors
    /// Returns an error when the GPU work fails, did not complete or the readback cannot be mapped.
    pub(super) async fn run_gather(
        &self,
        pipelines: &GatherPipelines,
        bindings: &GatherBindings<'_>,
        (width, height, output_size): (u32, u32, u64),
        work: f32,
        mut short: Option<ShortBands>,
        turn: &Turn,
    ) -> Result<Array3<f32>> {
        let marks_size = completion::marks_size(width, height);
        let marks_offset = bindings.output.size() - marks_size;
        let mut rows = first_band_rows(height, work);
        let mut first_row = 0;
        let mut band_turn = None;
        while first_row < height {
            if let Some(short) = &short {
                rows = short.rows(first_row);
            }
            rows = rows.min(height - first_row);
            let mut started = None;
            // The turn of this render comes first: the one it waits for would otherwise wait for the turn of its band.
            let mut submit = || {
                drop(band_turn.take());
                band_turn = self.take_band_turn()?;
                started = cfg!(not(target_arch = "wasm32")).then(Instant::now);
                self.submit_band(pipelines, bindings, width, (first_row, rows));
                Ok(())
            };
            if first_row == 0 {
                turn.take(submit)?;
            } else {
                submit()?;
            }
            let band = first_row;
            first_row += rows;
            if first_row < height {
                self.wait_for_gpu()?;
                if let (Some(short), Some(started)) = (&mut short, started) {
                    short.note(band, rows, started.elapsed());
                }
                // The web has no clock here and does not wait for the band, so its bands keep the size of the first.
                rows = started.map_or(rows, |started| {
                    next_band_rows(rows, width, started.elapsed())
                });
            }
        }
        let mut encoder = self.recorder("Adaptive gather readback");
        let parts = [
            (bindings.output.raw(), 0, output_size),
            (bindings.output.raw(), marks_offset, marks_size),
        ];
        let pending = self.encode_readback(&mut encoder, "Adaptive gather readback", &parts);
        encoder.submit();
        self.wait_for_gpu()?;
        drop(band_turn);
        let pixels = pending
            .read(|bytes| {
                let (pixels, marks) = bytes.split_at(output_size as usize);
                completion::check(
                    bytemuck::cast_slice(marks),
                    pipelines.far_occlusion.is_some(),
                )?;
                Ok::<_, crate::error::Error>(crate::parallel::copied(bytemuck::cast_slice(pixels)))
            })
            .await??;
        let size = (
            height as usize,
            width as usize,
            super::GATHER_OUTPUT_CHANNELS,
        );
        Ok(Array3::from_shape_vec(size, pixels)?)
    }
}

/// Tests of the band sizes.
#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies that a short gather is one band and a long one starts with a small band.
    #[test]
    fn test_first_band_holds_a_bounded_share_of_the_work() {
        let disc = exact_gather_work(1920 * 1080, 64.0, false);
        let image = exact_gather_work(192 * 160, 64.0, true);
        assert_eq!(first_band_rows(1080, disc), 168);
        assert_eq!(first_band_rows(160, image), 8);
        assert!(first_band_rows(1080, disc / 10.0) >= 1080);
        assert!(first_band_rows(1080, 0.0) >= 1080);
    }

    /// Verifies that bands shrink and grow towards the wanted time in whole workgroups, never to nothing.
    #[test]
    fn test_next_band_rows_follows_the_time_of_the_last_band() {
        assert_eq!(next_band_rows(256, 1920, BAND_TIME), 256);
        assert_eq!(next_band_rows(256, 1920, BAND_TIME * 2), 128);
        assert_eq!(next_band_rows(64, 1920, BAND_TIME / 100), 512);
        assert_eq!(next_band_rows(8, 1920, BAND_TIME * 100), 8);
        assert_eq!(next_band_rows(8, 1920, Duration::ZERO), 64);
    }

    /// Verifies that a band too short to fill the GPU may take longer, but never as long as macOS allows.
    #[test]
    fn test_short_bands_do_not_shrink_to_a_few_rows() {
        assert_eq!(next_band_rows(64, 1920, BAND_TIME * 2), 64);
        assert_eq!(next_band_rows(64, 1920, SHORT_BAND_TIME * 2), 32);
        assert_eq!(next_band_rows(128, 960, BAND_TIME * 2), 136);
        assert_eq!(next_band_rows(256, 1920, BAND_TIME * 8), 64);
        assert_eq!(next_band_rows(8, 1920, BAND_TIME), 16);
    }
}
