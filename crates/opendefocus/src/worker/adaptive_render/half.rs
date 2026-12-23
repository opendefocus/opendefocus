//! Half-resolution path of the Fast quality: the frame is rendered at half size and upsampled, and the source detail
//! the half size lost is added back to pixels that are in focus and not under a blurred foreground.
use super::{
    SourceFrame,
    inputs::{aperture_levels, aperture_resolution, build_aperture, validated_max_radius},
    plan::FrameGeometry,
    region::{origin, window},
    render_planned, scatter,
};
use crate::datamodel::{
    IVector4, Settings, UVector2, Vector2,
    render::{FilterMode, Quality, RenderSpecs},
    settings_to_convolve_settings,
};
use crate::{
    error::Result,
    runners::{GATHER_OUTPUT_CHANNELS, Turn, WgpuRunner},
};
use ndarray::{Array2, Array3, ArrayViewMut2, ArrayViewMut3, Axis, s};
use std::sync::Arc;

/// Smallest side in pixels of the image that is worth rendering at half size. The whole image decides, not the buffer
/// of a stripe or tile, so that every stripe or tile of one image takes the same path: a tile under this size took
/// the full-size sampled gather while the whole frame took the half-size one, and differed by up to 0.65 near HDR dots.
const MIN_SIDE: i32 = 64;
/// CoC magnitude in pixels below which a pixel is considered in focus.
const FOCUS_BELOW: f32 = 0.5;
/// CoC magnitude in pixels above which the half-resolution result replaces the source.
const BLUR_ABOVE: f32 = 2.0;
/// Relative change of the half-resolution render below which a pixel keeps its source detail.
const CHANGE_BELOW: f32 = 0.03;
/// Relative change of the half-resolution render above which the render replaces the source.
const CHANGE_ABOVE: f32 = 0.2;
/// Number of image channels (RGBA) the composite blends.
const RGBA_CHANNELS: usize = 4;
/// Number of colour channels (RGB) that measure a pixel's brightness.
const COLOR_CHANNELS: usize = 3;
/// CoC radius in pixels at which half of the full-resolution detail is restored; see [`detail_kept`].
const DETAIL_HALF_RADIUS: f32 = 0.9;
/// Share of restored detail below which a pixel takes the render alone.
const MIN_DETAIL: f32 = 0.02;
/// Weight every source pixel adds to the half-size CoC average on top of its luma, so that dark blocks average evenly.
const COC_WEIGHT_FLOOR: f32 = 1.0e-3;
/// Channel of the half-size render that holds the front-layer transmittance of the sampled gather.
pub(super) const FRONT_TRANSMITTANCE: usize = 4;

/// Returns whether the frame should be rendered at half size: Fast quality, a large enough image, and some pixel that
/// is out of focus. The image is `settings.render.resolution`, or the frame buffer when the resolution is unset.
pub(super) fn applies(settings: &Settings, frame: &FrameGeometry, coc: &Array2<f32>) -> bool {
    let resolution = settings.render.resolution;
    let (width, height) = if resolution.x > 0 && resolution.y > 0 {
        (resolution.x as usize, resolution.y as usize)
    } else {
        let IVector4 { x, y, z, w } = frame.image;
        ((z - x) as usize, (w - y) as usize)
    };
    settings.render.get_quality() == Quality::Unified
        && width >= MIN_SIDE as usize
        && height >= MIN_SIDE as usize
        && coc.iter().any(|value| value.abs() > FOCUS_BELOW)
}

