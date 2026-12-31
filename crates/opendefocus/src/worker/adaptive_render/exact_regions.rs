//! Exact regions of the Fast quality: the tiles that the half-size render gets wrong are found from the CoC, rendered
//! with Accurate's exact gather at full resolution beside the half-size render, and blended into it.
#[cfg(test)]
/// Hardware tests of Fast with exact regions against Accurate and across stripes.
mod hardware_tests;
#[cfg(test)]
/// Tests for the region selection and blending.
mod tests;

use super::{
    ADAPTIVE_TILE_SIZE, RenderContext, SourceFrame,
    blocked::{core_spans, render_block},
    blocks::align_down,
    half::{render_half, smoothstep},
    inputs::{aperture_resolution, build_aperture, validated_max_radius},
    plan::{DeviceLimits, FrameGeometry, Strategy, plan_render},
    region::{grow_clamped, intersection, origin, window},
};
use crate::abort::stop_if_aborted;
use crate::datamodel::{IVector4, Settings, render::Quality};
use crate::{
    error::Result,
    runners::{Turn, WgpuRunner, adaptive::SPARSE_TILE},
};
use ndarray::{Array2, Array3, ArrayView3, ArrayViewMut1, ArrayViewMut3, Axis, s};

/// Tile edge in pixels, as a count.
const TILE: usize = ADAPTIVE_TILE_SIZE as usize;
/// Edge in pixels of the cells the exact gather writes or skips: the quadrants of a tile.
const CELL: usize = TILE / 2;
/// CoC magnitude in pixels below which a pixel counts as in focus. The half-size render restores such a pixel's
/// detail, but blurs whatever reaches it at half the resolution.
const SHARP_COC: f32 = 1.0;
/// CoC magnitude in pixels above which a source that reaches an in-focus pixel makes the pixel's tile hard.
const REACHING_BLUR: f32 = 3.0;
/// CoC difference in pixels between neighbouring pixels that marks a depth edge.
const EDGE_STEP: f32 = 2.0;
/// CoC magnitude in pixels of the less blurred side of a depth edge above which the half-size render's error at the
/// edge spreads too thin to see. Measured on the scene fixtures: edges between two layers blurred by 30 px or more
/// carried no visible error, while a near layer over a background blurred by 12 px did.
const EDGE_BLUR: f32 = 16.0;
/// CoC magnitude in pixels under which a blurred tile is rendered exactly. A disc this small is one or two half-size
/// pixels wide: the half-size render moved a point to the centre of its 2x2 block and softened its rim (2.1 % of
/// render3d's pixels off by more than 8/255 at radius 2, 0.06 % at radius 4), and the exact gather is cheap here.
const SMALL_BLUR: f32 = 5.0;
/// Width in pixels over which an exact region fades into the half-size render around its hard tiles.
const FEATHER: f32 = 16.0;

/// Offset in pixels `(rows, columns)` of a frame's first pixel from the global tile grid. Tiles and cells follow
/// global coordinates, so that a frame, its stripes and its ROIs select the same tiles, and the gather's quadrants
/// line up with the cells.
type GridOffset = (usize, usize);

/// Returns the [`GridOffset`] of a frame that covers `full`.
fn grid_offset(full: &IVector4) -> GridOffset {
    let tile = ADAPTIVE_TILE_SIZE;
    (
        full.y.rem_euclid(tile) as usize,
        full.x.rem_euclid(tile) as usize,
    )
}

/// Returns the global coordinates `(y, x)` of the first tile of a frame that covers `full`.
fn grid_origin(full: &IVector4) -> (i32, i32) {
    let (rows, columns) = grid_offset(full);
    (full.y - rows as i32, full.x - columns as i32)
}

/// Per-tile CoC statistics that the selection reads.
struct TileStats {
    /// Smallest CoC magnitude in the tile.
    min_abs: Array2<f32>,
    /// Largest CoC magnitude in the tile.
    max_abs: Array2<f32>,
    /// Largest CoC difference between neighbouring pixels of the tile whose less blurred side is under [`EDGE_BLUR`].
    edge_step: Array2<f32>,
}

