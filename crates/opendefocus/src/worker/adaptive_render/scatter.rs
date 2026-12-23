//! Highlight scatter of the half-resolution Fast path: small, much brighter than their surroundings pixels are drawn as exact bokeh discs, because a sampled gather only hits them with a few samples and shows spiral ribs.
/// Aperture image sampling.
mod aperture;
/// Handover of crowded highlights to the gather.
mod crowd;
/// Eclipse of background highlights by the blurred foreground.
mod eclipse;
/// Disc shapes of the aperture image and the lens effects.
mod lens;
/// The disc of one highlight that the lens shapes.
mod shape;
/// Shortcuts for the inside of plain discs.
mod spans;

use super::{SourceFrame, half::smoothstep};
pub(super) use crate::convolve_settings::pixel_aspect_scale;
pub(super) use aperture::Aperture;
use eclipse::{Eclipse, FRONT_COC};
pub(super) use lens::{Lens, astigmatic_stretch};
use ndarray::{Array2, Array3, ArrayView2, ArrayViewMut1, ArrayViewMut2, ArrayViewMut3, Axis, s};
use shape::Shape;
use spans::Span;
use std::ops::Range;

/// Index of the alpha channel.
pub(super) const ALPHA: usize = 3;
/// Rows per band of [`splat`].
const SPLAT_BAND_ROWS: usize = 8;
/// Parts per thread into which the preparation of the discs is split.
const PARTS_PER_THREAD: usize = 8;
/// Weights of lens-shaped discs that are kept at the same time, 256 MiB. More discs are drawn in several rounds.
const MAX_KEPT_WEIGHTS: usize = 1 << 24;
/// Smallest disc radius in half-size pixels that is scattered; smaller discs are gathered well.
const MIN_RADIUS: f32 = 2.0;
/// Luma difference to the neighbour average at which scattering starts, and the one at which a pixel is scattered entirely.
const START_DIFF: f32 = 1.0;
/// CoC difference in half-size pixels from which a nearer surface starts to hide a highlight.
const OCCLUDE_FROM: f32 = 1.0;
/// CoC difference over which the hiding grows from none to complete.
const OCCLUDE_RAMP: f32 = 2.0;
/// Background CoC in half-size pixels at which a surface is blurred too much to hide a highlight at all.
const FOCUS_BLUR_LIMIT: f32 = 2.0;
/// CoC range below which a background surface stops hiding a highlight.
const FOCUS_BLUR_RAMP: f32 = 1.5;
/// Far probe radius of a far surface as a multiple of its CoC, as in the gather's far occlusion (`FAR_PROBE_SCALE`).
const FAR_PROBE_SCALE: f32 = 2.0;
/// Smallest CoC magnitude in render pixels the far probe is scaled from, the gather's `GATHER_MIN_COC`.
const FAR_PROBE_MIN_COC: f32 = 0.5;
/// Multiple of the probe radius from which a far highlight lies wholly behind the probed surface (`FAR_BEHIND_SCALE`).
const FAR_BEHIND_SCALE: f32 = 1.25;
/// Multiple of the probe radius up to which a far pixel blocks fully; its blocking fades out at the probe radius (`FAR_BLOCKED_SCALE`).
const FAR_BLOCKED_SCALE: f32 = 0.8;

/// One scattered highlight.
pub(super) struct Highlight {
    /// Pixel row.
    y: usize,
    /// Pixel column.
    x: usize,
    /// Disc radius in half-size pixels.
    radius: f32,
    /// Signed CoC of the source pixel in half-size pixels.
    coc: f32,
    /// Premultiplied RGBA to spread over the disc.
    rgba: [f32; 4],
}

/// Returns the luma of one pixel.
pub(super) fn luma(rgba: &Array3<f32>, y: usize, x: usize) -> f32 {
    0.2126 * rgba[[y, x, 0]] + 0.7152 * rgba[[y, x, 1]] + 0.0722 * rgba[[y, x, 2]]
}