/// Returns `x` scaled to `0..=1` between the two edges, with a smooth ramp.
pub(super) fn smoothstep(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Returns the settings for a render at half size: the lens centre, resolution and blur size are halved.
fn half_settings(settings: &Settings) -> Settings {
    let mut half = settings.clone();
    half.defocus.proxy_scale = Some(settings.defocus.proxy_scale.unwrap_or(1.0) * 0.5);
    half.render.resolution = UVector2 {
        x: settings.render.resolution.x.div_ceil(2),
        y: settings.render.resolution.y.div_ceil(2),
    };
    half.render.center = Vector2 {
        x: settings.render.center.x * 0.5,
        y: settings.render.center.y * 0.5,
    };
    half
}

/// Returns `region` grown by one pixel on every side and clipped to `bounds`.
fn grow_by_one(region: &IVector4, bounds: &IVector4) -> IVector4 {
    IVector4 {
        x: (region.x - 1).max(bounds.x),
        y: (region.y - 1).max(bounds.y),
        z: (region.z + 1).min(bounds.z),
        w: (region.w + 1).min(bounds.w),
    }
}

/// Averages each 2x2 block of global pixels into one half-size pixel, spreading the rows over the available threads. Blocks that leave the frame repeat its edge pixels.
/// The CoC is averaged weighted by brightness and halved, as it is measured in pixels; see [`block_coc`].
fn downsample(
    source: &SourceFrame,
    full: &IVector4,
    half_full: &IVector4,
) -> (Array3<f32>, Array2<f32>) {
    let half_height = (half_full.w - half_full.y) as usize;
    let half_width = (half_full.z - half_full.x) as usize;
    let mut rgba = Array3::zeros((half_height, half_width, 4));
    let mut coc = Array2::zeros((half_height, half_width));
    let rows = half_height.div_ceil(crate::parallel::thread_count()).max(1);
    let chunks = rgba
        .axis_chunks_iter_mut(Axis(0), rows)
        .zip(coc.axis_chunks_iter_mut(Axis(0), rows));
    crate::parallel::run_all(
        chunks
            .enumerate()
            .map(|(index, (rgba_rows, coc_rows))| {
                move || downsample_rows(source, full, half_full, index * rows, rgba_rows, coc_rows)
            })
            .collect(),
    );
    (rgba, coc)
}

/// Returns the CoC of a 2x2 block of `(weight, coc)` pixels: the weighted average, so that a one-pixel highlight keeps
/// its own blur. On a silhouette between a foreground (positive) and a background (negative) CoC the side with more
/// weight is averaged alone: an average across the two passes through focus, and where the background was textured
/// its bright rows fell to focus and were drawn as sharp specks along the silhouette.
fn block_coc(block: &[(f32, f32); 4]) -> f32 {
    let side = |front: bool| {
        block
            .iter()
            .filter(|(_, coc)| (*coc > 0.0) == front)
            .fold((0.0, 0.0), |(weighted, weights), (weight, coc)| {
                (weighted + weight * coc, weights + weight)
            })
    };
    let (front, back) = (side(true), side(false));
    let silhouette =
        block.iter().any(|(_, coc)| *coc > 0.0) && block.iter().any(|(_, coc)| *coc < 0.0);
    let (weighted, weights) = if !silhouette {
        (front.0 + back.0, front.1 + back.1)
    } else if front.1 >= back.1 {
        front
    } else {
        back
    };
    weighted / weights
}

/// Fills the half-size rows starting at row `first` of `rgba` and `coc`; see [`downsample`].
fn downsample_rows(
    source: &SourceFrame,
    full: &IVector4,
    half_full: &IVector4,
    first: usize,
    mut rgba: ArrayViewMut3<'_, f32>,
    mut coc: ArrayViewMut2<'_, f32>,
) {
    let (height, width, _) = source.rgba.dim();
    let half_width = (half_full.z - half_full.x) as usize;
    let clamp = |value: i32, size: usize| value.clamp(0, size as i32 - 1) as usize;
    for row in 0..rgba.dim().0 {
        let top = 2 * (half_full.y + (first + row) as i32) - full.y;
        for x in 0..half_width {
            let left = 2 * (half_full.x + x as i32) - full.x;
            let mut block = [(0.0, 0.0); 4];
            for (pixel, (dy, dx)) in [(0, 0), (0, 1), (1, 0), (1, 1)].into_iter().enumerate() {
                let (sy, sx) = (clamp(top + dy, height), clamp(left + dx, width));
                for channel in 0..4 {
                    rgba[[row, x, channel]] += 0.25 * source.rgba[[sy, sx, channel]];
                }
                let weight = scatter::luma(&source.rgba, sy, sx).max(0.0) + COC_WEIGHT_FLOOR;
                block[pixel] = (weight, source.coc[[sy, sx]]);
            }
            coc[[row, x]] = 0.5 * block_coc(&block);
        }
    }
}

/// A bilinear tap along one axis: the two half-size indices and the weight of the second.
struct Tap {
    /// Index of the first neighbour.
    first: usize,
    /// Index of the second neighbour.
    second: usize,
    /// Weight of the second neighbour; the first gets the rest.
    weight: f32,
}

/// Returns the taps for global full-size coordinate `global` in a half-size axis that starts at `half_start` and has `size` pixels.
fn tap(global: i32, half_start: i32, size: usize) -> Tap {
    let position = global as f32 * 0.5 - 0.25 - half_start as f32;
    let floor = position.floor();
    let last = size as i32 - 1;
    Tap {
        first: (floor as i32).clamp(0, last) as usize,
        second: (floor as i32 + 1).clamp(0, last) as usize,
        weight: position - floor,
    }
}

/// Everything the composite of one pixel reads.
struct Inputs<'a> {
    /// Full-resolution source.
    source: &'a SourceFrame,
    /// Half-resolution source, the result of [`downsample`].
    half_source: &'a Array3<f32>,
    /// Half-resolution render: RGBA and the front-layer transmittance in channel [`FRONT_TRANSMITTANCE`].
    half_render: &'a Array3<f32>,
    /// [`blurriness`] of every half-resolution pixel.
    half_blur: &'a Array2<f32>,
    /// Region of the full-size frame in global coordinates.
    full: IVector4,
    /// Region of the half-size frame in global coordinates.
    half_full: IVector4,
}