/// Returns the statistics of every tile of `coc`, a frame at `offset` from the tile grid, with magnitudes limited to
/// `max_radius`. Tile rows are scanned in parallel.
fn tile_stats(coc: &Array2<f32>, max_radius: f32, (oy, ox): GridOffset) -> TileStats {
    let (height, width) = coc.dim();
    let (tiles_y, tiles_x) = ((height + oy).div_ceil(TILE), (width + ox).div_ceil(TILE));
    let at = |y: usize, x: usize| coc[(y, x)].clamp(-max_radius, max_radius);
    // Bands count pixels, in whole tile rows, so that the helper's minimum band size, which is in pixels, applies.
    let row_pixels = TILE * width;
    let cells: Vec<[f32; 3]> =
        crate::parallel::map_bands(tiles_y * row_pixels, row_pixels, |band| {
            let rows = band.start / row_pixels..band.end.div_ceil(row_pixels);
            let mut out = vec![[f32::MAX, 0.0, 0.0]; rows.len() * tiles_x];
            for y in (rows.start * TILE).saturating_sub(oy)..(rows.end * TILE - oy).min(height) {
                for x in 0..width {
                    let value = at(y, x);
                    let cell = &mut out[((y + oy) / TILE - rows.start) * tiles_x + (x + ox) / TILE];
                    cell[0] = cell[0].min(value.abs());
                    cell[1] = cell[1].max(value.abs());
                    let neighbours = [(y, x + 1), (y + 1, x)].into_iter();
                    let steps = neighbours
                        .filter(|&(ny, nx)| ny < height && nx < width)
                        .map(|(ny, nx)| edge_step(value, at(ny, nx)));
                    cell[2] = steps.fold(cell[2], f32::max);
                }
            }
            out
        })
        .concat();
    let field = |index: usize| {
        Array2::from_shape_fn((tiles_y, tiles_x), |(y, x)| cells[y * tiles_x + x][index])
    };
    TileStats {
        min_abs: field(0),
        max_abs: field(1),
        edge_step: field(2),
    }
}

/// Returns the difference between the neighbouring CoC values `a` and `b`, or zero when both are blurred by at least
/// [`EDGE_BLUR`].
fn edge_step(a: f32, b: f32) -> f32 {
    if a.abs().min(b.abs()) < EDGE_BLUR {
        (a - b).abs()
    } else {
        0.0
    }
}

/// Returns whether a source blurred by more than [`REACHING_BLUR`] in some tile reaches tile `(y, x)`, searching
/// `search` tiles around it. A disc reaches `stretch` times its radius.
fn reached_by_blur(
    max_abs: &Array2<f32>,
    (y, x): (usize, usize),
    search: i64,
    stretch: f32,
) -> bool {
    let (tiles_y, tiles_x) = max_abs.dim();
    let gap = |offset: i64| ((offset.abs() - 1).max(0) as usize * TILE) as f32;
    (-search..=search).any(|oy| {
        (-search..=search).any(|ox| {
            let (sy, sx) = (y as i64 + oy, x as i64 + ox);
            if sy < 0 || sx < 0 || sy >= tiles_y as i64 || sx >= tiles_x as i64 {
                return false;
            }
            let blur = max_abs[(sy as usize, sx as usize)];
            let reach = blur * stretch;
            blur > REACHING_BLUR && gap(ox) <= reach && gap(oy) <= reach
        })
    })
}

