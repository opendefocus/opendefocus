//! Draws the bright discs of Unified: sums the weights of every disc, then adds the discs up per pixel, in bands of
//! rows, with the lens functions of the gather shader.
/// Depths at which surfaces can hide lights.
mod depths;

use super::pipelines::{
    DIRT_BINDING, DIRT_SAMPLER_BINDING, SHIMMER_BINDING, SHIMMER_SAMPLER_BINDING,
};
use super::transfer::PendingReadback;
use super::{
    Bindable, GatherParams, LensSpecialization, NEAR_MAP_BINDING, WgpuRunner, buffer_entry,
    disc_shift, near_map::array_view, view_entry,
};
use crate::abort::get_aborted;
use crate::compiling::Compilation;
use crate::convolve_settings::ConvolveSettings;
use crate::error::{Error, Result};
use crate::renders::resize::MipmapBuffer;
use crate::runners::adaptive::{Fronts, NEAR_MAP_LEVELS};
use depths::Depths;
use ndarray::{Array2, ArrayView2, ArrayViewMut3, Axis, s};
use std::ops::Range;

/// Side in pixels of the tiles that list their discs (`DISC_TILE`).
const TILE: usize = 32;
/// Added to frame pixels in the shader and taken from the lens's frame region (`DISC_MARGIN`).
const MARGIN: i32 = 65536;
/// Threads per workgroup edge of the drawing pass.
const WORKGROUP_EDGE: u32 = 8;
/// Colour channels of a disc and of the layer that is read back.
const COLORS: usize = 3;
/// Disc weights that one submission works out at most, but for a single row of tiles. macOS aborts submissions of more
/// than about 0.6 s, and a cancelled render stops after the band that runs.
const BAND_WEIGHTS: usize = 1 << 24;
/// Bands that are submitted before the first of them is read back, so that the GPU does not wait for the host in
/// between. A cancelled render stops after the ones that run.
const BANDS_AT_ONCE: usize = 4;
/// Discs that one submission measures at most, for the same reason as [`BAND_WEIGHTS`].
const MEASURED_DISCS: usize = 256;
/// Share of [`BAND_WEIGHTS`] in a band when the render has to stop soon.
const SHORT_BAND_SHARE: usize = 4;

/// One bright disc, as the shader stores it (`Disc`).
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct Disc {
    /// Frame pixel (x, y) of the light.
    pub(crate) source: [f32; 2],
    /// Signed radius of the disc in pixels.
    pub(crate) radius: f32,
    /// Signed CoC of the light in pixels.
    pub(crate) coc: f32,
    /// Premultiplied RGB to spread over the disc.
    pub(crate) light: [f32; COLORS],
    /// Pixels that the disc reaches from the light.
    pub(crate) reach: f32,
    /// Smallest and largest foreground CoC that can cut the disc, zero without any.
    pub(crate) front: [f32; 2],
    /// Width in pixels of the light that the disc stands for.
    pub(crate) width: f32,
    /// Explicit padding that keeps the storage layout aligned.
    pub(crate) padding: f32,
}

/// Uniform parameters of the disc passes (`DiscParams`).
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct DiscParams {
    /// First frame pixel (x, y) of the band, and its size.
    band: [u32; 4],
    /// Tile columns.
    tiles_x: u32,
    /// Index of the band's first tile, or of the first disc to measure.
    first: u32,
    /// Largest CoC of the picture layers in front.
    front_reach: f32,
    /// Size of a pixel of the sampled gather in the discs' pixels.
    unit: f32,
    /// CoC between two depths at which surfaces can hide lights.
    depth_step: f32,
    /// Explicit padding that keeps the uniform layout aligned.
    padding: [f32; 3],
}

/// The frame that discs are drawn into.
pub(crate) struct DiscScene<'a> {
    /// Signed CoC of the whole frame in pixels, positive in the foreground.
    pub(crate) coc: &'a Array2<f32>,
    /// Row and column of the frame at which the drawn part starts.
    pub(crate) origin: [usize; 2],
    /// Size of a pixel of the sampled gather in the discs' pixels; the thresholds of its occlusion are in its pixels.
    pub(crate) unit: f32,
    /// The gather's uniform for the frame.
    pub(crate) lens: &'a ConvolveSettings,
    /// Aperture image, `None` for a disc.
    pub(crate) aperture: Option<&'a MipmapBuffer>,
    /// Front occupancy and CoC times occupancy per pixel of the frame, half floats, with eclipsed bokeh.
    pub(crate) near_map: Option<Vec<[u16; 4]>>,
}