/// Weight a half-size tap keeps when its blur differs completely from the pixel's, so that a pixel whose taps all
/// differ falls back to plain bilinear weights.
const BLUR_MISMATCH_WEIGHT: f32 = 1.0e-3;

/// The four half-size neighbours of a full-size pixel and their normalised weights.
struct Weights {
    /// Row and column of each neighbour.
    taps: [(usize, usize); 4],
    /// Weight of each neighbour; the weights sum to one.
    weights: [f32; 4],
}

/// Returns the bilinear weights of the four half-size neighbours, each scaled down by how much its blur
/// (see [`blurriness`]) differs from the pixel's `blur`. A sharp point or edge then does not spread into the blurred
/// pixels around it, and a focused pixel does not take colour from a blurred neighbour, which bilinear upsampling of
/// the half-size render would do.
fn joint_weights(half_blur: &Array2<f32>, (ty, tx): (&Tap, &Tap), blur: f32) -> Weights {
    let taps = [
        (ty.first, tx.first),
        (ty.first, tx.second),
        (ty.second, tx.first),
        (ty.second, tx.second),
    ];
    let bilinear = [
        (1.0 - ty.weight) * (1.0 - tx.weight),
        (1.0 - ty.weight) * tx.weight,
        ty.weight * (1.0 - tx.weight),
        ty.weight * tx.weight,
    ];
    let blurs = taps.map(|tap| half_blur[tap]);
    // Most pixels lie inside one surface, where the joint weights are the bilinear ones.
    if blurs.iter().all(|&tap| (tap - blur).abs() < f32::EPSILON) {
        return Weights {
            taps,
            weights: bilinear,
        };
    }
    let mut weights = [0.0; 4];
    for ((weight, bilinear), tap) in weights.iter_mut().zip(bilinear).zip(blurs) {
        *weight = bilinear * (1.0 - (tap - blur).abs()).max(BLUR_MISMATCH_WEIGHT);
    }
    let sum: f32 = weights.iter().sum();
    if sum > 0.0 {
        for weight in &mut weights {
            *weight /= sum;
        }
    } else {
        weights = bilinear;
    }
    Weights { taps, weights }
}

/// Returns the share of the full-resolution detail that a disc of CoC radius `coc` passes. The detail the half size
/// loses lies between a quarter and half a cycle per pixel, where a disc's frequency response falls to about 0.8 at
/// radius 0.5, 0.4 at 1, 0.12 at 2 and 0.05 at 3; this envelope, `1 / (1 + (radius / 0.9)^2.5)`, follows it. A ramp that ended at radius 2 kept
/// one-pixel stripes too sharp near focus and then cut them off.
fn detail_kept(coc: f32) -> f32 {
    let ratio = coc.abs() / DETAIL_HALF_RADIUS;
    // ratio^2.5, without a per-pixel `powf`.
    1.0 / (1.0 + ratio * ratio * ratio.sqrt())
}