/// Marks the tiles of `coc`, a frame at `offset` from the tile grid, that the half-size render gets wrong: tiles with
/// a depth edge whose less blurred side is under [`EDGE_BLUR`], and in-focus tiles that a blurred source reaches,
/// whose disc is `stretch` times its radius wide.
fn hard_tiles(
    coc: &Array2<f32>,
    max_radius: f32,
    stretch: f32,
    offset: GridOffset,
) -> Array2<bool> {
    let stats = tile_stats(coc, max_radius, offset);
    let search = (max_radius * stretch / TILE as f32).ceil() as i64 + 1;
    Array2::from_shape_fn(stats.min_abs.dim(), |tile| {
        stats.edge_step[tile] > EDGE_STEP
            || (SHARP_COC..SMALL_BLUR).contains(&stats.max_abs[tile])
            || (stats.min_abs[tile] < SHARP_COC
                && reached_by_blur(&stats.max_abs, tile, search, stretch))
    })
}

/// Returns the distance in pixels along the worse axis from pixel `(y, x)` to tile `tile`, zero inside it.
fn distance_to_tile((y, x): (usize, usize), tile: (usize, usize)) -> f32 {
    let along = |pixel: usize, tile: usize| {
        let (low, high) = (tile * TILE, tile * TILE + TILE - 1);
        low.saturating_sub(pixel).max(pixel.saturating_sub(high)) as f32
    };
    along(y, tile.0).max(along(x, tile.1))
}

/// Returns the blend weight of every pixel of a frame of `size` at `offset` from the tile grid: 1 in hard tiles,
/// falling smoothly to 0 over [`FEATHER`] pixels around them.
fn feather_weights(hard: &Array2<bool>, size: (usize, usize), (oy, ox): GridOffset) -> Array2<f32> {
    let (tiles_y, tiles_x) = hard.dim();
    let reach = (FEATHER / TILE as f32).ceil() as usize;
    let mut weights = Array2::<f32>::zeros(size);
    for ((ty, tx), &is_hard) in hard.indexed_iter() {
        let rows = (ty * TILE).saturating_sub(oy)..(ty * TILE + TILE - oy).min(size.0);
        let columns = (tx * TILE).saturating_sub(ox)..(tx * TILE + TILE - ox).min(size.1);
        if is_hard {
            weights.slice_mut(s![rows, columns]).fill(1.0);
            continue;
        }
        let near: Vec<(usize, usize)> = (ty.saturating_sub(reach)..(ty + reach + 1).min(tiles_y))
            .flat_map(|y| {
                (tx.saturating_sub(reach)..(tx + reach + 1).min(tiles_x)).map(move |x| (y, x))
            })
            .filter(|&tile| hard[tile])
            .collect();
        if near.is_empty() {
            continue;
        }
        for y in rows {
            for x in columns.clone() {
                let distance = near
                    .iter()
                    .map(|&tile| distance_to_tile((y + oy, x + ox), tile))
                    .fold(f32::MAX, f32::min);
                weights[(y, x)] = smoothstep(0.0, 1.0, 1.0 - distance / FEATHER);
            }
        }
    }
    weights
}

/// Marks the [`CELL`]-pixel cells of the tile grid over a frame of `size` at `offset` that lie within [`FEATHER`]
/// pixels of a hard tile, which the exact gather writes.
fn gathered_cells(
    hard: &Array2<bool>,
    (height, width): (usize, usize),
    (oy, ox): GridOffset,
) -> Array2<bool> {
    let (cells_y, cells_x) = ((height + oy).div_ceil(CELL), (width + ox).div_ceil(CELL));
    let reach = (FEATHER / CELL as f32).ceil() as usize;
    let per_tile = TILE / CELL;
    let mut cells = Array2::from_elem((cells_y, cells_x), false);
    for ((ty, tx), _) in hard.indexed_iter().filter(|&(_, &is_hard)| is_hard) {
        let rows =
            (ty * per_tile).saturating_sub(reach)..(ty * per_tile + per_tile + reach).min(cells_y);
        let columns =
            (tx * per_tile).saturating_sub(reach)..(tx * per_tile + per_tile + reach).min(cells_x);
        cells.slice_mut(s![rows, columns]).fill(true);
    }
    cells
}

