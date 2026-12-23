//! Conservative per-tile gather radii: how far each 16x16 output tile must look for contributing near and far source tiles.
use super::PreparedLayers;
use crate::convolve_settings::ConvolveSettings;
use crate::runners::wgpu::TileFeatures;

/// Compute a conservative near-layer gather radius for each 16x16 output tile.
/// A near source tile contributes its maximum positive `CoC` when its footprint
/// can reach the output tile; the pixel kernel still rejects samples outside
/// each source pixel's actual `CoC`.
#[must_use]
pub fn adaptive_near_search_radii(
    features: &[TileFeatures],
    tiles_x: usize,
    tiles_y: usize,
    max_radius_px: f32,
) -> Vec<f32> {
    adaptive_search_radii(
        features,
        (tiles_x, tiles_y),
        max_radius_px,
        &|_| 1.0,
        |feature| feature.values[0].max(feature.values[1]).max(0.0),
    )
}

/// Compute a conservative far-layer gather radius for every 16x16 output tile.
/// The renderer's canonical `CoC` convention is positive foreground and negative
/// background, so the far extent is the magnitude of each tile's minimum signed `CoC`.
#[must_use]
pub fn adaptive_far_search_radii(
    features: &[TileFeatures],
    tiles_x: usize,
    tiles_y: usize,
    max_radius_px: f32,
) -> Vec<f32> {
    adaptive_search_radii(
        features,
        (tiles_x, tiles_y),
        max_radius_px,
        &|_| 1.0,
        |feature| (-feature.values[0].min(feature.values[1])).max(0.0),
    )
}

/// Returns the gather radius of every tile of a `tiles` (columns, rows) grid: the largest radius of the source tiles
/// that reach it within `max_radius_px`. A source tile of radius `r` reaches `r` times `reach(index)` pixels.
pub(crate) fn adaptive_search_radii(
    features: &[TileFeatures],
    (tiles_x, tiles_y): (usize, usize),
    max_radius_px: f32,
    reach: &(dyn Fn(usize) -> f32 + Sync),
    radius_from_feature: impl Fn(&TileFeatures) -> f32,
) -> Vec<f32> {
    /// Tile edge length in pixels, used to turn tile gaps into pixel distances.
    const TILE_SIZE: usize = 16;
    let max_tile_gap = (max_radius_px.max(0.0) / TILE_SIZE as f32).ceil() as usize + 1;
    let source_radii: Vec<f32> = features
        .iter()
        .map(|feature| radius_from_feature(feature).min(max_radius_px.max(0.0)))
        .collect();
    let radius_at = |tile_x: usize, tile_y: usize| {
        let start_x = tile_x.saturating_sub(max_tile_gap);
        let end_x = (tile_x + max_tile_gap + 1).min(tiles_x);
        let start_y = tile_y.saturating_sub(max_tile_gap);
        let end_y = (tile_y + max_tile_gap + 1).min(tiles_y);
        let mut radius = 0.0f32;
        for source_y in start_y..end_y {
            let gap_y = source_y.abs_diff(tile_y).saturating_sub(1) * TILE_SIZE;
            for source_x in start_x..end_x {
                let source = source_y * tiles_x + source_x;
                let source_radius = source_radii[source];
                if source_radius <= 0.5 {
                    continue;
                }
                let gap_x = source_x.abs_diff(tile_x).saturating_sub(1) * TILE_SIZE;
                let source_reach = source_radius * reach(source);
                if gap_x as f32 <= source_reach && gap_y as f32 <= source_reach {
                    radius = radius.max(source_radius);
                }
            }
        }
        radius
    };
    let band = tiles_y.div_ceil(crate::parallel::thread_count()).max(1);
    let rows = (0..tiles_y).step_by(band).map(|first| {
        let radius_at = &radius_at;
        move || {
            (first..(first + band).min(tiles_y))
                .flat_map(|tile_y| (0..tiles_x).map(move |tile_x| radius_at(tile_x, tile_y)))
                .collect::<Vec<_>>()
        }
    });
    crate::parallel::run_all(rows.collect()).concat()
}

