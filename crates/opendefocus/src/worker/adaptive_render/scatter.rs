//! Highlight scatter of the half-resolution Fast path: small, much brighter than their surroundings pixels are drawn as exact bokeh discs, because a sampled gather only hits them with a few samples and shows spiral ribs.
/// Handover of crowded highlights to the gather.
mod crowd;
/// Blurred foreground that cuts into the discs of background highlights.
mod eclipse;

use super::SourceFrame;
use crate::coma;
use crate::convolve_settings::{ASTIGMATIC_WARP, ConvolveSettings, GlobalFlags, NonUniformFlags};
use crate::error::Result;
use crate::renders::resize::MipmapBuffer;
use crate::runners::{Disc, DiscScene, WgpuRunner};
use eclipse::Foreground;
use glam::Vec2;
use ndarray::{Array2, Array3, ArrayView2, ArrayViewMut3};

/// Index of the alpha channel.
pub(super) const ALPHA: usize = 3;
/// Smallest radius in pixels that a disc is weighed with; one below half a pixel fills its own pixel only.
const MIN_DISC_RADIUS: f32 = 1.0e-2;
/// Smallest share of the radius that astigmatism leaves the disc along its squeezed axis, which bounds the reach.
const MIN_ASTIGMATIC_SQUEEZE: f32 = 0.25;
/// Smallest disc radius in half-size pixels that is scattered; smaller discs are gathered well.
const MIN_RADIUS: f32 = 2.0;
/// Luma difference to the neighbour average at which scattering starts, and the one at which a pixel is scattered entirely.
const START_DIFF: f32 = 1.0;
/// The same for a light wider than a pixel. Its discs add up, so the squares of the samples show for a dimmer one too.
const START_LIGHT_DIFF: f32 = 0.2;
/// Share of a pixel's luma that two pixels beside it have when all are part of one light wider than a pixel.
const SAME_LIGHT: f32 = 0.5;
/// One scattered highlight.
#[derive(Clone, Default)]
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
    /// Whether it is part of a light of several pixels, whose discs overlap so much that one per 2x2 block is enough.
    wide: bool,
    /// Rows and columns from the middle of the pixel to the middle of the disc, less than one.
    shift: [f32; 2],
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

/// Largest CoC difference in pixels within a 2x2 block of a light that draws one disc.
const SAME_DEPTH: f32 = 0.5;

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
            if let Some(disc) = light_disc(&highlight, source, pixels, shares, max_radius) {
                return vec![disc];
            }
            pixels
                .into_iter()
                .zip(shares)
                .filter(|&(_, share)| share > 0.0)
                .map(|((y, x), share)| {
                    let coc = source.coc[[y, x]];
                    Highlight {
                        y,
                        x,
                        radius: coc.abs().min(max_radius),
                        coc,
                        rgba: highlight.rgba.map(|value| 4.0 * value * share),
                        ..Highlight::default()
                    }
                })
                .collect()
        })
        .collect()
}

/// Returns the one disc that stands for a 2x2 block of a light of several pixels: at the middle of its brightness, with
/// the mean CoC, where `shares` are those of the `pixels` in the brightness. `None` for a point, or when the pixels lie
/// at different depths.
fn light_disc(
    highlight: &Highlight,
    source: &SourceFrame,
    pixels: [(usize, usize); 4],
    shares: [f32; 4],
    max_radius: f32,
) -> Option<Highlight> {
    let cocs = pixels.map(|pixel| source.coc[pixel]);
    let near = cocs.into_iter().fold(f32::MIN, f32::max);
    let far = cocs.into_iter().fold(f32::MAX, f32::min);
    if !highlight.wide || near - far > SAME_DEPTH {
        return None;
    }
    let mean = |values: [f32; 4]| values.iter().zip(shares).map(|(v, share)| v * share).sum();
    let coc: f32 = mean(cocs);
    let (y, x) = pixels[0];
    Some(Highlight {
        y,
        x,
        shift: [
            mean(pixels.map(|pixel| (pixel.0 - y) as f32)),
            mean(pixels.map(|pixel| (pixel.1 - x) as f32)),
        ],
        radius: coc.abs().min(max_radius),
        coc,
        rgba: highlight.rgba.map(|value| 4.0 * value),
        wide: true,
    })
}