/// The cells of a frame that the exact gather writes, and how densely.
pub(super) struct GatherCells {
    /// [`CELL`]-pixel cells of the tile grid over the frame that the gather writes.
    written: Array2<bool>,
    /// Hard tiles of the tile grid over the frame. The gather writes every pixel of them, and only the pixels at
    /// even coordinates of the other written cells, where the exact render fades out and [`blend`] interpolates.
    hard: Array2<bool>,
}

/// Returns the quadrants of every classifier tile of `block` that lie outside the written cells, as the gather expects
/// them: one value per tile, row-major, bit `2 * row + column` for each skipped quadrant, and [`SPARSE_TILE`] for a
/// written tile that is not hard. `cells` covers the tile grid over `full`.
pub(super) fn skipped_quadrants(
    cells: &GatherCells,
    full: &IVector4,
    block: &IVector4,
) -> Vec<u32> {
    let tile = ADAPTIVE_TILE_SIZE;
    let (left, top) = (align_down(block.x, tile), align_down(block.y, tile));
    let tiles_x = ((block.z - left) as u32).div_ceil(tile as u32) as i32;
    let tiles_y = ((block.w - top) as u32).div_ceil(tile as u32) as i32;
    let (origin_y, origin_x) = grid_origin(full);
    let cell_of = |global: i32, start: i32, count: usize| {
        (((global - start).max(0) as usize) / CELL).min(count - 1)
    };
    let (cells_y, cells_x) = cells.written.dim();
    (0..tiles_y * tiles_x)
        .map(|index| {
            let (x, y) = (
                left + (index % tiles_x) * tile,
                top + (index / tiles_x) * tile,
            );
            let skipped = (0..4).fold(0, |skipped, quadrant| {
                let cell = (
                    cell_of(y + (quadrant / 2) * CELL as i32, origin_y, cells_y),
                    cell_of(x + (quadrant % 2) * CELL as i32, origin_x, cells_x),
                );
                if cells.written[cell] {
                    skipped
                } else {
                    skipped | 1 << quadrant
                }
            });
            let hard = cells.hard[(
                cell_of(y, origin_y, cells_y) / 2,
                cell_of(x, origin_x, cells_x) / 2,
            )];
            if skipped == 0b1111 || hard {
                skipped
            } else {
                skipped | SPARSE_TILE
            }
        })
        .collect()
}

/// Exact renders of the hard regions of a frame and the weight that blends them in.
struct Exact {
    /// Blend weight of every pixel of the full frame.
    weights: Array2<f32>,
    /// Rendered blocks.
    parts: Vec<Part>,
}

/// Returns the bounding box of the cells marked in `cells`, the tile grid over `full`, in global coordinates,
/// clipped to `requested`.
fn cell_bounds(cells: &Array2<bool>, full: &IVector4, requested: &IVector4) -> Option<IVector4> {
    let cell = CELL as i32;
    let (origin_y, origin_x) = grid_origin(full);
    let bounds = cells.indexed_iter().filter(|&(_, &written)| written).fold(
        None,
        |bounds: Option<IVector4>, ((y, x), _)| {
            let (top, left) = (origin_y + y as i32 * cell, origin_x + x as i32 * cell);
            let tile = IVector4 {
                x: left,
                y: top,
                z: left + cell,
                w: top + cell,
            };
            Some(bounds.map_or(tile, |b| IVector4 {
                x: b.x.min(tile.x),
                y: b.y.min(tile.y),
                z: b.z.max(tile.z),
                w: b.w.max(tile.w),
            }))
        },
    )?;
    intersection(&bounds, requested)
}

