//! Highlight scatter of the half-resolution Fast path: small, much brighter than their surroundings pixels are drawn as exact bokeh discs, because a sampled gather only hits them with a few samples and shows spiral ribs.
/// Eclipse of background highlights by the blurred foreground.
mod eclipse;

use super::half::{FRONT_TRANSMITTANCE, smoothstep};
use crate::datamodel::{Settings, render::FilterMode};
use eclipse::{Eclipse, FRONT_COC};
use ndarray::{Array2, Array3};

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

/// Returns whether the aperture is a plain disc: a flat disc, squeezed by the pixel aspect, is all this scatter can draw, so any filter image, non-uniform effect or axial aberration leaves the highlights to the gather.
pub(super) fn plain_disc(settings: &Settings) -> bool {
    let lens = &settings.non_uniform;
    settings.render.filter.mode() == FilterMode::Simple
        && !(lens.catseye.enable
            || lens.astigmatism.enable
            || lens.barndoors.enable
            || lens.axial_aberration.enable)
}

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

/// Returns the highlight that pixel `(y, x)` of `rgba` scatters, if any: see [`extract`]. `y` and `x` must not lie on the frame edge.
fn highlight_at(
    rgba: &Array3<f32>,
    coc: &Array2<f32>,
    max_radius: f32,
    y: usize,
    x: usize,
) -> Option<Highlight> {
    let (height, width, _) = rgba.dim();
    let radius = coc[[y, x]].abs().min(max_radius);
    // Discs that cross the frame edge stay with the gather, which extends the edge pixels.
    let reach = radius + 1.0;
    let inside = y as f32 >= reach
        && x as f32 >= reach
        && (y as f32) + reach < height as f32
        && (x as f32) + reach < width as f32;
    if radius < MIN_RADIUS || !inside {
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
        rgba: std::array::from_fn(|channel| rgba[[y, x, channel]] * share),
    })
}

/// Returns how much of `highlight` is seen at pixel `(y, x)`, following the gather. A foreground highlight belongs to the front layer, one normalised gather in which no near source hides another, so it is always seen. A background highlight is hidden by surfaces that are in focus or barely blurred in front of it, when they are nearer (a larger CoC, positive is foreground), and by a less blurred far surface in front of it (`far_hidden`). Behind a blurred foreground it is dimmed by that foreground's `transmittance`, as the gather composites the front layer over the far one, unless `eclipsed`, where an [`Eclipse`] cuts its rays.
fn visibility(
    coc: &Array2<f32>,
    (y, x): (usize, usize),
    highlight: &Highlight,
    eclipsed: bool,
    transmittance: f32,
) -> f32 {
    if highlight.coc >= 0.0 {
        return 1.0;
    }
    let front = if eclipsed {
        1.0
    } else {
        transmittance.clamp(0.0, 1.0)
    };
    (1.0 - sharp_hidden(coc, y, x, highlight.coc))
        * (1.0 - far_hidden(coc, y, x, highlight))
        * front
}

/// Returns how much of a background highlight with CoC `source_coc` a surface at pixel `(y, x)` that is in focus or in front of it hides. A blurred foreground surface belongs to the front layer and is left to its transmittance or the [`Eclipse`]: hiding the highlight there drew a hard cut through its disc along the silhouette. The CoC is averaged over 3x3 pixels to soften the silhouette.
fn sharp_hidden(coc: &Array2<f32>, y: usize, x: usize, source_coc: f32) -> f32 {
    let (height, width) = coc.dim();
    let rows = y.saturating_sub(1)..=(y + 1).min(height - 1);
    let columns = x.saturating_sub(1)..=(x + 1).min(width - 1);
    let count = rows.clone().count() * columns.clone().count();
    let mut sum = 0.0;
    for ny in rows {
        for nx in columns.clone() {
            sum += coc[[ny, nx]];
        }
    }
    let here = sum / count as f32;
    let nearer = ((here - source_coc - OCCLUDE_FROM) / OCCLUDE_RAMP).clamp(0.0, 1.0);
    let sharp = ((here + FOCUS_BLUR_LIMIT) / FOCUS_BLUR_RAMP).clamp(0.0, 1.0);
    let front = smoothstep(FRONT_COC[0], FRONT_COC[1], here);
    nearer * sharp * (1.0 - front)
}