/// Returns the mean of the two darkest of four neighbour lumas. A highlight of two pixels or more, such as a point split
/// by the 2x2 grid, has bright neighbours of its own, and the plain average left it to the gather's ribs.
fn darkest_pair_mean(a: f32, b: f32, c: f32, d: f32) -> f32 {
    let (low_ab, high_ab) = (a.min(b), a.max(b));
    let (low_cd, high_cd) = (c.min(d), c.max(d));
    let second = low_ab.max(low_cd).min(high_ab.min(high_cd));
    f32::midpoint(low_ab.min(low_cd), second)
}

/// Removes the scattered share of every highlight pixel from `rgba` and returns the highlights. A pixel whose luma exceeds the mean of its two darkest neighbours by [`START_DIFF`] or more is scattered, with a ramp up to twice that, when its disc is at least [`MIN_RADIUS`] wide. Every pixel is compared with the unmodified frame, so rows are searched in parallel bands.
pub(super) fn extract(
    rgba: &mut Array3<f32>,
    coc: &Array2<f32>,
    max_radius: f32,
) -> Vec<Highlight> {
    let (height, width, _) = rgba.dim();
    let source = &*rgba;
    let highlights: Vec<Highlight> = crate::parallel::map_bands(height * width, width, |pixels| {
        let rows =
            (pixels.start / width).max(1)..(pixels.end / width).min(height.saturating_sub(1));
        rows.flat_map(|y| {
            (1..width.saturating_sub(1))
                .filter_map(move |x| highlight_at(source, coc, max_radius, y, x))
        })
        .collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
    .collect();
    let highlights = crowd::thin_out(highlights, rgba, coc);
    for highlight in &highlights {
        for (channel, taken) in highlight.rgba.iter().enumerate() {
            rgba[[highlight.y, highlight.x, channel]] -= taken;
        }
    }
    highlights
}

/// Share of a 2x2 block's brightness below which a pixel draws no disc of its own and its share goes to the others.
/// Such dim discs changed no visible pixel on the HDR fixture but cost about a tenth of Fast's frame at large blur.
const MIN_DISC_SHARE: f32 = 0.15;

/// Moves half-size `highlights` onto the full-size `source`, to be drawn there with sharp edges: the energy of each
/// is shared over the pixels of its 2x2 block by their brightness (see [`MIN_DISC_SHARE`]), and each pixel draws its own disc with its own CoC,
/// limited to `max_radius`, as a lens draws every source point. Half-size pixel `(y, x)` covers the block from
/// full-size pixel `2 * (y, x) + offset`. One disc at the block's brightness-weighted centre, with the CoC of its
/// brightest pixel, gave a highlight whose pixels lie at different depths or that the grid split one radius, and so a
/// rim too sharp on one side.
pub(super) fn at_full_size(
    highlights: Vec<Highlight>,
    source: &SourceFrame,
    offset: [i64; 2],
    max_radius: f32,
) -> Vec<Highlight> {
    let (height, width) = source.coc.dim();
    let clamp = |value: i64, size: usize| value.clamp(0, size as i64 - 1) as usize;
    highlights
        .into_iter()
        .flat_map(|highlight| {
            let top = 2 * highlight.y as i64 + offset[0];
            let left = 2 * highlight.x as i64 + offset[1];
            let pixels = [(0, 0), (0, 1), (1, 0), (1, 1)]
                .map(|(dy, dx)| (clamp(top + dy, height), clamp(left + dx, width)));
            let lumas = pixels.map(|(y, x)| luma(&source.rgba, y, x).max(0.0));
            let total: f32 = lumas.iter().sum();
            let kept = lumas.map(|value| {
                if value > MIN_DISC_SHARE * total {
                    value
                } else {
                    0.0
                }
            });
            let kept_total: f32 = kept.iter().sum();
            let shares = if kept_total > 0.0 {
                kept.map(|value| value / kept_total)
            } else {
                [0.25; 4]
            };
            pixels
                .into_iter()
                .zip(shares)
                .filter(|&(_, share)| share > 0.0)
                .map(move |((y, x), share)| {
                    let coc = source.coc[[y, x]];
                    Highlight {
                        y,
                        x,
                        radius: coc.abs().min(max_radius),
                        coc,
                        rgba: highlight.rgba.map(|value| 4.0 * value * share),
                    }
                })
        })
        .collect()
}

/// Returns the highlight that pixel `(y, x)` of `rgba` scatters, if any: see [`extract`]. `y` and `x` must not lie on the frame edge.
fn highlight_at(
    rgba: &Array3<f32>,
    coc: &Array2<f32>,
    max_radius: f32,
    y: usize,
    x: usize,
) -> Option<Highlight> {
    let radius = coc[[y, x]].abs().min(max_radius);
    if radius < MIN_RADIUS {
        return None;
    }
    let here = luma(rgba, y, x);
    let around = darkest_pair_mean(
        luma(rgba, y - 1, x),
        luma(rgba, y + 1, x),
        luma(rgba, y, x - 1),
        luma(rgba, y, x + 1),
    );
    let share = ((here - around) / START_DIFF - 1.0).clamp(0.0, 1.0);
    if share <= 0.0 {
        return None;
    }
    Some(Highlight {
        y,
        x,
        radius,
        coc: coc[[y, x]],
        // Only the colour is scattered. A disc that took the alpha too drew it sharply, while the alpha the normalised
        // gather lost spread over its soft half-size kernel, so alpha around a highlight in an opaque area ranged from
        // 0.96 to 1.08. The highlight's opacity belongs to its surface and stays in the gather.
        rgba: std::array::from_fn(|channel| {
            if channel == ALPHA {
                0.0
            } else {
                rgba[[y, x, channel]] * share
            }
        }),
    })
}

/// Returns how much of `highlight` is seen at pixel `(y, x)`, following the gather. A foreground highlight belongs to the front layer, one normalised gather in which no near source hides another, so it is always seen. A background highlight is hidden by surfaces that are in focus or barely blurred in front of it, when they are nearer (a larger CoC, positive is foreground), and by a less blurred far surface in front of it (`far_hidden`). Behind a blurred foreground it is dimmed by that foreground's `transmittance`, as the gather composites the front layer over the far one, unless `eclipsed`, where an [`Eclipse`] cuts its rays.
fn visibility(
    canvas: &Canvas<'_>,
    (y, x): (usize, usize),
    highlight: &Highlight,
    transmittance: f32,
) -> f32 {
    if highlight.coc >= 0.0 {
        return 1.0;
    }
    (1.0 - sharp_hidden(canvas, y, x, highlight.coc))
        * (1.0 - far_hidden(canvas, y, x, highlight))
        * behind_front(canvas, transmittance)
}

/// Returns how much of a background highlight the front layer of `transmittance` lets through, all of it where an
/// [`Eclipse`] cuts its rays instead.
fn behind_front(canvas: &Canvas<'_>, transmittance: f32) -> f32 {
    if canvas.eclipsed {
        1.0
    } else {
        transmittance.clamp(0.0, 1.0)
    }
}

/// Returns how much of a background highlight with CoC `source_coc` a surface at pixel `(y, x)` that is in focus or in front of it hides. A blurred foreground surface belongs to the front layer and is left to its transmittance or the [`Eclipse`]: hiding the highlight there drew a hard cut through its disc along the silhouette. The hiding is averaged over 3x3 pixels to soften the silhouette; averaging the CoC instead made the seam between a near and a far surface read as in focus and drew a dark line through discs behind it.
fn sharp_hidden(canvas: &Canvas<'_>, y: usize, x: usize, source_coc: f32) -> f32 {
    let (coc, unit) = (canvas.coc, canvas.unit);
    let (height, width) = coc.dim();
    let rows = y.saturating_sub(1)..=(y + 1).min(height - 1);
    let columns = x.saturating_sub(1)..=(x + 1).min(width - 1);
    let count = rows.clone().count() * columns.clone().count();
    let mut sum = 0.0;
    for ny in rows {
        for nx in columns.clone() {
            let here = coc[[ny, nx]];
            let sharp =
                ((here + FOCUS_BLUR_LIMIT * unit) / (FOCUS_BLUR_RAMP * unit)).clamp(0.0, 1.0);
            // Most of a disc lies on blurred background, which hides nothing.
            if sharp <= 0.0 {
                continue;
            }
            let nearer =
                ((here - source_coc - OCCLUDE_FROM * unit) / (OCCLUDE_RAMP * unit)).clamp(0.0, 1.0);
            let front = smoothstep(FRONT_COC[0] * unit, FRONT_COC[1] * unit, here);
            sum += nearer * sharp * (1.0 - front);
        }
    }
    sum / count as f32
}

/// Returns how much of a background `highlight` the far surface at pixel `(y, x)` hides, with the gather's far occlusion tested on the highlight's own ray: the surface probes a disc of [`FAR_PROBE_SCALE`] times its CoC, the highlight is behind it by its CoC (zero at the probe radius, one at [`FAR_BEHIND_SCALE`] times it), and its ray crosses the probe depth at `probe / radius` of the way from the pixel to the highlight, where the pixel there blocks it unless it is more blurred than the probe radius. Rays from highlights that do not lie behind the surface are never hidden.
fn far_hidden(canvas: &Canvas<'_>, y: usize, x: usize, highlight: &Highlight) -> f32 {
    let coc = canvas.coc;
    let surface = coc[[y, x]];
    if surface >= 0.0 {
        return 0.0;
    }
    let probe = FAR_PROBE_SCALE * (-surface).max(FAR_PROBE_MIN_COC * canvas.unit);
    let radius = -highlight.coc;
    let behind = smoothstep(probe, probe * FAR_BEHIND_SCALE, radius);
    if behind <= 0.0 {
        return 0.0;
    }
    let along = probe / radius;
    let crossing_y = y as f32 + along * (highlight.y as f32 - y as f32);
    let crossing_x = x as f32 + along * (highlight.x as f32 - x as f32);
    behind * bilinear_blocking(coc, crossing_y, crossing_x, probe)
}

/// Returns the far blocking of the probe disc of radius `probe` at the fractional pixel position, bilinear between the four nearest pixels: a pixel that is in focus or in front blocks fully, a far pixel fully up to [`FAR_BLOCKED_SCALE`] times the probe radius and not at all above it.
fn bilinear_blocking(coc: &Array2<f32>, y: f32, x: f32, probe: f32) -> f32 {
    let (height, width) = coc.dim();
    let blocking = |row: f32, column: f32| {
        let value = coc[[
            (row as usize).min(height - 1),
            (column as usize).min(width - 1),
        ]];
        if value >= 0.0 {
            1.0
        } else {
            1.0 - smoothstep(probe * FAR_BLOCKED_SCALE, probe, -value)
        }
    };
    let (top, left) = (y.floor().max(0.0), x.floor().max(0.0));
    let (fy, fx) = ((y - top).clamp(0.0, 1.0), (x - left).clamp(0.0, 1.0));
    let upper = blocking(top, left) * (1.0 - fx) + blocking(top, left + 1.0) * fx;
    let lower = blocking(top + 1.0, left) * (1.0 - fx) + blocking(top + 1.0, left + 1.0) * fx;
    upper * (1.0 - fy) + lower * fy
}

/// The frame [`splat`] draws highlights into and how.
pub(super) struct Canvas<'a> {
    /// Signed CoC of the whole frame in the splat's pixels, positive in the foreground.
    pub(super) coc: &'a Array2<f32>,
    /// Row and column of the frame at which the splatted render starts; the render may cover part of the frame.
    pub(super) origin: [usize; 2],
    /// Size of one pixel of the sampled gather in the splat's pixels. The CoC thresholds of the occlusion follow the
    /// gather and are given in its pixels.
    pub(super) unit: f32,
    /// Blurred foreground surfaces cut into the discs of background highlights, as in the gather.
    pub(super) eclipsed: bool,
    /// Factors (x, y) that pixel offsets are multiplied by before they are compared with the radius, which squeezes
    /// the disc into an ellipse inside it ([`pixel_aspect_scale`]).
    pub(super) scale: [f32; 2],
    /// Aperture image and lens effects that shape the discs; `None` draws plain discs.
    pub(super) lens: Option<&'a Lens>,
    /// Shift (x, y) of a plain foreground disc per pixel of its radius, against the direction of the offset, in the
    /// squeezed space of `scale`: the inverse-foreground bokeh shape's (`disc_shift`), zero without it. Accurate
    /// shifts every foreground disc so, and a highlight drawn centred moved when switching between the qualities.
    pub(super) phase: [f32; 2],
}

/// One highlight prepared for [`splat`]: how far its disc reaches, the sum of its feathered weights over the frame and,
/// with an eclipse, the foreground CoC range that can cut it.
struct Disc<'h> {
    /// The highlight.
    highlight: &'h Highlight,
    /// Pixels the disc reaches from its centre pixel in every direction.
    reach: i64,
    /// Sum of the disc's weights per channel over the frame, so that it spreads exactly its energy.
    total: [f32; 4],
    /// Weights of a lens-shaped disc, kept because they cost far more than a plain disc's, which has none.
    stencil: Option<Stencil>,
    /// Foreground CoC range of an eclipsed background highlight.
    front: Option<[f32; 2]>,
}