/// Returns the regions to render exactly: the bounds of the written cells in one block when that block fits the
/// plan, or the plan's cores within those bounds that hold a written cell. Astigmatic frames that must be streamed
/// get none and keep the half-size render.
fn exact_regions(
    strategy: &Strategy,
    bounds: IVector4,
    cells: &Array2<bool>,
    full: &IVector4,
) -> Vec<IVector4> {
    let Strategy::Blocks(blocks) = strategy else {
        return Vec::new();
    };
    if blocks.single_pass {
        return vec![bounds];
    }
    let (origin_y, origin_x) = grid_origin(full);
    let holds_cell = |core: &IVector4| {
        let rows =
            ((core.y - origin_y) as usize / CELL)..((core.w - origin_y) as usize).div_ceil(CELL);
        let columns =
            ((core.x - origin_x) as usize / CELL)..((core.z - origin_x) as usize).div_ceil(CELL);
        cells
            .slice(s![rows, columns])
            .iter()
            .any(|&written| written)
    };
    core_spans(bounds.y, bounds.w, blocks.core_height)
        .into_iter()
        .flat_map(|(y, w)| {
            core_spans(bounds.x, bounds.z, blocks.core_width)
                .into_iter()
                .filter_map(move |(x, z)| intersection(&IVector4 { x, y, z, w }, &bounds))
        })
        .filter(holds_cell)
        .collect()
}

/// Renders the hard regions of `frame` with Accurate's exact gather, submitting the GPU stages on `turn`.
///
/// # Errors
/// Returns an error when the settings are invalid, the aperture cannot be built, or the exact render fails.
async fn render_exact(
    runner: &WgpuRunner,
    settings: &Settings,
    frame: &FrameGeometry,
    source: &SourceFrame,
    filter: Option<Array3<f32>>,
    max_block_pixels: usize,
    turn: Turn,
) -> Result<Exact> {
    let max_radius = validated_max_radius(settings)?;
    let offset = grid_offset(&frame.full);
    let hard = hard_tiles(
        &source.coc,
        max_radius,
        settings.non_uniform.coma.reach(),
        offset,
    );
    stop_if_aborted()?;
    let weights = feather_weights(&hard, source.coc.dim(), offset);
    let cells = GatherCells {
        written: gathered_cells(&hard, source.coc.dim(), offset),
        hard,
    };
    let Some(bounds) = cell_bounds(&cells.written, &frame.full, &frame.requested) else {
        return Ok(Exact {
            weights,
            parts: Vec::new(),
        });
    };
    let mut accurate = settings.clone();
    accurate.render.set_quality(Quality::Accurate);
    accurate.render.set_farm_quality(Quality::Accurate);
    let plan = plan_render(
        FrameGeometry {
            requested: bounds,
            ..*frame
        },
        &accurate,
        max_radius,
        DeviceLimits::of(runner),
        max_block_pixels,
    )?;
    let aperture = build_aperture(runner, filter, &accurate)?;
    let mut context = RenderContext {
        runner,
        settings: &accurate,
        plan: &plan,
        aperture: aperture.as_deref(),
        filter_resolution: aperture_resolution(aperture.as_deref(), &accurate),
        gather_cells: Some(&cells),
        turn,
    };
    let mut parts = Vec::new();
    for region in exact_regions(&plan.strategy, bounds, &cells.written, &frame.full) {
        let block = grow_clamped(&region, plan.halo, &frame.full);
        parts.push((
            block,
            region,
            render_block(&context, source, &block, &region).await?,
        ));
        // Only the first blocks of both renders start together; later ones would wait for the whole half-size render.
        context.turn = Turn::Alone;
    }
    Ok(Exact { weights, parts })
}

/// A rendered block: the block, the region of it to blend, and the block's gather output.
type Part = (IVector4, IVector4, Array3<f32>);

/// Blends the exact renders into the requested region of `frame` in `target`, which covers `readable` and holds the
/// half-size render there. Outside hard tiles the gather skipped the pixels at odd coordinates (see [`GatherCells`]); those take the
/// difference between the exact render and `target` from the gathered pixels around them, so they keep the half-size
/// render's own detail. They are blended first, while their neighbours still hold the half-size render.
fn blend(
    target: &mut ArrayViewMut3<'_, f32>,
    frame: &FrameGeometry,
    readable: &IVector4,
    exact: &Exact,
) {
    for skipped in [true, false] {
        for part in &exact.parts {
            blend_part(target, (frame, readable), exact, part, skipped);
        }
    }
}

