//! Conservative per-tile gather radii: how far each 16x16 output tile must look for contributing near and far source tiles.
use crate::{coma, runners::wgpu::TileFeatures};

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
pub(crate) fn adaptive_search_radii<T>(
    features: &[T],
    (tiles_x, tiles_y): (usize, usize),
    max_radius_px: f32,
    reach: &(dyn Fn(usize) -> f32 + Sync),
    radius_from_feature: impl Fn(&T) -> f32,
) -> Vec<f32> {
    /// Tile edge length in pixels, used to turn tile gaps into pixel distances.
    const TILE_SIZE: usize = 16;
    // Discs with coma reach furthest beyond the largest radius of all that stay near their source.
    let max_reach_px = max_radius_px.max(0.0) * coma::reach(coma::COMA_MAX);
    let max_tile_gap = (max_reach_px / TILE_SIZE as f32).ceil() as usize + 1;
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