/// The weights of a lens-shaped disc where it can reach.
struct Stencil {
    /// Reached columns, as offsets from the source, of every row from the topmost on, and where their weights start.
    rows: Vec<(Range<i64>, usize)>,
    /// The weights, row by row.
    weights: Vec<[f32; 4]>,
}

impl Stencil {
    /// Works out the weights of the disc of `highlight`, which reaches `reach` pixels, and their sum per channel.
    fn new(lens: &Lens, highlight: &Highlight, reach: i64) -> (Self, [f32; 4]) {
        let source = [highlight.y as f32, highlight.x as f32];
        let shape = Shape::new(lens, source, highlight.radius.copysign(highlight.coc));
        let mut stencil = Self {
            rows: Vec::with_capacity(2 * reach as usize + 1),
            weights: Vec::new(),
        };
        let mut total = [0.0; 4];
        for dy in -reach..=reach {
            let columns = shape.columns(dy, reach);
            stencil.rows.push((columns.clone(), stencil.weights.len()));
            let row = (highlight.y as i64 + dy) as f32;
            stencil.weights.extend(columns.map(|dx| {
                let weight = shape.weights([row, (highlight.x as i64 + dx) as f32]);
                for (sum, value) in total.iter_mut().zip(weight) {
                    *sum += value;
                }
                weight
            }));
        }
        (stencil, total)
    }