/// The two pipelines of one lens.
#[derive(Debug, Clone)]
pub(super) struct DiscPipelines {
    /// Divides the light of every disc by the sum of its weights.
    measure: wgpu::ComputePipeline,
    /// Adds the discs up.
    draw: wgpu::ComputePipeline,
}

/// The discs that every tile of a part of the frame shows.
struct Tiles {
    /// Rows and columns of the frame that the tiles cover.
    area: [Range<usize>; 2],
    /// Tile columns.
    columns: usize,
    /// Where the list of each tile starts in `lists`, and of one more, then the lists. `disc_tiles` holds the
    /// cells and the masks of [`Depths`] after them.
    lists: Vec<u32>,
}

/// Returns the first and last tile along one axis that a disc around `source`, given from the start of the tiles,
/// reaches, of `count` tiles.
fn tiles_along(source: f32, reach: f32, count: usize) -> Range<usize> {
    let tile = |position: f32| (position.max(0.0) as usize / TILE).min(count);
    tile(source - reach)..(tile(source + reach) + usize::from(source + reach >= 0.0)).min(count)
}

impl Tiles {
    /// Lists the `discs` per tile of the part of the frame of `size` (rows, columns) from `origin` on that they reach.
    fn new(discs: &[Disc], origin: [usize; 2], size: [usize; 2]) -> Self {
        let area = [0, 1].map(|axis| {
            // `Disc::source` is (x, y).
            let ends = |sign: f32| {
                discs
                    .iter()
                    .map(move |disc| disc.source[1 - axis] + sign * disc.reach)
            };
            let (first, last) = (origin[axis] as f32, (origin[axis] + size[axis]) as f32);
            let start = ends(-1.0).fold(last, f32::min).clamp(first, last) as usize;
            let end = ends(1.0).fold(first, f32::max) + 1.0;
            start..(end.clamp(first, last) as usize).max(start)
        });
        let [rows, columns] = [0, 1].map(|axis: usize| area[axis].len().div_ceil(TILE));
        let reached = |disc: &Disc| {
            let [x, y] = [0, 1].map(|axis| disc.source[axis] - area[1 - axis].start as f32);
            let reach = disc.reach;
            tiles_along(y, reach, rows).flat_map(move |row| {
                let away = |at: f32, tile: usize| {
                    let start = (tile * TILE) as f32;
                    (start - at).max(at - start - (TILE - 1) as f32).max(0.0)
                };
                let down = away(y, row);
                tiles_along(x, reach, columns).filter_map(move |column| {
                    (down.hypot(away(x, column)) <= reach).then_some(row * columns + column)
                })
            })
        };
        let heads = rows * columns + 1;
        let mut lists = vec![0u32; heads];
        for tile in discs.iter().flat_map(reached) {
            lists[tile + 1] += 1;
        }
        lists[0] = heads as u32;
        for tile in 1..heads {
            lists[tile] += lists[tile - 1];
        }
        let mut next = lists[..heads - 1].to_vec();
        lists.resize(lists[heads - 1] as usize, 0);
        for (index, disc) in (0..).zip(discs) {
            for tile in reached(disc) {
                lists[next[tile] as usize] = index;
                next[tile] += 1;
            }
        }
        Self {
            area,
            columns,
            lists,
        }
    }

    /// Returns the rows of tiles per band: as many as need at most `heaviest` weights and `most` pixels, at least one.
    fn bands(&self, heaviest: usize, most: usize) -> Vec<Range<usize>> {
        let rows = self.area[0].len().div_ceil(TILE);
        let weights = |row: usize| {
            let [start, end] = [row, row + 1].map(|row| self.lists[row * self.columns] as usize);
            (end - start) * TILE * TILE
        };
        let mut bands: Vec<Range<usize>> = Vec::new();
        let mut work = 0;
        for row in 0..rows {
            work += weights(row);
            match bands.last_mut() {
                Some(band)
                    if work <= heaviest
                        && (row + 1 - band.start) * TILE * self.area[1].len() <= most =>
                {
                    band.end = row + 1;
                }
                _ => {
                    work = weights(row);
                    bands.push(row..row + 1);
                }
            }
        }
        bands
    }
}