/// Blends the weighted pixels of `part` that the gather skipped, or with `skipped` false the ones it wrote; see
/// [`blend`].
fn blend_part(
    target: &mut ArrayViewMut3<'_, f32>,
    regions: (&FrameGeometry, &IVector4),
    exact: &Exact,
    part: &Part,
    skipped: bool,
) {
    let (_, region, _) = part;
    let [readable_x, readable_y] = origin(regions.1);
    let rows = (region.y - readable_y) as usize..(region.w - readable_y) as usize;
    let columns = (region.x - readable_x) as usize..(region.z - readable_x) as usize;
    if skipped {
        // These read the pixels around them, which this pass leaves alone, so they are worked out first.
        let view = target.view();
        let size = rows.len() * columns.len();
        let found = crate::parallel::map_bands(size, columns.len(), |band| {
            let rows = band.start / columns.len()..band.end.div_ceil(columns.len());
            let rows = region.y + rows.start as i32..region.y + rows.end as i32;
            let mut found = Vec::new();
            for (y, x) in rows.flat_map(|y| (region.x..region.z).map(move |x| (y, x))) {
                let weight = blend_weight(exact, regions.0, (y, x), true);
                let value = weight.and_then(|_| {
                    interpolated_exact(&view, regions, exact, (&part.0, &part.2), (y, x))
                });
                found.extend(
                    weight
                        .zip(value)
                        .map(|(weight, value)| ((y, x), weight, value)),
                );
            }
            found
        });
        for ((y, x), weight, value) in found.into_iter().flatten() {
            let at = s![y - readable_y, x - readable_x, ..];
            mix(target.slice_mut(at), value, weight);
        }
        return;
    }
    let mut kept = target.slice_mut(s![rows, columns, ..]);
    let band = crate::parallel::band_rows(kept.dim());
    let bands = kept.axis_chunks_iter_mut(Axis(0), band).enumerate();
    crate::parallel::run_all(
        bands
            .map(|(index, mut rows)| {
                move || {
                    blend_written(
                        &mut rows,
                        region.y + (index * band) as i32,
                        regions.0,
                        exact,
                        part,
                    );
                }
            })
            .collect(),
    );
}

/// Blends the pixels of `part` that the gather wrote into `rows`, the columns of its region from the global row `first`
/// on.
fn blend_written(
    rows: &mut ArrayViewMut3<'_, f32>,
    first: i32,
    frame: &FrameGeometry,
    exact: &Exact,
    (block, region, output): &Part,
) {
    for (y, mut row) in (first..).zip(rows.outer_iter_mut()) {
        for (x, pixel) in (region.x..).zip(row.outer_iter_mut()) {
            if let Some(weight) = blend_weight(exact, frame, (y, x), false) {
                let (oy, ox) = ((y - block.y) as usize, (x - block.x) as usize);
                let value = std::array::from_fn(|channel| output[(oy, ox, channel)]);
                mix(pixel, value, weight);
            }
        }
    }
}

/// Returns the weight of the exact render at the global pixel `(y, x)`, or `None` where it has none, or where the pixel
/// is not one that the gather `skipped`.
fn blend_weight(
    exact: &Exact,
    frame: &FrameGeometry,
    (y, x): (i32, i32),
    skipped: bool,
) -> Option<f32> {
    let [full_x, full_y] = origin(&frame.full);
    let weight = exact.weights[((y - full_y) as usize, (x - full_x) as usize)];
    // Only hard tiles weigh 1, and the gather skips odd pixels only outside them.
    let odd = weight < 1.0 && (x.rem_euclid(2) == 1 || y.rem_euclid(2) == 1);
    (weight > 0.0 && odd == skipped).then_some(weight)
}