/// Distances in half-size pixels at which the surroundings of a light wider than a pixel are looked up.
const LIGHT_REACHES: [usize; 3] = [2, 4, 8];
/// Smallest disc radius, in widths of the light, for which the light is drawn as discs.
const MIN_DISC_WIDTHS: f32 = 3.0;

/// Returns the luma around the light that pixel `(y, x)` of `rgba` belongs to: the brightest of two opposite pixels on
/// the darkest axis, at the distance where that is darkest. A pixel of a large bright area has such a pixel on one side
/// at most, and gets a luma like its own. So does a pixel that stands out only because what lies around it is more
/// transparent: only the colour of a highlight becomes a disc, and its alpha would no longer match.
fn around_light(rgba: &Array3<f32>, radius: f32, y: usize, x: usize) -> f32 {
    let (height, width, _) = rgba.dim();
    let (here, alpha) = (luma(rgba, y, x), rgba[[y, x, ALPHA]]);
    let behind = |row: usize, column: usize| {
        let missing = (1.0 - rgba[[row, column, ALPHA]] / alpha.max(f32::MIN_POSITIVE)).max(0.0);
        luma(rgba, row, column) + here * missing * f32::from(alpha > 0.0)
    };
    LIGHT_REACHES
        .into_iter()
        .take_while(|&reach| MIN_DISC_WIDTHS * reach as f32 <= radius)
        .filter(|&reach| y >= reach && x >= reach && y + reach < height && x + reach < width)
        .map(|reach| {
            let across = behind(y, x - reach).max(behind(y, x + reach));
            let along = behind(y - reach, x).max(behind(y + reach, x));
            across.min(along)
        })
        .fold(f32::INFINITY, f32::min)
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
    let beside = [(y - 1, x), (y + 1, x), (y, x - 1), (y, x + 1)].map(|(y, x)| luma(rgba, y, x));
    let around = darkest_pair_mean(beside[0], beside[1], beside[2], beside[3]);
    let point = ((here - around) / START_DIFF - 1.0).clamp(0.0, 1.0);
    let light =
        ((here - around_light(rgba, radius, y, x)) / START_LIGHT_DIFF - 1.0).clamp(0.0, 1.0);
    // The pixels of a bright lamp differ by more than a point does from its surroundings, and still are one light.
    let alike = beside
        .iter()
        .filter(|&&luma| luma > SAME_LIGHT * here)
        .count();
    let share = point.max(light);
    if share <= 0.0 {
        return None;
    }
    Some(Highlight {
        y,
        x,
        radius,
        coc: coc[[y, x]],
        wide: light > point || (light > 0.0 && alike > 1),
        shift: [0.0; 2],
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

/// The frame [`splat`] draws highlights into and how.
pub(super) struct Canvas<'a> {
    /// Signed CoC of the whole frame in the splat's pixels, positive in the foreground.
    pub(super) coc: &'a Array2<f32>,
    /// Row and column of the frame at which the splatted render starts; the render may cover part of the frame.
    pub(super) origin: [usize; 2],
    /// Size of one pixel of the sampled gather in the splat's pixels. The CoC thresholds of the occlusion follow the
    /// gather and are given in its pixels.
    pub(super) unit: f32,
    /// The gather's uniform for the full-size frame, whose filter resolution must be that of `aperture`.
    pub(super) lens: &'a ConvolveSettings,
    /// Aperture image, `None` for a disc.
    pub(super) aperture: Option<&'a MipmapBuffer>,
}

/// Adds every highlight to `render`, the part of the frame from `canvas.origin` on, as the disc that the gather gives
/// its source, whose total weight over the frame is one, so that every stripe of a frame draws the same disc. A disc is
/// hidden where a nearer surface covers it and dimmed by `transmittance`, the front-layer transmittance of each pixel of
/// `render`.
///
/// # Errors
/// Returns an error when the frame does not fit a texture, the render is cancelled or GPU work fails.
pub(super) async fn splat(
    runner: &WgpuRunner,
    render: &mut ArrayViewMut3<'_, f32>,
    transmittance: &ArrayView2<'_, f32>,
    canvas: &Canvas<'_>,
    highlights: &[Highlight],
) -> Result<()> {
    if highlights.is_empty() {
        return Ok(());
    }
    let eclipsed =
        GlobalFlags::from_bits_retain(canvas.lens.flags).contains(GlobalFlags::ECLIPSED_BOKEH);
    let corner = [
        canvas.lens.full_region.x + canvas.origin[1] as i32,
        canvas.lens.full_region.y + canvas.origin[0] as i32,
    ];
    let cut = runner
        .fronts()
        .map(|fronts| fronts.without_cover(transmittance, corner));
    let transmittance = cut.as_ref().map_or(*transmittance, |cut| cut.view());
    let front = eclipsed.then(|| Foreground::new(canvas.coc, canvas.unit));
    let discs: Vec<Disc> = highlights
        .iter()
        .map(|highlight| disc(highlight, canvas, front.as_ref()))
        .collect();
    let scene = DiscScene {
        coc: canvas.coc,
        origin: canvas.origin,
        unit: canvas.unit,
        lens: canvas.lens,
        aperture: canvas.aperture,
        near_map: front.as_ref().map(Foreground::near_map),
    };
    runner
        .draw_discs(render, &transmittance, &scene, &discs)
        .await
}

/// Returns the disc of `highlight` for the GPU, with the smallest and largest CoC of the foreground `front` that can
/// cut it.
fn disc(highlight: &Highlight, canvas: &Canvas<'_>, front: Option<&Foreground<'_>>) -> Disc {
    let (y, x) = (highlight.y, highlight.x);
    let [red, green, blue, _] = highlight.rgba;
    Disc {
        source: [x as f32 + highlight.shift[1], y as f32 + highlight.shift[0]],
        // The lens divides offsets by the radius.
        radius: highlight
            .radius
            .max(MIN_DISC_RADIUS)
            .copysign(highlight.coc),
        coc: highlight.coc,
        light: [red, green, blue],
        reach: reach(canvas.lens, highlight),
        front: front
            .filter(|_| highlight.coc < 0.0)
            .and_then(|front| front.range(y, x, highlight.radius))
            .unwrap_or_default(),
        padding: [0.0; 2],
    }
}

/// Returns how many pixels the disc of `highlight` reaches from its source: coma draws it out, astigmatism squeezes it
/// along one axis, which stretches the other, and the inverse-foreground bokeh shape shifts it.
fn reach(lens: &ConvolveSettings, highlight: &Highlight) -> f32 {
    let real = lens.full_region.truncate().truncate().as_vec2()
        + Vec2::new(highlight.x as f32, highlight.y as f32);
    let radius = highlight.radius.max(0.5);
    let shift = crate::runners::disc_shift(Some(lens)).length() * radius;
    let stretch = coma::reach(lens.coma_vector(real).length()) * astigmatic_reach(lens, real);
    (radius * stretch + shift).ceil() + 2.0
}

/// Returns how many times its radius a disc of a source at the frame position `real` (x, y) can reach under the
/// astigmatism of `lens`.
fn astigmatic_reach(lens: &ConvolveSettings, real: Vec2) -> f32 {
    let on = GlobalFlags::from_bits_retain(lens.flags).contains(GlobalFlags::USE_NON_UNIFORM)
        && NonUniformFlags::from_bits_retain(lens.non_uniform_flags)
            .contains(NonUniformFlags::ASTIGMATISM_ENABLED);
    if !on {
        return 1.0;
    }
    let screen = ((real - lens.center) / lens.screen_normalizer()).abs();
    let strength = screen.max_element().powf(1.0 / lens.astigmatism_gamma);
    astigmatic_stretch(lens.astigmatism_amount, strength)
}

/// Returns how many times its radius a disc can reach under astigmatism of `amount` at the screen position `strength`,
/// zero at the lens centre and one at the frame edge.
pub(super) fn astigmatic_stretch(amount: f32, strength: f32) -> f32 {
    1.0 / (1.0 - ASTIGMATIC_WARP * amount.abs() * strength).max(MIN_ASTIGMATIC_SQUEEZE)
}

#[cfg(test)]
/// Hardware tests for the discs.
mod disc_tests;
#[cfg(test)]
/// Hardware test of lights of several pixels in both qualities.
mod light_tests;
#[cfg(test)]
/// Tests for the search for highlights.
mod tests;