/// What both passes bind besides their own buffers.
struct DiscBindings {
    /// Gather parameters, of which the disc shift is read (binding 0).
    settings: wgpu::Buffer,
    /// Clamped linear sampler (binding 1).
    sampler: wgpu::Sampler,
    /// Lens uniform (binding 11).
    lens: wgpu::Buffer,
    /// Aperture mip chain, or the CoC without one (binding 14).
    aperture: wgpu::TextureView,
    /// Shimmer pattern and its sampler, or the aperture and its sampler without one (bindings 20 and 21).
    shimmer: (wgpu::TextureView, wgpu::Sampler),
    /// The discs (binding 23).
    discs: wgpu::Buffer,
}

impl DiscBindings {
    /// Returns the bind group entries, with the `params` of one dispatch.
    fn entries<'b>(&'b self, params: &'b wgpu::Buffer) -> Vec<wgpu::BindGroupEntry<'b>> {
        let sampler = |binding, sampler| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::Sampler(sampler),
        };
        vec![
            buffer_entry(0, &self.settings as &dyn Bindable),
            sampler(1, &self.sampler),
            buffer_entry(11, &self.lens),
            view_entry(14, &self.aperture),
            view_entry(SHIMMER_BINDING, &self.shimmer.0),
            sampler(SHIMMER_SAMPLER_BINDING, &self.shimmer.1),
            buffer_entry(22, params),
            buffer_entry(23, &self.discs),
        ]
    }
}

