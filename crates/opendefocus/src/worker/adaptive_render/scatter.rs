//! Highlight scatter of the half-resolution Fast path: small, much brighter than their surroundings pixels are drawn as exact bokeh discs, because a sampled gather only hits them with a few samples and shows spiral ribs.
/// Aperture image sampling.
mod aperture;
/// Eclipse of background highlights by the blurred foreground.
mod eclipse;
/// Disc shapes of the aperture image and the lens effects.
mod lens;

use super::{SourceFrame, half::smoothstep};
pub(super) use aperture::Aperture;
use eclipse::{Eclipse, FRONT_COC};
pub(super) use lens::Lens;
use ndarray::{Array2, Array3, ArrayView2, ArrayViewMut3, Axis};

/// Index of the alpha channel.
pub(super) const ALPHA: usize = 3;
/// Rows per band of [`splat`].
const SPLAT_BAND_ROWS: usize = 8;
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

/// Returns the factors (x, y) that map pixel offsets into the round lens space at `pixel_aspect`, as `pixel_aspect_scale` in the gather: the disc is squeezed along the wide axis of the pixels.
pub(super) fn pixel_aspect_scale(pixel_aspect: f32) -> [f32; 2] {
    [pixel_aspect.max(1.0), 1.0 / pixel_aspect.min(1.0)]
}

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
    let front = if canvas.eclipsed {
        1.0
    } else {
        transmittance.clamp(0.0, 1.0)
    };
    (1.0 - sharp_hidden(canvas, y, x, highlight.coc))
        * (1.0 - far_hidden(canvas, y, x, highlight))
        * front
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
    /// Weights of a lens-shaped disc over its square of side `2 * reach + 1`, row by row, kept because they cost far
    /// more than a plain disc's; empty for a plain disc.
    stencil: Vec<[f32; 4]>,
    /// Foreground CoC range of an eclipsed background highlight.
    front: Option<[f32; 2]>,
    /// Whether the disc has pixels whose own disc crosses the frame edge, which [`frame_share`] or `edge_table`
    /// renormalises.
    near_edge: bool,
    /// Summed-area table of a lens-shaped `stencil` near the frame edge, of side `2 * reach + 2`, for
    /// [`Disc::stencil_share`]; empty otherwise.
    edge_table: Vec<[f32; 4]>,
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

/// Returns the share of the plain disc of `highlight`'s radius around frame pixel `(y, x)` whose pixels lie inside the
/// frame. The gather divides every pixel by the weights of the sources that reach it, and near the frame edge part of
/// them lie outside it, so Accurate brightens a disc there, by up to twice at the edge: a disc drawn with its plain
/// weights was 10 % darker beside the edge, and one across the edge stayed with the gather, which showed it as grain.
/// The sources share the highlight's radius, as around a highlight in a uniform blur; rows are integrated as chords.
fn frame_share(highlight: &Highlight, canvas: &Canvas<'_>, (y, x): (i64, i64)) -> f32 {
    let (height, width) = canvas.coc.dim();
    let [scale_x, scale_y] = canvas.scale;
    let [shift_x, shift_y] = disc_shift(highlight, canvas);
    // The sources that reach the pixel lie on the disc around it, moved against the shift of their discs.
    let (centre_y, centre_x) = (y as f32 - shift_y / scale_y, x as f32 - shift_x / scale_x);
    let radius = highlight.radius;
    let (rows, columns) = (radius / scale_y, radius / scale_x);
    let (last_y, last_x) = (height as f32 - 0.5, width as f32 - 0.5);
    if centre_y - rows >= -0.5
        && centre_y + rows <= last_y
        && centre_x - columns >= -0.5
        && centre_x + columns <= last_x
    {
        return 1.0;
    }
    let (mut inside, mut all) = (0.0, 0.0);
    for row in (centre_y - rows).ceil() as i64..=(centre_y + rows).floor() as i64 {
        let offset = (row as f32 - centre_y) * scale_y;
        let half = (radius * radius - offset * offset).max(0.0).sqrt() / scale_x;
        all += 2.0 * half;
        if (0..height as i64).contains(&row) {
            inside += ((centre_x + half).min(last_x) - (centre_x - half).max(-0.5)).max(0.0);
        }
    }
    if all > 0.0 { inside / all } else { 1.0 }
}

/// Returns the per-channel weights of `highlight`'s disc at frame pixel `(y, x)`.
fn weights(highlight: &Highlight, canvas: &Canvas<'_>, (y, x): (i64, i64)) -> [f32; 4] {
    match canvas.lens {
        Some(lens) => lens.weights(
            [y as f32, x as f32],
            [highlight.y as f32, highlight.x as f32],
            highlight.radius.copysign(highlight.coc),
        ),
        None => {
            [disc_weight(
                highlight,
                canvas.scale,
                disc_shift(highlight, canvas),
                (y - highlight.y as i64, x - highlight.x as i64),
            ); 4]
        }
    }
}