    /// Returns the weights of the disc of `highlight`, which reaches `reach` pixels, at the frame `columns` of the frame
    /// row `y`. The disc must reach all of them.
    fn row(
        &self,
        highlight: &Highlight,
        y: usize,
        columns: Range<usize>,
        reach: i64,
    ) -> &[[f32; 4]] {
        let (reached, start) = &self.rows[(y as i64 - highlight.y as i64 + reach) as usize];
        let first = columns.start as i64 - highlight.x as i64 - reached.start;
        &self.weights[start + first as usize..][..columns.len()]
    }
}

/// Everything the bands of [`splat`] share.
struct Scene<'a> {
    /// The frame and how discs look in it.
    canvas: &'a Canvas<'a>,
    /// Front-layer transmittance of each pixel of the render.
    transmittance: &'a ArrayView2<'a, f32>,
    /// The highlights to draw.
    discs: &'a [Disc<'a>],
    /// The blurred foreground that cuts into background discs, with [`Canvas::eclipsed`].
    eclipse: Option<&'a Eclipse<'a>>,
    /// Where no surface hides a background disc ([`spans::open_up_to`]); `None` without background discs.
    open: Option<&'a Array2<f32>>,
}

/// Returns the shift (x, y) in the squeezed space of `canvas.scale` that moves `highlight`'s plain disc away from its
/// source: `canvas.phase` times the radius in the foreground, none behind the focal plane.
fn disc_shift(highlight: &Highlight, canvas: &Canvas<'_>) -> [f32; 2] {
    if highlight.coc > 0.0 {
        canvas.phase.map(|phase| phase * highlight.radius)
    } else {
        [0.0; 2]
    }
}