/// Returns how blurred a pixel with CoC `coc` (in full-size pixels) is, from zero in focus to one when blurred.
fn blurriness(coc: f32) -> f32 {
    smoothstep(FOCUS_BELOW, BLUR_ABOVE, coc.abs())
}

/// Weighted sample of `channel` of a half-size array.
fn sample(array: &Array3<f32>, weights: &Weights, channel: usize) -> f32 {
    weights
        .taps
        .iter()
        .zip(weights.weights)
        .map(|(&(y, x), weight)| array[[y, x, channel]] * weight)
        .sum()
}

/// Blends the upsampled half-size render with the full-resolution source for one pixel by adding the source detail
/// the half size lost, `source - half source`, to the render with the part of the source the render keeps.
///
/// That part is the detail a disc of the pixel's CoC passes ([`detail_kept`]), zero for one the render changed (the change is measured against the 2x2
/// averaged source), and at most the front-layer transmittance: a blurred foreground covers the source, and over a
/// textured surface its colour can match the 2x2 average, so the change alone would let the full-resolution detail
/// through it. A focused pixel under nothing that the render did not change keeps its source.
fn blend_pixel(inputs: &Inputs<'_>, (gx, gy): (i32, i32), out: &mut [f32]) {
    let (half_height, half_width, _) = inputs.half_render.dim();
    let taps = (
        &tap(gy, inputs.half_full.y, half_height),
        &tap(gx, inputs.half_full.x, half_width),
    );
    let (y, x) = ((gy - inputs.full.y) as usize, (gx - inputs.full.x) as usize);
    let blur = blurriness(inputs.source.coc[[y, x]]);
    let weights = joint_weights(inputs.half_blur, taps, blur);
    let mut render = [0.0; RGBA_CHANNELS];
    for (channel, value) in render.iter_mut().enumerate() {
        *value = sample(inputs.half_render, &weights, channel);
    }
    out[..RGBA_CHANNELS].copy_from_slice(&render);
    let transmittance = sample(inputs.half_render, &weights, FRONT_TRANSMITTANCE).clamp(0.0, 1.0);
    out[FRONT_TRANSMITTANCE] = transmittance;
    let detail = detail_kept(inputs.source.coc[[y, x]]);
    // Blurred pixels, most of a defocused frame, take the render without the detail terms.
    if detail < MIN_DETAIL {
        return;
    }
    let covered = 1.0 - transmittance;
    let mut half_source = [0.0; RGBA_CHANNELS];
    let mut change = 0.0_f32;
    let mut brightness = 0.0_f32;
    for channel in 0..RGBA_CHANNELS {
        half_source[channel] = sample(inputs.half_source, &weights, channel);
        change = change.max((render[channel] - half_source[channel]).abs());
        if channel < COLOR_CHANNELS {
            brightness = brightness.max(half_source[channel].abs());
        }
    }
    let by_change = smoothstep(CHANGE_BELOW, CHANGE_ABOVE, change / (0.02 + brightness));
    let kept = detail.min(1.0 - by_change.max(covered));
    for (channel, value) in out.iter_mut().enumerate().take(RGBA_CHANNELS) {
        *value += kept * (inputs.source.rgba[[y, x, channel]] - half_source[channel]);
    }
    // Detail added to a render that lies elsewhere in its range overshoots beside a transparent edge.
    out[scatter::ALPHA] = out[scatter::ALPHA].clamp(0.0, 1.0);
}

/// Blends the rows of `requested` from row `first_row` on into the RGBA channels of `chunk` and their front-layer
/// transmittance into `transmittance`; see [`composite_into`].
fn blend_rows(
    inputs: &Inputs<'_>,
    requested: &IVector4,
    first_row: usize,
    mut chunk: ArrayViewMut3<'_, f32>,
    mut transmittance: ArrayViewMut2<'_, f32>,
) {
    let (rows, width, channels) = chunk.dim();
    let channels = channels.min(RGBA_CHANNELS);
    for local_y in 0..rows {
        let gy = requested.y + (first_row + local_y) as i32;
        for local_x in 0..width {
            let mut pixel = [0.0; GATHER_OUTPUT_CHANNELS];
            blend_pixel(inputs, (requested.x + local_x as i32, gy), &mut pixel);
            for (channel, value) in pixel.into_iter().take(channels).enumerate() {
                chunk[[local_y, local_x, channel]] = value;
            }
            transmittance[[local_y, local_x]] = pixel[FRONT_TRANSMITTANCE];
        }
    }
}