/// Returns the near radii followed by the far radii, in the buffer order the kernel reads.
pub(crate) fn adaptive_near_far_search_radii(
    features: &[TileFeatures],
    tiles_x: usize,
    tiles_y: usize,
    max_radius_px: f32,
) -> Vec<f32> {
    let mut radii = adaptive_near_search_radii(features, tiles_x, tiles_y, max_radius_px);
    radii.extend(adaptive_far_search_radii(
        features,
        tiles_x,
        tiles_y,
        max_radius_px,
    ));
    radii
}

/// Fills whole rows of `tiles`, the first of which is tile row `first`, with the extreme near (value 1) and far
/// (value 0) CoC of their valid pixels. `origin` is the position of the frame in its first tile.
fn layer_tile_bounds(
    prepared: &PreparedLayers,
    origin: (usize, usize),
    tiles_x: usize,
    first: usize,
    tiles: &mut [TileFeatures],
) {
    let rows = (first * 16).saturating_sub(origin.1)
        ..((first + tiles.len() / tiles_x) * 16 - origin.1).min(prepared.height);
    for y in rows {
        let tile_row = ((y + origin.1) / 16 - first) * tiles_x;
        let pixels = &prepared.pixels[y * prepared.width..(y + 1) * prepared.width];
        for (x, pixel) in pixels.iter().enumerate() {
            let feature = &mut tiles[tile_row + (x + origin.0) / 16];
            if pixel.near_valid > 0.0 {
                feature.values[1] = feature.values[1].max(pixel.near_coc);
            }
            if pixel.far_valid > 0.0 {
                feature.values[0] = feature.values[0].min(pixel.far_coc);
            }
        }
    }
}

/// Derive reach from the canonical layer metadata so preparation polarity and
/// classifier sign conventions cannot disagree during gather.
/// Returns per-tile gather radii derived from the prepared layers, offset by `tile_origin`: the near radii, then the
/// far radii. Each tile's extreme CoC comes from its valid pixels, so the reach follows the canonical sign
/// convention. With `lens`, a source tile reaches as far as its astigmatic warp lets it (`astigmatic_reach`).
pub(crate) fn adaptive_layer_search_radii(
    prepared: &PreparedLayers,
    max_radius_px: f32,
    tile_origin: glam::UVec2,
    lens: Option<&ConvolveSettings>,
) -> Vec<f32> {
    let tiles_x = (prepared.width + tile_origin.x as usize).div_ceil(16);
    let tiles_y = (prepared.height + tile_origin.y as usize).div_ceil(16);
    let origin = (tile_origin.x as usize, tile_origin.y as usize);
    let mut bounds = vec![TileFeatures { values: [0.0; 11] }; tiles_x * tiles_y];
    let band = tiles_y.div_ceil(crate::parallel::thread_count()).max(1);
    crate::parallel::run_all(
        bounds
            .chunks_mut(band * tiles_x)
            .enumerate()
            .map(|(index, tiles)| {
                move || layer_tile_bounds(prepared, origin, tiles_x, index * band, tiles)
            })
            .collect(),
    );
    let reach = |index: usize| {
        lens.map_or(1.0, |lens| {
            let corner = glam::Vec2::new((index % tiles_x) as f32, (index / tiles_x) as f32) * 16.0
                - tile_origin.as_vec2()
                + glam::Vec2::new(lens.full_region.x as f32, lens.full_region.y as f32);
            lens.astigmatic_reach(corner, corner + 15.0)
        })
    };
    let mut radii = adaptive_search_radii(
        &bounds,
        (tiles_x, tiles_y),
        max_radius_px,
        &reach,
        |feature| feature.values[0].max(feature.values[1]).max(0.0),
    );
    radii.extend(adaptive_search_radii(
        &bounds,
        (tiles_x, tiles_y),
        max_radius_px,
        &reach,
        |feature| (-feature.values[0].min(feature.values[1])).max(0.0),
    ));
    radii
}