/// Moves the channels of `pixel` towards those of `value` by `weight`.
fn mix(mut pixel: ArrayViewMut1<'_, f32>, value: [f32; 4], weight: f32) {
    for (blended, exact) in pixel.iter_mut().zip(value) {
        *blended += (exact - *blended) * weight;
    }
}

/// Returns the exact render at pixel `(y, x)`, which the gather of `block` skipped: the pixel's value in `target`,
/// which covers `readable`, plus the bilinear interpolation of the difference between `output` and `target` at the
/// gathered pixels two apart around it, kept between that value and the lowest and highest exact ones around it: where
/// the half-size render leaves speckles beside a small bright light, their difference would push a dark pixel below
/// zero. Returns `None` when none of those pixels was gathered.
fn interpolated_exact(
    target: &ArrayView3<'_, f32>,
    (frame, readable): (&FrameGeometry, &IVector4),
    exact: &Exact,
    (block, output): (&IVector4, &Array3<f32>),
    (y, x): (i32, i32),
) -> Option<[f32; 4]> {
    let [full_x, full_y] = origin(&frame.full);
    let [readable_x, readable_y] = origin(readable);
    let at = |(y, x): (i32, i32)| ((y - readable_y) as usize, (x - readable_x) as usize);
    let (low_y, low_x) = (y - y.rem_euclid(2), x - x.rem_euclid(2));
    let (along_y, along_x) = (y.rem_euclid(2) as f32 / 2.0, x.rem_euclid(2) as f32 / 2.0);
    let (ty, tx) = at((y, x));
    let here: [f32; 4] =
        std::array::from_fn(|channel| target.get((ty, tx, channel)).copied().unwrap_or(0.0));
    let (mut low, mut high) = (here, here);
    let mut sum = [0.0_f32; 4];
    let mut total = 0.0;
    for (sy, share_y) in [(low_y, 1.0 - along_y), (low_y + 2, along_y)] {
        for (sx, share_x) in [(low_x, 1.0 - along_x), (low_x + 2, along_x)] {
            let share = share_y * share_x;
            // Weighted pixels lie in written cells, and in the gather's process region around `region`.
            let gathered = share > 0.0
                && contains(readable, (sy, sx))
                && contains(block, (sy, sx))
                && exact.weights[((sy - full_y) as usize, (sx - full_x) as usize)] > 0.0;
            if !gathered {
                continue;
            }
            let (oy, ox) = ((sy - block.y) as usize, (sx - block.x) as usize);
            let (ty, tx) = at((sy, sx));
            for (channel, sum) in sum
                .iter_mut()
                .enumerate()
                .take(output.dim().2.min(target.dim().2))
            {
                let gathered = output[(oy, ox, channel)];
                low[channel] = low[channel].min(gathered);
                high[channel] = high[channel].max(gathered);
                *sum += (gathered - target[(ty, tx, channel)]) * share;
            }
            total += share;
        }
    }
    (total > 0.0).then(|| {
        std::array::from_fn(|channel| {
            (here[channel] + sum[channel] / total)
                .max(low[channel])
                .min(high[channel])
        })
    })
}

/// Returns the global pixels `(y, x)` of `outer` that lie outside `inner`, row by row.
fn ring(inner: &IVector4, outer: &IVector4) -> Vec<(i32, i32)> {
    let mut pixels = Vec::new();
    for y in outer.y..outer.w {
        if (inner.y..inner.w).contains(&y) {
            pixels.extend((outer.x..inner.x).chain(inner.z..outer.z).map(|x| (y, x)));
        } else {
            pixels.extend((outer.x..outer.z).map(|x| (y, x)));
        }
    }
    pixels
}

/// Returns every channel of the global pixels `pixels` of `image`, which covers `full`, in order.
fn keep(image: &ArrayViewMut3<'_, f32>, full: &IVector4, pixels: &[(i32, i32)]) -> Vec<f32> {
    pixels
        .iter()
        .flat_map(|&(y, x)| image.slice(s![y - full.y, x - full.x, ..]).to_vec())
        .collect()
}