/// Returns how much of a background `highlight` the far surface at pixel `(y, x)` hides, with the gather's far occlusion tested on the highlight's own ray: the surface probes a disc of [`FAR_PROBE_SCALE`] times its CoC, the highlight is behind it by its CoC (zero at the probe radius, one at [`FAR_BEHIND_SCALE`] times it), and its ray crosses the probe depth at `probe / radius` of the way from the pixel to the highlight, where the pixel there blocks it unless it is more blurred than the probe radius. Rays from highlights that do not lie behind the surface are never hidden.
fn far_hidden(coc: &Array2<f32>, y: usize, x: usize, highlight: &Highlight) -> f32 {
    let surface = coc[[y, x]];
    if surface >= 0.0 {
        return 0.0;
    }
    let probe = FAR_PROBE_SCALE * (-surface).max(FAR_PROBE_MIN_COC);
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

/// Adds every highlight to `render` as a disc with a one pixel feather whose total weight is one, hidden where a nearer surface in `coc` covers it. With `eclipsed` blurred foreground surfaces cut into the discs of background highlights, as in the gather. Pixel offsets are multiplied by `scale` (x, y) before they are compared with the radius, which squeezes the disc into an ellipse inside it ([`pixel_aspect_scale`]).
pub(super) fn splat(
    render: &mut Array3<f32>,
    coc: &Array2<f32>,
    highlights: &[Highlight],
    eclipsed: bool,
    scale: [f32; 2],
) {
    let (height, width, _) = render.dim();
    let eclipse = eclipsed.then(|| Eclipse::new(coc));
    for highlight in highlights {
        let front = eclipse
            .as_ref()
            .filter(|_| highlight.coc < 0.0)
            .and_then(|eclipse| {
                let range = eclipse.range(highlight.y, highlight.x, highlight.radius)?;
                Some((eclipse, range))
            });
        let reach = highlight.radius.ceil() as i64 + 1;
        let mut weights = Vec::new();
        let mut total = 0.0;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (y, x) = (highlight.y as i64 + dy, highlight.x as i64 + dx);
                let distance = (dx as f32 * scale[0]).hypot(dy as f32 * scale[1]);
                let weight = (highlight.radius - distance + 0.5).clamp(0.0, 1.0);
                if weight > 0.0 && y >= 0 && x >= 0 && y < height as i64 && x < width as i64 {
                    weights.push((y as usize, x as usize, weight));
                    total += weight;
                }
            }
        }
        for (y, x, weight) in weights {
            let transmittance = render[[y, x, FRONT_TRANSMITTANCE]];
            let mut seen =
                weight * visibility(coc, (y, x), highlight, eclipsed, transmittance) / total;
            if let Some((eclipse, range)) = front
                && seen > 0.0
            {
                let ray = [(y, highlight.y), (x, highlight.x)]
                    .map(|(pixel, source)| (pixel as f32 - source as f32) / highlight.radius);
                seen *= 1.0 - eclipse.hidden((y, x), ray, range);
            }
            for channel in 0..4 {
                render[[y, x, channel]] += highlight.rgba[channel] * seen;
            }
        }
    }
}

#[cfg(test)]
/// Tests for highlight extraction and the disc splat.
mod tests {
    use super::*;

    /// Scale of square pixels: the disc stays round.
    const ROUND: [f32; 2] = [1.0, 1.0];

    /// A black 40x40 half render whose front layer lets everything through: RGBA and the transmittance.
    fn open_render() -> Array3<f32> {
        Array3::from_shape_fn((40, 40, FRONT_TRANSMITTANCE + 1), |(_, _, channel)| {
            if channel == FRONT_TRANSMITTANCE {
                1.0
            } else {
                0.0
            }
        })
    }

    /// A dark 40x40 frame with one bright pixel at the centre and a constant CoC, with an open transmittance channel.
    fn frame(coc_radius: f32, peak: f32) -> (Array3<f32>, Array2<f32>) {
        let mut rgba = open_render();
        for channel in 0..4 {
            rgba[[20, 20, channel]] = peak;
        }
        (rgba, Array2::from_elem((40, 40), coc_radius))
    }