/// Returns the feathered weight of `highlight`'s disc at offset `(dy, dx)` from its centre pixel, given the squeeze
/// `scale` and the `shift` of [`disc_shift`].
fn disc_weight(
    highlight: &Highlight,
    scale: [f32; 2],
    shift: [f32; 2],
    (dy, dx): (i64, i64),
) -> f32 {
    let distance = (shift[0] - dx as f32 * scale[0]).hypot(shift[1] - dy as f32 * scale[1]);
    (highlight.radius - distance + 0.5).clamp(0.0, 1.0)
}

impl<'h> Disc<'h> {
    /// Prepares `highlight` for a frame of `canvas`.
    fn new(highlight: &'h Highlight, canvas: &Canvas<'_>, eclipse: Option<&Eclipse<'_>>) -> Self {
        let stretch = canvas.lens.map_or(1.0, |lens| {
            lens.reach_scale([highlight.y as f32, highlight.x as f32])
        });
        let [shift_x, shift_y] = disc_shift(highlight, canvas);
        let shift = (shift_x / canvas.scale[0]).hypot(shift_y / canvas.scale[1]);
        let reach = (highlight.radius * stretch + shift).ceil() as i64 + 2;
        // The weights outside the frame count too: a disc that the frame edge cuts is no brighter inside.
        let (stencil, total) = match canvas.lens {
            Some(lens) => {
                let (stencil, total) = Stencil::new(lens, highlight, reach);
                (Some(stencil), total)
            }
            None => (None, [spans::total(highlight, canvas, reach); 4]),
        };
        let front = eclipse
            .filter(|_| highlight.coc < 0.0)
            .and_then(|eclipse| eclipse.range(highlight.y, highlight.x, highlight.radius));
        Self {
            highlight,
            reach,
            total,
            stencil,
            front,
        }
    }
}