impl WgpuRunner {
    /// Adds the `discs` to `render`, the part of the frame of `scene` from its origin on, each spread so that its weights
    /// over the frame sum to one: every stripe of a frame draws the same disc. A disc is hidden where a nearer surface
    /// covers it and dimmed by `transmittance`, the front-layer transmittance of each pixel of `render`. What picture
    /// layers in front leave of it gets brighter by what they cover, since they are composited over the result.
    ///
    /// # Errors
    /// Returns `SizeLimitExceeded` when the frame does not fit a texture, `AdaptiveCancelled` when aborted, and a GPU
    /// error when the work or the readback fails.
    pub(crate) async fn draw_discs(
        &self,
        render: &mut ArrayViewMut3<'_, f32>,
        transmittance: &ArrayView2<'_, f32>,
        scene: &DiscScene<'_>,
        discs: &[Disc],
    ) -> Result<()> {
        let (rows, columns, _) = render.dim();
        let mut tiles = Tiles::new(discs, scene.origin, [rows, columns]);
        if tiles.lists.len() <= tiles.lists[0] as usize {
            return Ok(());
        }
        let depths = Depths::new(&scene.coc.view(), discs, &tiles, scene.unit);
        tiles.lists.extend(depths.cells);
        tiles.lists.extend(depths.masks);
        let coc = scene.coc.as_slice().ok_or(Error::NonContiguousArray)?;
        let (height, width) = scene.coc.dim();
        let size = [width, height, 1];
        let coc = self.upload_mips(
            "Disc CoC",
            wgpu::TextureFormat::R32Float,
            size,
            &[bytemuck::cast_slice(coc)],
        )?;
        let near_map = scene.near_map.as_ref().map(|texels| {
            let texels: &[u8] = bytemuck::cast_slice(texels);
            self.upload_mips(
                "Disc near map",
                wgpu::TextureFormat::Rgba16Float,
                size,
                &[texels],
            )
        });
        let near_map = match near_map.transpose()? {
            Some(map) => map,
            None => self
                .upload_front_maps([width, height], scene.lens)?
                .unwrap_or_else(|| coc.clone()),
        };
        let near_map = array_view(&near_map);
        let (bindings, pipelines) = self.disc_bindings(scene, discs, &coc)?;
        let params = DiscParams {
            band: [0; 4],
            tiles_x: tiles.columns as u32,
            first: 0,
            front_reach: self.fronts().map_or(0.0, Fronts::reach),
            unit: scene.unit,
            depth_step: depths.step,
            padding: [0.0; 3],
        };
        let turn = self.take_band_turn()?;
        for first in (0..discs.len()).step_by(MEASURED_DISCS) {
            let count = MEASURED_DISCS.min(discs.len() - first) as u32;
            let first = first as u32;
            self.measure_discs(
                &bindings,
                &pipelines,
                &DiscParams { first, ..params },
                count,
            );
        }
        let corner = [
            scene.lens.full_region.x + scene.origin[1] as i32,
            scene.lens.full_region.y + scene.origin[0] as i32,
        ];
        let gain = self
            .fronts()
            .map(|fronts| fronts.gain((rows, columns), corner));
        let lists = self.storage_buffer("Disc tiles", bytemuck::cast_slice(&tiles.lists));
        let limits = self.device.limits();
        let pixels = limits.max_storage_buffer_binding_size / (COLORS * size_of::<f32>()) as u64;
        self.end_stage()?;
        drop(turn);
        let (heaviest, at_once) = if self.short_stops {
            (BAND_WEIGHTS / SHORT_BAND_SHARE, 1)
        } else {
            (BAND_WEIGHTS, BANDS_AT_ONCE)
        };
        for bands in tiles.bands(heaviest, pixels as usize).chunks(at_once) {
            if get_aborted() {
                return Err(Error::AdaptiveCancelled);
            }
            let mut layers = Vec::with_capacity(bands.len());
            let turn = self.take_band_turn()?;
            for band in bands {
                let [area_rows, area_columns] = &tiles.area;
                let first_row = area_rows.start + band.start * TILE;
                let part = first_row..(area_rows.start + band.end * TILE).min(area_rows.end);
                // Rows and columns of the render.
                let rows = part.start - scene.origin[0]..part.end - scene.origin[0];
                let columns =
                    area_columns.start - scene.origin[1]..area_columns.end - scene.origin[1];
                let front = transmittance.slice(s![rows.clone(), columns.clone()]);
                let mut front: Vec<f32> = front.iter().copied().collect();
                if let Some(gain) = &gain {
                    front.extend(gain.slice(s![rows.clone(), columns.clone()]));
                }
                let front = self.storage_buffer("Disc transmittance", bytemuck::cast_slice(&front));
                let params = DiscParams {
                    band: [
                        area_columns.start as u32,
                        part.start as u32,
                        area_columns.len() as u32,
                        part.len() as u32,
                    ],
                    first: (band.start * tiles.columns) as u32,
                    ..params
                };
                let own = [
                    view_entry(NEAR_MAP_BINDING, &near_map),
                    buffer_entry(24, &lists as &dyn Bindable),
                    view_entry(25, &coc),
                    buffer_entry(26, &front),
                    view_entry(
                        DIRT_BINDING,
                        self.dirt.as_ref().map_or(&coc, |dirt| &dirt.view),
                    ),
                    wgpu::BindGroupEntry {
                        binding: DIRT_SAMPLER_BINDING,
                        resource: wgpu::BindingResource::Sampler(
                            self.dirt
                                .as_ref()
                                .map_or(&bindings.sampler, |dirt| &dirt.sampler),
                        ),
                    },
                ];
                layers.push((
                    s![rows, columns, ..],
                    self.draw_band(&bindings, &pipelines, &params, &own),
                ));
            }
            self.wait_for_gpu()?;
            drop(turn);
            for (part, layer) in layers {
                layer
                    .read(|layer| add_layer(render.slice_mut(part), bytemuck::cast_slice(layer)))
                    .await?;
            }
        }
        Ok(())
    }