    /// Sums the RGBA values of the array, without its transmittance.
    fn total(array: &Array3<f32>) -> f32 {
        array
            .indexed_iter()
            .filter(|((_, _, channel), _)| *channel < 4)
            .map(|(_, value)| value)
            .sum()
    }

    #[test]
    /// A bright pixel is moved entirely onto a disc and the energy is kept.
    fn highlight_becomes_a_disc_with_the_same_energy() {
        let (mut rgba, coc) = frame(6.0, 40.0);
        let before = total(&rgba);
        let highlights = extract(&mut rgba, &coc, 32.0);
        assert_eq!(highlights.len(), 1);
        assert!(total(&rgba).abs() < 1e-3);
        splat(&mut rgba, &coc, &highlights, false, ROUND);
        assert!((total(&rgba) - before).abs() < 1e-2);
        assert!(rgba[[20, 20, 0]] > 0.0 && rgba[[20, 26, 0]] > 0.0 && rgba[[20, 30, 0]] == 0.0);
    }

    #[test]
    /// Highlights in every band of a frame large enough to be searched in parallel are all found, in row order, and keep their energy.
    fn highlights_are_found_across_parallel_bands() {
        let mut rgba = Array3::zeros((200, 200, 4));
        let points: Vec<(usize, usize)> = (20..190)
            .step_by(20)
            .flat_map(|y| (20..190).step_by(20).map(move |x| (y, x)))
            .collect();
        for &(y, x) in &points {
            for channel in 0..4 {
                rgba[[y, x, channel]] = 40.0;
            }
        }
        let before = total(&rgba);
        let highlights = extract(&mut rgba, &Array2::from_elem((200, 200), 6.0), 32.0);
        assert!(
            highlights
                .iter()
                .map(|highlight| (highlight.y, highlight.x))
                .eq(points.iter().copied())
        );
        let taken: f32 = highlights.iter().flat_map(|highlight| highlight.rgba).sum();
        assert!(total(&rgba).abs() < 1e-3 && (taken - before).abs() < 1e-2);
    }

    #[test]
    /// At a pixel aspect of two the disc is squeezed to half its width, and the energy is kept.
    fn pixel_aspect_squeezes_the_disc() {
        let (mut rgba, coc) = frame(8.0, 40.0);
        let before = total(&rgba);
        let highlights = extract(&mut rgba, &coc, 32.0);
        splat(&mut rgba, &coc, &highlights, false, pixel_aspect_scale(2.0));
        assert!((total(&rgba) - before).abs() < 1e-2);
        assert!(rgba[[28, 20, 0]] > 0.0 && rgba[[20, 24, 0]] > 0.0);
        assert!(rgba[[20, 26, 0]] == 0.0 && rgba[[20, 14, 0]] == 0.0);
        assert_eq!(pixel_aspect_scale(0.5), [1.0, 2.0]);
    }

    #[test]
    /// A point of 2x2 pixels, as a point split by the half-size grid becomes, is scattered whole although its pixels
    /// are each other's neighbours.
    fn a_small_cluster_is_scattered_whole() {
        let mut rgba = Array3::zeros((40, 40, 4));
        for (y, x) in [(20, 20), (20, 21), (21, 20), (21, 21)] {
            for channel in 0..4 {
                rgba[[y, x, channel]] = 3.0;
            }
        }
        let highlights = extract(&mut rgba, &Array2::from_elem((40, 40), 6.0), 32.0);
        assert_eq!(highlights.len(), 4);
        assert!(total(&rgba).abs() < 1e-4);
        assert_eq!(darkest_pair_mean(4.0, 1.0, 3.0, 2.0), 1.5);
        assert_eq!(darkest_pair_mean(5.0, 0.0, 5.0, 0.0), 0.0);
    }

    #[test]
    /// Pixels that are dim, have a small disc or a disc across the frame edge stay with the gather.
    fn other_pixels_are_left_alone() {
        for (radius, peak) in [(6.0, 0.5), (1.0, 40.0), (30.0, 40.0)] {
            let (mut rgba, coc) = frame(radius, peak);
            assert!(extract(&mut rgba, &coc, 32.0).is_empty());
            assert_eq!(rgba[[20, 20, 0]], peak);
        }
    }