/// Blends every pixel of `requested` into the RGBA channels of `output`, which covers exactly that region, spreading
/// the rows over the available threads. Returns the front-layer transmittance of each pixel, which the highlight
/// splat dims by. Writing straight into the output saved a frame-sized buffer and its copy (2.4 ms at 1080p).
fn composite_into(
    inputs: &Inputs<'_>,
    requested: &IVector4,
    mut output: ArrayViewMut3<'_, f32>,
) -> Array2<f32> {
    let (height, width, _) = output.dim();
    let mut transmittance = Array2::zeros((height, width));
    let rows = height.div_ceil(crate::parallel::thread_count()).max(1);
    crate::parallel::run_all(
        output
            .axis_chunks_iter_mut(Axis(0), rows)
            .zip(transmittance.axis_chunks_iter_mut(Axis(0), rows))
            .enumerate()
            .map(|(index, (chunk, transmittance))| {
                move || blend_rows(inputs, requested, index * rows, chunk, transmittance)
            })
            .collect(),
    );
    transmittance
}

/// Renders the frame at half size through the shared pipeline, upsamples the result and writes the requested region into
/// `image`. The render submits its GPU stages on `turn`.
///
/// # Errors
/// Returns an error when the half-size render fails.
pub(super) async fn render_half(
    runner: &WgpuRunner,
    settings: &Settings,
    frame: FrameGeometry,
    image: &mut ArrayViewMut3<'_, f32>,
    source: &SourceFrame,
    filter: Option<Array3<f32>>,
    max_block_pixels: usize,
    turn: Turn,
) -> Result<()> {
    let specs = RenderSpecs {
        full_region: frame.full,
        render_region: frame.requested,
    }
    .scale(0.5);
    let half_full = specs.full_region;
    let half_requested = grow_by_one(&specs.render_region, &half_full);
    let (half_rgba, half_coc) = downsample(source, &frame.full, &half_full);
    let half_dim = half_rgba.dim();
    let mut half_frame = FrameGeometry::new(
        &RenderSpecs {
            full_region: half_full,
            render_region: half_requested,
        },
        half_dim,
    )?;
    // The half render keeps the gather's transmittance channel for the composite.
    half_frame.channels = GATHER_OUTPUT_CHANNELS;
    let half_settings = half_settings(settings);
    let mut half_render = Array3::zeros((half_dim.0, half_dim.1, GATHER_OUTPUT_CHANNELS));
    // A generated aperture does not depend on the size, so the scatter shares the half-size gather's cached one. A
    // filter image is scaled to the padding, which is half as large there and softened its texture.
    let aperture = if settings.render.filter.mode() == FilterMode::Image {
        Some(Arc::new(aperture_levels(filter.clone(), settings)?))
    } else {
        build_aperture(runner, filter.clone(), &half_settings)?
    };
    let convolve = settings_to_convolve_settings(
        settings,
        &RenderSpecs {
            full_region: frame.full,
            render_region: frame.requested,
        },
        aperture_resolution(aperture.as_deref(), &half_settings),
        0,
    );
    let lens = scatter::Lens::new(convolve, aperture.as_deref().map(scatter::Aperture::new));
    let mut gather_rgba = half_rgba.clone();
    let highlights = scatter::extract(
        &mut gather_rgba,
        &half_coc,
        validated_max_radius(&half_settings)?,
    );
    render_planned(
        runner,
        &half_settings,
        half_frame,
        &mut half_render.view_mut(),
        SourceFrame {
            rgba: gather_rgba,
            coc: half_coc.clone(),
        },
        filter,
        max_block_pixels,
        turn,
    )
    .await?;
    let (rows, columns) = window(&frame.requested, origin(&frame.full));
    let (image_rows, image_columns) = window(&frame.requested, origin(&frame.image));
    let mut target = image.slice_mut(s![image_rows, image_columns, ..frame.channels]);
    let transmittance = composite_into(
        &Inputs {
            source,
            half_source: &half_rgba,
            half_render: &half_render,
            half_blur: &half_coc.mapv(|coc| blurriness(2.0 * coc)),
            full: frame.full,
            half_full,
        },
        &frame.requested,
        target.view_mut(),
    );
    // Highlights are found at half size but drawn at full size, so their discs keep sharp edges.
    let offset = [
        i64::from(2 * half_full.y - frame.full.y),
        i64::from(2 * half_full.x - frame.full.x),
    ];
    scatter::splat(
        target,
        &transmittance.view(),
        &scatter::Canvas {
            coc: &source.coc,
            origin: [rows.start, columns.start],
            unit: 2.0,
            eclipsed: settings.non_uniform.eclipsed_bokeh,
            scale: scatter::pixel_aspect_scale(settings.defocus.circle_of_confusion.pixel_aspect),
            lens: lens.as_ref(),
            phase: crate::runners::disc_shift(Some(&convolve)).to_array(),
        },
        &scatter::at_full_size(highlights, source, offset, validated_max_radius(settings)?),
    );
    Ok(())
}