    /// Returns the pipelines for the lens of `scene` and what both of them bind. `coc` stands in for the textures that
    /// the lens does not need.
    ///
    /// # Errors
    /// Returns an error when the aperture is malformed or a texture is too large.
    fn disc_bindings(
        &self,
        scene: &DiscScene<'_>,
        discs: &[Disc],
        coc: &wgpu::TextureView,
    ) -> Result<(DiscBindings, DiscPipelines)> {
        let (height, width) = scene.coc.dim();
        let mut lens = super::gather::native_lens(
            Some(scene.lens),
            width as u32,
            height as u32,
            0.0,
            scene.aperture,
        );
        let pipelines = self.disc_pipelines(
            LensSpecialization::of(&lens),
            super::gather::is_plain_circle(Some(scene.lens), scene.aperture.is_some()),
        );
        let shift = disc_shift(Some(scene.lens));
        let aperture = scene.aperture.map(|aperture| {
            let texture = self.upload_aperture_texture(aperture, Some(scene.lens), false)?;
            Ok::<_, Error>(texture.create_view(&super::gather::APERTURE_VIEW))
        });
        let aperture = match aperture {
            Some(view) => view?,
            None => coc.texture().create_view(&super::gather::APERTURE_VIEW),
        };
        let mips = scene
            .aperture
            .map_or(0, |aperture| aperture.get_images_view().len() - 1);
        // The maps of the picture layers in front are read at the level that fits the width of a light.
        let layered = self.fronts().is_some();
        let levels = if layered {
            mips.max(NEAR_MAP_LEVELS as usize)
        } else {
            mips
        };
        let sampler = self.gather_sampler(scene.aperture.is_some() || layered, levels as f32);
        let shimmer = self.shimmer_pattern(&lens)?.map_or_else(
            || (aperture.clone(), sampler.clone()),
            |pattern| (pattern.view, pattern.sampler),
        );
        lens.full_region.x -= MARGIN;
        lens.full_region.y -= MARGIN;
        let settings = GatherParams {
            frame: [width as u32, height as u32, 0, 0],
            tile_origin: [0; 2],
            source_opaque: 0,
            first_row: 0,
            samples: [0; 4],
            radius: [0.0, 0.0, shift.x, shift.y],
        };
        let bindings = DiscBindings {
            settings: self.uniform_buffer("Disc settings", bytemuck::bytes_of(&settings)),
            sampler,
            lens: self.uniform_buffer("Disc lens", bytemuck::bytes_of(&lens)),
            aperture,
            shimmer,
            discs: self.storage_buffer("Discs", bytemuck::cast_slice(discs)),
        };
        Ok((bindings, pipelines))
    }

    /// Returns the disc pipelines for `lens`, or for `plain` discs without one, creating them on first use.
    pub(super) fn disc_pipelines(&self, lens: LensSpecialization, plain: bool) -> DiscPipelines {
        // A poisoned lock still holds a valid cache: entries are inserted whole.
        self.discs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry((lens, plain))
            .or_insert_with(|| {
                Compilation::during(|| {
                    let [measure, draw] = ["measure_discs", "draw_discs"]
                        .map(|entry| Self::create_disc_pipeline(&self.device, entry, lens, plain));
                    DiscPipelines { measure, draw }
                })
            })
            .clone()
    }

    /// Submits the pass that divides the light of `count` discs from the first of `params` on by their weights.
    fn measure_discs(
        &self,
        bindings: &DiscBindings,
        pipelines: &DiscPipelines,
        params: &DiscParams,
        count: u32,
    ) {
        let uniform = self.uniform_buffer("Disc parameters", bytemuck::bytes_of(params));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Disc measure"),
            layout: &pipelines.measure.get_bind_group_layout(0),
            entries: &bindings.entries(&uniform),
        });
        let mut encoder = self.recorder("Disc measure");
        encoder.dispatch("Disc measure", &pipelines.measure, &bind_group, [count, 1]);
        encoder.submit();
    }

    /// Submits the drawing of the band of `params`, with the bind group entries `own` that only this pass has, and returns
    /// the readback of its RGB, row by row.
    fn draw_band(
        &self,
        bindings: &DiscBindings,
        pipelines: &DiscPipelines,
        params: &DiscParams,
        own: &[wgpu::BindGroupEntry<'_>],
    ) -> PendingReadback {
        let [_, _, columns, rows] = params.band;
        let uniform = self.uniform_buffer("Disc parameters", bytemuck::bytes_of(params));
        let bytes = u64::from(columns) * u64::from(rows) * (COLORS * size_of::<f32>()) as u64;
        let layer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Disc layer"),
            size: bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut entries = bindings.entries(&uniform);
        entries.extend_from_slice(own);
        entries.push(buffer_entry(27, &layer as &dyn Bindable));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Disc band"),
            layout: &pipelines.draw.get_bind_group_layout(0),
            entries: &entries,
        });
        let groups = [columns, rows].map(|side| side.div_ceil(WORKGROUP_EDGE));
        let mut encoder = self.recorder("Disc band");
        encoder.dispatch("Disc band", &pipelines.draw, &bind_group, groups);
        let pending = self.encode_readback(&mut encoder, "Disc readback", &[(&layer, 0, bytes)]);
        encoder.submit();
        pending
    }
}