impl<'h> Disc<'h> {
    /// Prepares `highlight` for a frame of `canvas`.
    fn new(highlight: &'h Highlight, canvas: &Canvas<'_>, eclipse: Option<&Eclipse<'_>>) -> Self {
        let (height, width) = canvas.coc.dim();
        let stretch = canvas.lens.map_or(1.0, |lens| {
            lens.reach_scale([highlight.y as f32, highlight.x as f32])
        });
        let [shift_x, shift_y] = disc_shift(highlight, canvas);
        let shift = (shift_x / canvas.scale[0]).hypot(shift_y / canvas.scale[1]);
        let reach = (highlight.radius * stretch + shift).ceil() as i64 + 2;
        let side = 2 * reach + 1;
        let mut stencil = Vec::new();
        if canvas.lens.is_some() {
            stencil.resize((side * side) as usize, [0.0; 4]);
        }
        let mut total = [0.0; 4];
        // The weights outside the frame count too: the splat renormalises the disc there, as the gather does.
        for y in highlight.y as i64 - reach..=highlight.y as i64 + reach {
            for x in highlight.x as i64 - reach..=highlight.x as i64 + reach {
                let weight = weights(highlight, canvas, (y, x));
                for (sum, value) in total.iter_mut().zip(weight) {
                    *sum += value;
                }
                if let Some(cell) = stencil.get_mut(
                    ((y - highlight.y as i64 + reach) * side + x - highlight.x as i64 + reach)
                        as usize,
                ) {
                    *cell = weight;
                }
            }
        }
        let front = eclipse
            .filter(|_| highlight.coc < 0.0)
            .and_then(|eclipse| eclipse.range(highlight.y, highlight.x, highlight.radius));
        let (centre_y, centre_x, margin) = (highlight.y as i64, highlight.x as i64, 2 * reach);
        let near_edge = centre_y < margin
            || centre_x < margin
            || centre_y + margin >= height as i64
            || centre_x + margin >= width as i64;
        let edge_table = if near_edge {
            summed_area(&stencil, side as usize)
        } else {
            Vec::new()
        };
        Self {
            highlight,
            reach,
            total,
            stencil,
            front,
            near_edge,
            edge_table,
        }
    }

    /// Returns the per-channel share of a lens-shaped disc's weight that the gather's normaliser at frame pixel
    /// `(y, x)` keeps in a frame of `height` by `width`: the stencil's sum over the offsets whose source lies inside the
    /// frame, as around a highlight among sources of its own shape. `frame_share` is the plain disc's analytic form.
    fn stencil_share(&self, (y, x): (i64, i64), (height, width): (usize, usize)) -> [f32; 4] {
        let reach = self.reach;
        let side = (2 * reach + 2) as usize;
        // Stencil offsets `o` (destination minus source) whose source `(y, x) - o` lies inside the frame, as the table's
        // bounds: the first index is the offset plus `reach`, the last one past it.
        let span = |pixel: i64, size: usize| {
            let low = (pixel - size as i64 + 1).max(-reach) + reach;
            let high = (pixel.min(reach) + reach + 1).max(low);
            (low as usize, high as usize)
        };
        let (top, bottom) = span(y, height);
        let (left, right) = span(x, width);
        let cell = |row: usize, column: usize| self.edge_table[row * side + column];
        let (below_right, above_right) = (cell(bottom, right), cell(top, right));
        let (below_left, above_left) = (cell(bottom, left), cell(top, left));
        std::array::from_fn(|channel| {
            let inside = below_right[channel] - above_right[channel] - below_left[channel]
                + above_left[channel];
            if self.total[channel] > 0.0 && inside > 0.0 {
                (inside / self.total[channel]).min(1.0)
            } else {
                1.0
            }
        })
    }
}

/// Returns the summed-area table of `stencil`, a square of `side` cells row by row, with a zero first row and column:
/// cell `(row, column)` of side `side + 1` holds the sum of the stencil's cells above and left of it. Empty for an
/// empty stencil.
fn summed_area(stencil: &[[f32; 4]], side: usize) -> Vec<[f32; 4]> {
    if stencil.is_empty() {
        return Vec::new();
    }
    let wide = side + 1;
    let mut table = vec![[0.0f32; 4]; wide * wide];
    for row in 0..side {
        let mut running = [0.0f32; 4];
        for column in 0..side {
            let value = stencil[row * side + column];
            for channel in 0..4 {
                running[channel] += value[channel];
                table[(row + 1) * wide + column + 1][channel] =
                    table[row * wide + column + 1][channel] + running[channel];
            }
        }
    }
    table
}