#[cfg(test)]
/// Tests for the half-resolution helpers and for the Fast render that uses them.
mod tests {
    use super::*;
    use crate::{OpenDefocusRenderer, datamodel::defocus::DefocusMode};

    /// Builds a region from its corners.
    fn region(x: i32, y: i32, z: i32, w: i32) -> IVector4 {
        IVector4 { x, y, z, w }
    }

    /// Builds a source whose colour and CoC are constant.
    fn flat_source(height: usize, width: usize, color: f32, coc: f32) -> SourceFrame {
        SourceFrame {
            rgba: Array3::from_elem((height, width, 4), color),
            coc: Array2::from_elem((height, width), coc),
        }
    }

    #[test]
    /// Verifies the ramp is zero below, one above and smooth between its edges.
    fn smoothstep_ramps_between_its_edges() {
        assert_eq!(smoothstep(1.0, 3.0, 0.0), 0.0);
        assert_eq!(smoothstep(1.0, 3.0, 4.0), 1.0);
        assert_eq!(smoothstep(1.0, 3.0, 2.0), 0.5);
    }

    #[test]
    /// Verifies blocks are averaged on the global 2x2 grid, edges repeat, and the CoC is halved.
    fn downsample_averages_global_blocks_and_halves_the_coc() {
        let mut source = flat_source(4, 4, 0.0, 8.0);
        source.rgba[[1, 1, 0]] = 4.0;
        // The frame starts at global (1, 1), so the first half pixel covers global (0..2) and repeats the frame edge.
        let (rgba, coc) = downsample(&source, &region(1, 1, 5, 5), &region(0, 0, 3, 3));
        assert_eq!(rgba.dim(), (3, 3, 4));
        assert_eq!(rgba[[0, 0, 0]], 0.0, "edge repeats pixel (0, 0)");
        assert_eq!(rgba[[1, 0, 0]], 0.0, "block covers global 2..4 in x and y");
        assert_eq!(
            rgba[[1, 1, 0]],
            1.0,
            "block holds source (1, 1) once, and (0, 0), (0, 1), (1, 0)"
        );
        assert_eq!(coc, Array2::from_elem((3, 3), 4.0));
    }

    #[test]
    /// Verifies a bright pixel keeps its own CoC in its half-size block, so a point split by the grid blurs as itself.
    fn downsample_weights_the_coc_by_brightness() {
        let mut source = flat_source(2, 2, 0.001, 8.0);
        source.rgba[[0, 0, 1]] = 40.0;
        source.coc[[0, 0]] = 0.0;
        let (_, coc) = downsample(&source, &region(0, 0, 2, 2), &region(0, 0, 1, 1));
        assert!(coc[[0, 0]].abs() < 0.01, "{}", coc[[0, 0]]);
        let (_, even) = downsample(
            &flat_source(2, 2, 0.5, 8.0),
            &region(0, 0, 2, 2),
            &region(0, 0, 1, 1),
        );
        assert!((even[[0, 0]] - 4.0).abs() < 1e-5);
    }

    /// Blends every pixel of `requested` into a new RGBA array; see [`composite_into`].
    fn composite(inputs: &Inputs<'_>, requested: &IVector4) -> Array3<f32> {
        let height = (requested.w - requested.y) as usize;
        let width = (requested.z - requested.x) as usize;
        let mut output = Array3::zeros((height, width, RGBA_CHANNELS));
        composite_into(inputs, requested, output.view_mut());
        output
    }