/// Writes the channels that [`keep`] returned for `pixels` back into `image`, which covers `full`.
fn put_back(
    image: &mut ArrayViewMut3<'_, f32>,
    full: &IVector4,
    pixels: &[(i32, i32)],
    kept: &[f32],
) {
    let channels = image.dim().2;
    for (&(y, x), values) in pixels.iter().zip(kept.chunks_exact(channels)) {
        image
            .slice_mut(s![y - full.y, x - full.x, ..])
            .assign(&ndarray::ArrayView1::from(values));
    }
}

/// Returns whether `region` holds the global pixel `(y, x)`.
fn contains(region: &IVector4, (y, x): (i32, i32)) -> bool {
    (region.x..region.z).contains(&x) && (region.y..region.w).contains(&y)
}

/// Runs `future` to completion on the calling thread. The runner's futures are ready once the device has been
/// polled, which they do themselves, so the loop rarely turns.
#[cfg(not(target_arch = "wasm32"))]
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
        std::thread::yield_now();
    }
}

/// Renders a Fast frame: the half-size render of the whole frame and the exact render of its hard regions, which
/// run at the same time so that each fills the other's GPU and CPU gaps, and writes the requested region into
/// `image`. The web has no threads and runs them one after the other.
///
/// # Errors
/// Returns an error when either render fails.
#[cfg_attr(
    not(target_arch = "wasm32"),
    allow(
        clippy::unused_async,
        reason = "the web build awaits both renders; native builds run them on threads"
    )
)]
pub(super) async fn render_fast(
    runner: &WgpuRunner,
    settings: &Settings,
    frame: FrameGeometry,
    image: &mut ArrayViewMut3<'_, f32>,
    source: SourceFrame,
    filter: Option<Array3<f32>>,
    max_block_pixels: usize,
) -> Result<()> {
    let exact_filter = filter.clone();
    // The half-size render still has its upsampling and highlights to do on the host after its gather.
    let (half_turn, exact_turn) = Turn::pair();
    let exact_runner = &runner.with_own_checks();
    let source = &source;
    // Skipped pixels at the edge of the requested region interpolate from the half-size render one pixel beyond it,
    // which is rendered too and put back afterwards, so that only the requested region is written.
    let readable = grow_clamped(&frame.requested, 1, &frame.image);
    let ring = ring(&frame.requested, &readable);
    let kept = keep(image, &frame.image, &ring);
    let half_frame = FrameGeometry {
        requested: readable,
        ..frame
    };
    #[cfg(not(target_arch = "wasm32"))]
    let exact = std::thread::scope(|scope| {
        let exact = scope.spawn(move || {
            block_on(render_exact(
                exact_runner,
                settings,
                &frame,
                source,
                exact_filter,
                max_block_pixels,
                exact_turn,
            ))
        });
        let half = block_on(render_half(
            runner,
            settings,
            half_frame,
            image,
            source,
            filter,
            max_block_pixels,
            half_turn,
        ));
        let exact = exact
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        half.and(exact)
    })?;
    #[cfg(target_arch = "wasm32")]
    let exact = {
        render_half(
            runner,
            settings,
            half_frame,
            image,
            source,
            filter,
            max_block_pixels,
            half_turn,
        )
        .await?;
        render_exact(
            exact_runner,
            settings,
            &frame,
            source,
            exact_filter,
            max_block_pixels,
            exact_turn,
        )
        .await?
    };
    stop_if_aborted()?;
    let (rows, columns) = window(&readable, origin(&frame.image));
    let mut target = image.slice_mut(s![rows, columns, ..frame.channels]);
    blend(&mut target, &frame, &readable, &exact);
    put_back(image, &frame.image, &ring, &kept);
    Ok(())
}