/// Adds every highlight to `render`, the part of the frame from `canvas.origin` on, as a disc with a one pixel feather
/// whose total weight over the frame is one, so that every stripe of a frame draws the same disc. A disc is hidden where
/// a nearer surface covers it and dimmed by `transmittance`, the front-layer transmittance of each pixel of `render`,
/// see [`visibility`].
pub(super) fn splat(
    mut render: ArrayViewMut3<'_, f32>,
    transmittance: &ArrayView2<'_, f32>,
    canvas: &Canvas<'_>,
    highlights: &[Highlight],
) {
    let eclipse = canvas
        .eclipsed
        .then(|| Eclipse::new(canvas.coc, canvas.unit));
    let open = highlights
        .iter()
        .any(|highlight| highlight.coc < 0.0)
        .then(|| spans::open_up_to(canvas.coc, canvas.unit));
    let round = if canvas.lens.is_some() {
        let largest = highlights.iter().map(|highlight| highlight.radius);
        let side = 2.0 * largest.fold(0.0, f32::max) + 1.0;
        MAX_KEPT_WEIGHTS / (side * side) as usize
    } else {
        highlights.len()
    };
    for highlights in highlights.chunks(round.max(crate::parallel::thread_count())) {
        let discs = prepare_discs(highlights, canvas, eclipse.as_ref());
        let scene = Scene {
            canvas,
            transmittance,
            discs: &discs,
            eclipse: eclipse.as_ref(),
            open: open.as_ref(),
        };
        draw_discs(render.view_mut(), &scene);
    }
}