    #[test]
    /// A block on a foreground silhouette takes the CoC of its brighter side, never one between the two.
    fn downsample_gives_a_silhouette_block_the_coc_of_its_brighter_side() {
        let mut source = flat_source(2, 2, 0.1, 24.0);
        for x in 0..2 {
            source.coc[[x, 1]] = -12.0;
            source.rgba[[x, 1, 1]] = 0.3;
        }
        let (_, coc) = downsample(&source, &region(0, 0, 2, 2), &region(0, 0, 1, 1));
        assert!((coc[[0, 0]] + 6.0).abs() < 1e-5, "{}", coc[[0, 0]]);
    }

    /// Returns a half-size render of `rgba` with every pixel's front-layer transmittance set to `transmittance`.
    fn with_transmittance(rgba: &Array3<f32>, transmittance: f32) -> Array3<f32> {
        let (height, width, _) = rgba.dim();
        Array3::from_shape_fn(
            (height, width, GATHER_OUTPUT_CHANNELS),
            |(y, x, channel)| {
                if channel == FRONT_TRANSMITTANCE {
                    transmittance
                } else {
                    rgba[[y, x, channel]]
                }
            },
        )
    }

    #[test]
    /// Verifies the restored detail follows a disc's response: whole in focus, about 0.4 at radius 1, faint by radius 3.
    fn detail_fades_like_a_disc_response() {
        assert_eq!(detail_kept(0.0), 1.0);
        assert!(
            (detail_kept(1.0) - 0.43).abs() < 0.02,
            "{}",
            detail_kept(1.0)
        );
        assert!(detail_kept(-3.0) < 0.06);
        assert!(detail_kept(5.0) < MIN_DETAIL);
    }

    #[test]
    /// Verifies a focused pixel that the render shows unchanged keeps its full-resolution source, detail included.
    fn unchanged_focused_pixels_keep_the_source() {
        let mut source = flat_source(8, 8, 0.25, 0.0);
        source.rgba[[3, 3, 0]] = 0.9;
        let (half_source, _) = downsample(&source, &region(0, 0, 8, 8), &region(0, 0, 4, 4));
        let blended = composite(
            &Inputs {
                source: &source,
                half_source: &half_source,
                half_render: &with_transmittance(&half_source, 1.0),
                half_blur: &Array2::zeros((4, 4)),
                full: region(0, 0, 8, 8),
                half_full: region(0, 0, 4, 4),
            },
            &region(0, 0, 8, 8),
        );
        for (blended, source) in blended
            .slice(s![.., .., ..RGBA_CHANNELS])
            .iter()
            .zip(source.rgba.iter())
        {
            assert!((blended - source).abs() < 1e-6, "{blended} != {source}");
        }
    }

    #[test]
    /// Verifies a blurred pixel takes the upsampled half-resolution render.
    fn blurred_pixels_take_the_render() {
        let source = flat_source(8, 8, 0.25, 10.0);
        let half_source = Array3::from_elem((4, 4, 4), 0.25);
        let blended = composite(
            &Inputs {
                source: &source,
                half_source: &half_source,
                half_render: &with_transmittance(&Array3::from_elem((4, 4, 4), 0.75), 0.0),
                half_blur: &Array2::ones((4, 4)),
                full: region(0, 0, 8, 8),
                half_full: region(0, 0, 4, 4),
            },
            &region(2, 2, 6, 6),
        );
        assert!(
            blended
                .slice(s![.., .., ..RGBA_CHANNELS])
                .iter()
                .all(|value| (value - 0.75).abs() < 1e-6)
        );
    }

    #[test]
    /// A focused pixel under an opaque blurred foreground takes the render, even where the render equals the 2x2
    /// average of the source and so looks unchanged: the full-resolution detail must not show through the foreground.
    fn focused_pixels_under_a_foreground_take_the_render() {
        let source = SourceFrame {
            rgba: Array3::from_shape_fn((8, 8, 4), |(y, _, _)| if y % 2 == 0 { 0.6 } else { 0.2 }),
            coc: Array2::zeros((8, 8)),
        };
        let (half_source, _) = downsample(&source, &region(0, 0, 8, 8), &region(0, 0, 4, 4));
        let blended = composite(
            &Inputs {
                source: &source,
                half_source: &half_source,
                half_render: &with_transmittance(&half_source, 0.0),
                half_blur: &Array2::zeros((4, 4)),
                full: region(0, 0, 8, 8),
                half_full: region(0, 0, 4, 4),
            },
            &region(0, 0, 8, 8),
        );
        assert!(
            blended
                .slice(s![.., .., ..RGBA_CHANNELS])
                .iter()
                .all(|value| (value - 0.4).abs() < 1e-6)
        );
    }

