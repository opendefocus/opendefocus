//! What a gather needs to know about its prepared layers: the reach of every tile and the narrow focus crossings.
//! `adaptive_summary.wgsl` computes the same on the GPU; the host version serves caller-provided layers.
use super::search_radii::adaptive_search_radii;
use super::subpixel::{CROSSING_BITS_PER_PIXEL, focus_crossing_axes, repair_crossings};
use super::{AdaptiveLayerPixel, PreparedLayers};
use crate::convolve_settings::ConvolveSettings;
use ndarray::Array3;

/// Tile edge length in pixels.
const TILE_SIZE: usize = 16;
/// Pixels whose crossings share one word.
pub(crate) const PIXELS_PER_WORD: usize = 8;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
/// Prepared pixels of one 16 px tile, `Tile` of the summary shader.
pub(crate) struct TileSummary {
    /// Farthest CoC of the valid far pixels, zero or negative.
    pub(crate) far_coc: f32,
    /// Largest CoC of the valid near pixels, zero or positive.
    pub(crate) near_coc: f32,
    /// Valid near pixels exactly at the largest radius.
    pub(crate) capped: u32,
    /// Valid near pixels.
    pub(crate) near_pixels: u32,
    /// Pixels with a CoC or coverage outside its range.
    pub(crate) invalid: u32,
}

impl TileSummary {
    /// Adds `pixel` of a frame prepared for discs up to `max_radius_px`.
    fn add(&mut self, pixel: &AdaptiveLayerPixel, max_radius_px: f32) {
        let valid = pixel.near_coc.is_finite()
            && pixel.far_coc.is_finite()
            && (0.0..=1.0).contains(&pixel.near_valid)
            && (0.0..=1.0).contains(&pixel.far_valid);
        self.invalid += u32::from(!valid);
        if pixel.near_valid > 0.0 {
            self.near_coc = self.near_coc.max(pixel.near_coc);
            self.near_pixels += 1;
            #[allow(
                clippy::float_cmp,
                reason = "exact equality against the radius limit identifies capped CoC samples"
            )]
            let capped = pixel.near_coc == max_radius_px;
            self.capped += u32::from(capped);
        }
        if pixel.far_valid > 0.0 {
            self.far_coc = self.far_coc.min(pixel.far_coc);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
/// Summary of the prepared layers of one frame.
pub(crate) struct LayerSummary {
    /// Width and height of the frame in pixels.
    pub(crate) size: [usize; 2],
    /// Position of the frame in its first tile.
    pub(crate) tile_origin: glam::UVec2,
    /// The tiles, row by row.
    pub(crate) tiles: Vec<TileSummary>,
    /// Result of [`focus_crossing_axes`] for every pixel, [`PIXELS_PER_WORD`] in a word from its lowest bits on. Every
    /// row starts a new word.
    pub(crate) crossings: Vec<u32>,
}

/// Returns the columns and rows of tiles that a frame of `size` at `tile_origin` in its first tile covers.
pub(crate) fn tile_grid([width, height]: [usize; 2], tile_origin: glam::UVec2) -> [usize; 2] {
    [
        (width + tile_origin.x as usize).div_ceil(TILE_SIZE),
        (height + tile_origin.y as usize).div_ceil(TILE_SIZE),
    ]
}

impl LayerSummary {
    /// Summarizes `prepared`, whose first pixel lies at `tile_origin` in its tile, for discs up to `max_radius_px`.
    pub(crate) fn of(
        prepared: &PreparedLayers,
        tile_origin: glam::UVec2,
        max_radius_px: f32,
    ) -> Self {
        let size = [prepared.width, prepared.height];
        let [tiles_x, tiles_y] = tile_grid(size, tile_origin);
        let mut tiles = vec![TileSummary::default(); tiles_x * tiles_y];
        let origin = tile_origin.to_array().map(|value| value as usize);
        crate::parallel::fill_bands(&mut tiles, tiles_x, |start, band| {
            let first = start / tiles_x;
            let rows = (first * TILE_SIZE).saturating_sub(origin[1])
                ..((first + band.len() / tiles_x) * TILE_SIZE - origin[1]).min(size[1]);
            for (y, row) in rows.clone().zip(
                prepared.pixels[rows.start * size[0]..rows.end * size[0]].chunks_exact(size[0]),
            ) {
                let tile_row = ((y + origin[1]) / TILE_SIZE - first) * tiles_x;
                for (x, pixel) in row.iter().enumerate() {
                    band[tile_row + (x + origin[0]) / TILE_SIZE].add(pixel, max_radius_px);
                }
            }
        });
        let words = size[0].div_ceil(PIXELS_PER_WORD);
        let mut crossings = vec![0; words * size[1]];
        crate::parallel::fill_bands(&mut crossings, words, |start, band| {
            for (index, word) in band.iter_mut().enumerate() {
                let (y, first) = (
                    (start + index) / words,
                    (start + index) % words * PIXELS_PER_WORD,
                );
                for x in first..(first + PIXELS_PER_WORD).min(size[0]) {
                    let axes =
                        focus_crossing_axes(size, |x, y| prepared.pixels[y * size[0] + x], [x, y]);
                    *word |= axes << ((x - first) * CROSSING_BITS_PER_PIXEL);
                }
            }
        });
        Self {
            size,
            tile_origin,
            tiles,
            crossings,
        }
    }

    /// Whether every pixel has a finite CoC and a coverage from zero to one.
    pub(crate) fn is_valid(&self) -> bool {
        self.tiles.iter().all(|tile| tile.invalid == 0)
    }

    /// Returns the gather radius of every tile, no larger than `max_radius_px`: the near radii, then the far radii.
    /// With `lens`, a source tile reaches as far as its astigmatic warp lets it (`astigmatic_reach`).
    pub(crate) fn search_radii(
        &self,
        max_radius_px: f32,
        lens: Option<&ConvolveSettings>,
    ) -> Vec<f32> {
        let [tiles_x, tiles_y] = tile_grid(self.size, self.tile_origin);
        let reach = |index: usize| {
            lens.map_or(1.0, |lens| {
                let corner = glam::Vec2::new((index % tiles_x) as f32, (index / tiles_x) as f32)
                    * TILE_SIZE as f32
                    - self.tile_origin.as_vec2()
                    + glam::Vec2::new(lens.full_region.x as f32, lens.full_region.y as f32);
                lens.astigmatic_reach(corner, corner + (TILE_SIZE - 1) as f32)
            })
        };
        let radii = |radius: fn(&TileSummary) -> f32| {
            let grid = (tiles_x, tiles_y);
            adaptive_search_radii(&self.tiles, grid, max_radius_px, &reach, radius)
        };
        let mut result = radii(|tile| tile.near_coc);
        result.extend(radii(|tile| -tile.far_coc));
        result
    }

    /// Resolves focus bands narrower than one pixel in `output`, whose pixel `(x, y)` holds a gathered value only where
    /// `written(x, y)`. Focused surfaces with a focused neighbour remain sharp.
    pub(crate) fn resolve_subpixel_focus(
        &self,
        output: &mut Array3<f32>,
        written: impl Fn(usize, usize) -> bool + Sync,
    ) {
        let words = self.size[0].div_ceil(PIXELS_PER_WORD);
        let axes = |x: usize, y: usize| {
            self.crossings[y * words + x / PIXELS_PER_WORD]
                >> (x % PIXELS_PER_WORD * CROSSING_BITS_PER_PIXEL)
        };
        repair_crossings(self.size, [0, 0], axes, written, output);
    }
}