/// Prepares every one of the `highlights`, in order.
fn prepare_discs<'h>(
    highlights: &'h [Highlight],
    canvas: &Canvas<'_>,
    eclipse: Option<&Eclipse<'_>>,
) -> Vec<Disc<'h>> {
    let parts = PARTS_PER_THREAD * crate::parallel::thread_count();
    crate::parallel::run_queue(
        highlights
            .chunks(highlights.len().div_ceil(parts).max(1))
            .map(|chunk| {
                move || {
                    chunk
                        .iter()
                        .map(|highlight| Disc::new(highlight, canvas, eclipse))
                        .collect::<Vec<_>>()
                }
            })
            .collect(),
    )
    .into_iter()
    .flatten()
    .collect()
}

/// Draws the discs of `scene` into `render`, in bands of rows.
fn draw_discs(mut render: ArrayViewMut3<'_, f32>, scene: &Scene<'_>) {
    crate::parallel::run_queue(
        render
            .axis_chunks_iter_mut(Axis(0), SPLAT_BAND_ROWS)
            .enumerate()
            .map(|(index, band)| {
                let first_row = scene.canvas.origin[0] + index * SPLAT_BAND_ROWS;
                move || splat_band(band, first_row, scene)
            })
            .collect(),
    );
}

/// Draws the discs of `scene` into `band`, the render rows from frame row `first_row` on; see [`splat`].
fn splat_band(mut band: ArrayViewMut3<'_, f32>, first_row: usize, scene: &Scene<'_>) {
    let canvas = scene.canvas;
    let (frame_height, frame_width) = canvas.coc.dim();
    let (rows, columns, _) = band.dim();
    let left = canvas.origin[1];
    let last_row = (first_row + rows).min(frame_height) as i64 - 1;
    let end_column = (left + columns).min(frame_width) as i64;
    for disc in scene.discs {
        let (centre_y, centre_x) = (disc.highlight.y as i64, disc.highlight.x as i64);
        for y in
            (centre_y - disc.reach).max(first_row as i64)..=(centre_y + disc.reach).min(last_row)
        {
            let mut row = band.index_axis_mut(Axis(0), y as usize - first_row);
            let span = match &disc.stencil {
                Some(stencil) => {
                    let columns = &stencil.rows[(y - centre_y + disc.reach) as usize].0;
                    Span {
                        touched: columns.clone(),
                        solid: columns.clone(),
                    }
                }
                None => Span::new(disc.highlight, canvas, y - centre_y, disc.reach),
            };
            let within = |offsets: &Range<i64>| {
                let start = (centre_x + offsets.start).clamp(left as i64, end_column);
                start as usize..(centre_x + offsets.end).clamp(start, end_column) as usize
            };
            let (touched, solid) = (within(&span.touched), within(&span.solid));
            let slow = if draw_row(&mut row, y as usize, solid.clone(), disc, scene) {
                (touched.start..solid.start).chain(solid.end..touched.end)
            } else {
                touched.chain(0..0)
            };
            for x in slow {
                draw_pixel(
                    row.index_axis_mut(Axis(0), x - left),
                    (y as usize, x),
                    disc,
                    scene,
                );
            }
        }
    }
}