    #[test]
    /// A sharp half-size pixel does not spread into the blurred pixels next to it, and a focused pixel does not take
    /// colour from its blurred neighbours.
    fn upsampling_keeps_sharp_and_blurred_pixels_apart() {
        let mut half_render = with_transmittance(&Array3::from_elem((4, 4, 4), 0.1), 1.0);
        let mut half_blur = Array2::ones((4, 4));
        half_render[[1, 1, 0]] = 5.0;
        half_blur[[1, 1]] = 0.0;
        let mut source = flat_source(8, 8, 0.1, 10.0);
        source.rgba[[2, 2, 0]] = 5.0;
        source.coc[[2, 2]] = 0.0;
        let blended = composite(
            &Inputs {
                source: &source,
                half_source: &half_render.slice(s![.., .., ..4]).to_owned(),
                half_render: &half_render,
                half_blur: &half_blur,
                full: region(0, 0, 8, 8),
                half_full: region(0, 0, 4, 4),
            },
            &region(0, 0, 8, 8),
        );
        assert!(
            (blended[[2, 2, 0]] - 5.0).abs() < 0.01,
            "{}",
            blended[[2, 2, 0]]
        );
        for (y, x) in [(1, 2), (2, 1), (3, 3), (4, 2)] {
            assert!(
                blended[[y, x, 0]] < 0.11,
                "({x},{y}) {}",
                blended[[y, x, 0]]
            );
        }
    }

    /// Renders `source` with 2D defocus of `size` pixels at `quality`, in full or as the stripe `rows` of the frame.
    async fn render(
        source: &Array3<f32>,
        quality: Quality,
        rows: Option<(i32, i32)>,
    ) -> Array3<f32> {
        let (height, width, _) = source.dim();
        let mut settings = Settings::default();
        settings.render.resolution = UVector2 {
            x: width as u32,
            y: height as u32,
        };
        settings.render.gui = true;
        settings.render.set_quality(quality);
        settings.defocus.set_defocus_mode(DefocusMode::Twod);
        settings.defocus.circle_of_confusion.size = 10.0;
        let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
        let mut image = source.clone();
        let full = region(0, 0, width as i32, height as i32);
        match rows {
            None => renderer
                .render(settings, image.view_mut(), None, None)
                .await
                .unwrap(),
            Some((top, bottom)) => renderer
                .render_stripe(
                    RenderSpecs {
                        full_region: full,
                        render_region: region(0, top, width as i32, bottom),
                    },
                    settings,
                    image.view_mut(),
                    None,
                    None,
                )
                .await
                .unwrap(),
        }
        image
    }

    #[tokio::test]
    #[ignore = "requires a hardware GPU"]
    /// Verifies Fast stays close to Accurate, and that stripes join to the full Fast frame.
    async fn fast_renders_close_to_accurate_and_stripes_join() {
        let source = Array3::from_shape_fn((128, 192, 4), |(y, x, channel)| {
            if channel == 3 {
                1.0
            } else if (x / 24 + y / 24) % 2 == 0 {
                0.9 - 0.2 * channel as f32
            } else {
                0.05
            }
        });
        let fast = render(&source, Quality::Unified, None).await;
        let accurate = render(&source, Quality::Accurate, None).await;
        let mean = (&fast - &accurate).mapv(f32::abs).mean().unwrap();
        assert!(mean < 0.02, "Fast drifts from Accurate by {mean}");
        let stripe = render(&source, Quality::Unified, Some((32, 96))).await;
        for y in 32..96 {
            for x in 0..192 {
                for channel in 0..4 {
                    assert_eq!(stripe[[y, x, channel]], fast[[y, x, channel]], "({x},{y})");
                }
            }
        }
    }
}