/// Adds every highlight to `render`, the part of the frame from `canvas.origin` on, as a disc with a one pixel feather
/// whose total weight over the frame is one, so that every stripe of a frame draws the same disc. A disc is hidden where
/// a nearer surface covers it and dimmed by `transmittance`, the front-layer transmittance of each pixel of `render`,
/// see [`visibility`]. Bands of rows are
/// dealt out to the threads in turn, because highlights gather in a few parts of a frame.
pub(super) fn splat(
    mut render: ArrayViewMut3<'_, f32>,
    transmittance: &ArrayView2<'_, f32>,
    canvas: &Canvas<'_>,
    highlights: &[Highlight],
) {
    let eclipse = canvas
        .eclipsed
        .then(|| Eclipse::new(canvas.coc, canvas.unit));
    let threads = crate::parallel::thread_count();
    let eclipse_ref = eclipse.as_ref();
    let discs: Vec<Disc<'_>> = crate::parallel::run_all(
        highlights
            .chunks(highlights.len().div_ceil(threads).max(1))
            .map(|chunk| {
                move || {
                    chunk
                        .iter()
                        .map(|highlight| Disc::new(highlight, canvas, eclipse_ref))
                        .collect::<Vec<_>>()
                }
            })
            .collect(),
    )
    .into_iter()
    .flatten()
    .collect();
    let mut work: Vec<Vec<(usize, ArrayViewMut3<'_, f32>)>> =
        (0..threads).map(|_| Vec::new()).collect();
    for (index, band) in render
        .axis_chunks_iter_mut(Axis(0), SPLAT_BAND_ROWS)
        .enumerate()
    {
        work[index % threads].push((canvas.origin[0] + index * SPLAT_BAND_ROWS, band));
    }
    let (discs, eclipse) = (&discs, eclipse.as_ref());
    crate::parallel::run_all(
        work.into_iter()
            .map(|bands| {
                move || {
                    for (first_row, band) in bands {
                        splat_band(band, first_row, transmittance, canvas, discs, eclipse);
                    }
                }
            })
            .collect(),
    );
}

/// Draws `discs` into `band`, the render rows from frame row `first_row` on; see [`splat`].
fn splat_band(
    mut band: ArrayViewMut3<'_, f32>,
    first_row: usize,
    transmittance: &ArrayView2<'_, f32>,
    canvas: &Canvas<'_>,
    discs: &[Disc<'_>],
    eclipse: Option<&Eclipse<'_>>,
) {
    let (frame_height, frame_width) = canvas.coc.dim();
    let (rows, columns, channels) = band.dim();
    let channels = channels.min(4);
    let [top, left] = canvas.origin;
    let last_row = (first_row + rows).min(frame_height) as i64 - 1;
    let last_column = (left + columns).min(frame_width) as i64 - 1;
    for disc in discs {
        let highlight = disc.highlight;
        let (centre_y, centre_x) = (highlight.y as i64, highlight.x as i64);
        for y in
            (centre_y - disc.reach).max(first_row as i64)..=(centre_y + disc.reach).min(last_row)
        {
            for x in
                (centre_x - disc.reach).max(left as i64)..=(centre_x + disc.reach).min(last_column)
            {
                let side = 2 * disc.reach + 1;
                let mut weight = disc
                    .stencil
                    .get(((y - centre_y + disc.reach) * side + x - centre_x + disc.reach) as usize)
                    .copied()
                    .unwrap_or_else(|| weights(highlight, canvas, (y, x)));
                if weight.iter().all(|&value| value <= 0.0) {
                    continue;
                }
                if disc.near_edge {
                    if disc.edge_table.is_empty() {
                        let share = frame_share(highlight, canvas, (y, x));
                        weight = weight.map(|value| value / share);
                    } else {
                        let share = disc.stencil_share((y, x), (frame_height, frame_width));
                        weight = std::array::from_fn(|channel| weight[channel] / share[channel]);
                    }
                }
                let (y, x) = (y as usize, x as usize);
                let pixel = [y - first_row, x - left];
                let transmittance = transmittance[[y - top, x - left]];
                let mut seen = visibility(canvas, (y, x), highlight, transmittance);
                if let (Some(eclipse), Some(range)) = (eclipse, disc.front)
                    && seen > 0.0
                {
                    let ray = [(y, highlight.y), (x, highlight.x)]
                        .map(|(pixel, source)| (pixel as f32 - source as f32) / highlight.radius);
                    seen *= 1.0 - eclipse.hidden((y, x), ray, range);
                }
                for channel in 0..channels {
                    if disc.total[channel] > 0.0 {
                        band[[pixel[0], pixel[1], channel]] +=
                            highlight.rgba[channel] * seen * weight[channel] / disc.total[channel];
                    }
                }
            }
        }
    }
}

#[cfg(test)]
/// Tests for highlight extraction and the disc splat.
mod tests;