/// Adds the RGB of `layer`, row by row, to the first channels of `render`, which covers the same pixels.
fn add_layer(mut render: ArrayViewMut3<'_, f32>, layer: &[f32]) {
    let (_, columns, _) = render.dim();
    let rows = crate::parallel::band_rows(render.dim());
    crate::parallel::run_all(
        render
            .axis_chunks_iter_mut(Axis(0), rows)
            .zip(layer.chunks(rows * columns * COLORS))
            .map(|(mut band, layer)| {
                move || {
                    let pixels = band
                        .rows_mut()
                        .into_iter()
                        .zip(layer.as_chunks::<COLORS>().0);
                    for (mut pixel, light) in pixels {
                        for (value, light) in pixel.iter_mut().zip(light) {
                            *value += light;
                        }
                    }
                }
            })
            .collect(),
    );
}

#[cfg(test)]
/// Tests of the tile lists.
mod tests {
    use super::*;

    /// A disc at `source` (x, y) that reaches `reach` pixels.
    fn disc(source: [f32; 2], reach: f32) -> Disc {
        Disc {
            source,
            reach,
            ..bytemuck::Zeroable::zeroed()
        }
    }

    #[test]
    /// Every pixel that a disc reaches lies in the area, in a tile that lists the disc, and each tile is in one band.
    fn tiles_list_every_disc_that_reaches_them() {
        let discs = [
            disc([100.0, 70.0], 20.0),
            disc([-10.0, 300.0], 45.0),
            disc([500.0, 90.0], 3.0),
            disc([130.0, 75.0], 60.0),
        ];
        let (origin, size) = ([10, 5], [400, 480]);
        let tiles = Tiles::new(&discs, origin, size);
        assert_eq!(tiles.area, [15..346, 5..485]);
        for row in origin[0]..origin[0] + size[0] {
            for column in origin[1]..origin[1] + size[1] {
                for (index, disc) in discs.iter().enumerate() {
                    let away = [column as f32 - disc.source[0], row as f32 - disc.source[1]];
                    if away[0].hypot(away[1]) > disc.reach {
                        continue;
                    }
                    let [rows, columns] = &tiles.area;
                    let tile =
                        (row - rows.start) / TILE * tiles.columns + (column - columns.start) / TILE;
                    let list = tiles.lists[tile] as usize..tiles.lists[tile + 1] as usize;
                    assert!(
                        tiles.lists[list].contains(&(index as u32)),
                        "{row} {column}"
                    );
                }
            }
        }
        let whole = tiles.bands(BAND_WEIGHTS, usize::MAX);
        assert_eq!((whole.len(), &whole[0]), (1, &(0..11)));
        assert_eq!(
            tiles.bands(BAND_WEIGHTS, 480 * TILE * 4),
            [0..4, 4..8, 8..11]
        );
        assert_eq!(tiles.bands(BAND_WEIGHTS, 1).len(), 11);
    }

    #[test]
    /// Discs that miss the drawn part, or none at all, leave nothing to draw.
    fn discs_outside_leave_no_tiles() {
        for discs in [vec![], vec![disc([500.0, 500.0], 20.0)]] {
            let tiles = Tiles::new(&discs, [0, 0], [100, 100]);
            assert_eq!(tiles.lists.len(), tiles.lists[0] as usize);
        }
    }
}