    #[test]
    /// A foreground highlight is seen whole over a nearer, more blurred foreground surface, as in the front gather.
    fn a_foreground_highlight_is_never_hidden() {
        let (mut rgba, mut coc) = frame(6.0, 40.0);
        let highlights = extract(&mut rgba, &coc, 32.0);
        let mut open = open_render();
        splat(&mut open, &coc, &highlights, false, ROUND);
        for y in 22..40 {
            for x in 0..40 {
                coc[[y, x]] = 10.0;
            }
        }
        let mut covered = open_render();
        splat(&mut covered, &coc, &highlights, false, ROUND);
        assert!((total(&covered) - total(&open)).abs() < 1e-4);
    }

    #[test]
    /// A background highlight is hidden behind a far surface with a much smaller CoC, away from its silhouette, but
    /// not behind a far surface that is about as blurred as itself.
    fn a_less_blurred_far_surface_hides_a_background_highlight() {
        let (mut rgba, mut coc) = frame(-12.0, 40.0);
        let highlights = extract(&mut rgba, &coc, 32.0);
        let mut open = open_render();
        splat(&mut open, &coc, &highlights, false, ROUND);
        for (surface, hidden) in [(-2.0, true), (-10.0, false)] {
            for y in 0..40 {
                for x in 0..20 {
                    coc[[y, x]] = surface;
                }
            }
            let mut render = open_render();
            splat(&mut render, &coc, &highlights, false, ROUND);
            let left = |image: &Array3<f32>| -> f32 {
                (0..40)
                    .flat_map(|y| (8..16).map(move |x| (y, x)))
                    .map(|(y, x)| image[[y, x, 0]])
                    .sum()
            };
            assert!(left(&open) > 0.0);
            assert_eq!(left(&render) < 1e-3, hidden, "surface CoC {surface}");
        }
    }

    #[test]
    /// A sharp or foreground surface hides a background highlight, while another blurred background surface does not.
    fn only_sharp_or_foreground_surfaces_hide_a_highlight() {
        let (mut rgba, mut coc) = frame(-6.0, 40.0);
        let highlights = extract(&mut rgba, &coc, 32.0);
        let sum = |render: &Array3<f32>, columns: std::ops::Range<usize>| -> f32 {
            columns.map(|x| render[[20, x, 0]]).sum()
        };
        let mut open = open_render();
        splat(&mut open, &coc, &highlights, false, ROUND);
        for x in 22..40 {
            for y in 0..40 {
                coc[[y, x]] = 0.0;
            }
        }
        let mut sharp = open_render();
        splat(&mut sharp, &coc, &highlights, false, ROUND);
        assert!(sum(&sharp, 23..40) < 1e-3 && sum(&sharp, 14..22) > 0.0);
        for x in 22..40 {
            for y in 0..40 {
                coc[[y, x]] = -10.0;
            }
        }
        let mut blurred = open_render();
        splat(&mut blurred, &coc, &highlights, false, ROUND);
        assert!((sum(&blurred, 14..27) - sum(&open, 14..27)).abs() < 1e-4);
    }

    #[test]
    /// A background highlight behind a blurred foreground is dimmed by the front transmittance, not cut along its silhouette.
    fn a_blurred_foreground_dims_a_background_highlight() {
        let (mut rgba, mut coc) = frame(-6.0, 40.0);
        let highlights = extract(&mut rgba, &coc, 32.0);
        let mut open = open_render();
        splat(&mut open, &coc, &highlights, false, ROUND);
        let mut render = open_render();
        for y in 0..40 {
            for x in 22..40 {
                coc[[y, x]] = 10.0;
                render[[y, x, FRONT_TRANSMITTANCE]] = 0.25;
            }
        }
        splat(&mut render, &coc, &highlights, false, ROUND);
        let sum = |image: &Array3<f32>| -> f32 { (23..27).map(|x| image[[20, x, 0]]).sum() };
        assert!(sum(&open) > 0.0);
        assert!((sum(&render) - 0.25 * sum(&open)).abs() < 1e-4 * sum(&open));
    }
}