/// Draws `disc` at the frame `columns` of `row`, frame row `y`, where its weight is one or kept in its stencil, and
/// returns whether it did: not where something may hide a part of them, and not into a render without exactly RGBA. The
/// values equal [`draw_pixel`]'s.
fn draw_row(
    row: &mut ArrayViewMut2<'_, f32>,
    y: usize,
    columns: Range<usize>,
    disc: &Disc<'_>,
    scene: &Scene<'_>,
) -> bool {
    let (canvas, highlight) = (scene.canvas, disc.highlight);
    let near = highlight.coc >= 0.0;
    let seen_whole = || {
        disc.front.is_none()
            && scene.open.is_some_and(|open| {
                let limits = open.slice(s![y, columns.clone()]);
                limits.iter().all(|&limit| -highlight.coc <= limit)
            })
    };
    if columns.is_empty() || row.ncols() != ALPHA + 1 || !(near || seen_whole()) {
        return false;
    }
    let [top, left] = canvas.origin;
    let render_columns = columns.start - left..columns.end - left;
    let transmittance = scene
        .transmittance
        .slice(s![y - top, render_columns.clone()]);
    let mut row = row.slice_mut(s![render_columns, ..]);
    let (Some(values), Some(transmittance)) = (row.as_slice_mut(), transmittance.as_slice()) else {
        return false;
    };
    let pixels = values.as_chunks_mut::<{ ALPHA + 1 }>().0;
    let light = highlight.rgba;
    // A channel without weight gets no light.
    let total = disc
        .total
        .map(|total| if total > 0.0 { total } else { f32::INFINITY });
    let add = |pixel: &mut [f32; 4], seen: f32, weight: &[f32; 4]| {
        for channel in 0..=ALPHA {
            pixel[channel] += light[channel] * seen * weight[channel] / total[channel];
        }
    };
    let dimmed = !near && !canvas.eclipsed;
    let seen = |transmittance: &f32| {
        if dimmed {
            transmittance.clamp(0.0, 1.0)
        } else {
            1.0
        }
    };
    if let Some(stencil) = &disc.stencil {
        let weights = stencil.row(highlight, y, columns, disc.reach);
        for ((pixel, transmittance), weight) in pixels.iter_mut().zip(transmittance).zip(weights) {
            add(pixel, seen(transmittance), weight);
        }
    } else if dimmed {
        for (pixel, transmittance) in pixels.iter_mut().zip(transmittance) {
            add(pixel, seen(transmittance), &[1.0; 4]);
        }
    } else {
        for pixel in pixels {
            add(pixel, 1.0, &[1.0; 4]);
        }
    }
    true
}

/// Draws `disc` into the render `pixel` at the frame position `(y, x)`.
fn draw_pixel(
    mut pixel: ArrayViewMut1<'_, f32>,
    (y, x): (usize, usize),
    disc: &Disc<'_>,
    scene: &Scene<'_>,
) {
    let (canvas, highlight) = (scene.canvas, disc.highlight);
    let weight = if let Some(stencil) = &disc.stencil {
        stencil.row(highlight, y, x..x + 1, disc.reach)[0]
    } else {
        let offset = (y as i64 - highlight.y as i64, x as i64 - highlight.x as i64);
        let shift = disc_shift(highlight, canvas);
        [disc_weight(highlight, canvas.scale, shift, offset); 4]
    };
    if weight.iter().all(|&value| value <= 0.0) {
        return;
    }
    let [top, left] = canvas.origin;
    let transmittance = scene.transmittance[[y - top, x - left]];
    let open = highlight.coc < 0.0
        && scene
            .open
            .is_some_and(|open| -highlight.coc <= open[[y, x]]);
    let mut seen = if open {
        behind_front(canvas, transmittance)
    } else {
        visibility(canvas, (y, x), highlight, transmittance)
    };
    if let (Some(eclipse), Some(range)) = (scene.eclipse, disc.front)
        && seen > 0.0
    {
        let ray = [(y, highlight.y), (x, highlight.x)]
            .map(|(pixel, source)| (pixel as f32 - source as f32) / highlight.radius);
        seen *= 1.0 - eclipse.hidden((y, x), ray, range);
    }
    for (channel, value) in pixel.iter_mut().take(ALPHA + 1).enumerate() {
        if disc.total[channel] > 0.0 {
            *value += highlight.rgba[channel] * seen * weight[channel] / disc.total[channel];
        }
    }
}

#[cfg(test)]
/// Tests for highlight extraction and the disc splat.
mod tests;
