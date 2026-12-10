//! Tests for highlight extraction and the disc splat.
use super::*;
use crate::worker::adaptive_render::half::FRONT_TRANSMITTANCE;

/// Scale of square pixels: the disc stays round.
const ROUND: [f32; 2] = [1.0, 1.0];

/// A canvas over the whole of `coc` in gather pixels.
fn canvas(coc: &Array2<f32>, eclipsed: bool, scale: [f32; 2]) -> Canvas<'_> {
    Canvas {
        coc,
        origin: [0, 0],
        unit: 1.0,
        eclipsed,
        scale,
        lens: None,
        phase: [0.0; 2],
    }
}

/// Returns the centre (row, column) of the colour drawn into `render`.
fn centroid(render: &Array3<f32>) -> [f32; 2] {
    let (mut sum, mut row, mut column) = (0.0, 0.0, 0.0);
    for ((y, x, channel), value) in render.indexed_iter() {
        if channel == 0 {
            sum += value;
            row += y as f32 * value;
            column += x as f32 * value;
        }
    }
    [row / sum, column / sum]
}

/// Splats `highlights` into the RGBA channels of `render`, dimmed by the transmittance in its last channel.
fn splat_into(render: &mut Array3<f32>, canvas: &Canvas<'_>, highlights: &[Highlight]) {
    let transmittance = render.index_axis(Axis(2), FRONT_TRANSMITTANCE).to_owned();
    splat(
        render.slice_mut(ndarray::s![.., .., ..FRONT_TRANSMITTANCE]),
        &transmittance.view(),
        canvas,
        highlights,
    );
}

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

/// Sums the colour values of the array: highlights move colour only, alpha stays with the gather, and the
/// transmittance is no energy.
fn total(array: &Array3<f32>) -> f32 {
    array
        .indexed_iter()
        .filter(|((_, _, channel), _)| *channel < ALPHA)
        .map(|(_, value)| value)
        .sum()
}

#[test]
/// Each pixel of a highlight's 2x2 block draws its own disc with its own CoC and its share of the energy by
/// brightness, so a highlight across a depth step keeps both blurs.
fn full_size_discs_follow_each_pixel() {
    let mut rgba = Array3::<f32>::zeros((4, 4, 4));
    rgba.slice_mut(ndarray::s![0, 0, ..]).fill(3.0);
    rgba.slice_mut(ndarray::s![0, 1, ..]).fill(1.0);
    let coc = Array2::from_shape_fn((4, 4), |(_, x)| if x == 0 { 4.0 } else { -10.0 });
    let source = SourceFrame { rgba, coc };
    let half = Highlight {
        y: 0,
        x: 0,
        radius: 4.0,
        coc: 4.0,
        rgba: [1.0; 4],
    };
    let full = at_full_size(vec![half], &source, [0, 0], 30.0);
    let discs: Vec<_> = full
        .iter()
        .map(|h| (h.y, h.x, h.coc, h.radius, h.rgba[0]))
        .collect();
    assert_eq!(discs, vec![(0, 0, 4.0, 4.0, 3.0), (0, 1, -10.0, 10.0, 1.0)]);
}

#[test]
/// A bright pixel is moved entirely onto a disc and the energy is kept.
fn highlight_becomes_a_disc_with_the_same_energy() {
    let (mut rgba, coc) = frame(6.0, 40.0);
    let before = total(&rgba);
    let highlights = extract(&mut rgba, &coc, 32.0);
    assert_eq!(highlights.len(), 1);
    assert_eq!(
        (highlights[0].rgba[ALPHA], rgba[[20, 20, ALPHA]]),
        (0.0, 40.0)
    );
    assert!(total(&rgba).abs() < 1e-3);
    splat_into(&mut rgba, &canvas(&coc, false, ROUND), &highlights);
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
    splat_into(
        &mut rgba,
        &canvas(&coc, false, pixel_aspect_scale(2.0)),
        &highlights,
    );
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
/// Pixels that are dim or have a small disc stay with the gather.
fn other_pixels_are_left_alone() {
    for (radius, peak) in [(6.0, 0.5), (1.0, 40.0)] {
        let (mut rgba, coc) = frame(radius, peak);
        assert!(extract(&mut rgba, &coc, 32.0).is_empty());
        assert_eq!(rgba[[20, 20, 0]], peak);
    }
}

#[test]
/// A plain disc across the frame edge is drawn, brightened beside the edge by the share of each pixel's disc that
/// lies outside the frame, as Accurate's normalised gather brightens it there.
fn a_plain_disc_across_the_frame_edge_is_renormalised() {
    const RADIUS: f32 = 12.0;
    let mut rgba = open_render();
    for channel in 0..4 {
        rgba[[20, 30, channel]] = 40.0;
    }
    let coc = Array2::from_elem((40, 40), RADIUS);
    let highlights = extract(&mut rgba, &coc, 32.0);
    assert_eq!(highlights.len(), 1);
    let mut render = open_render();
    splat_into(&mut render, &canvas(&coc, false, ROUND), &highlights);
    let reach = RADIUS as i64;
    let share = |(y, x): (i64, i64)| {
        let disc: Vec<(i64, i64)> = (-reach..=reach)
            .flat_map(|dy| (-reach..=reach).map(move |dx| (dy, dx)))
            .filter(|&(dy, dx)| ((dy * dy + dx * dx) as f32).sqrt() <= RADIUS)
            .collect();
        let inside = disc
            .iter()
            .filter(|&&(dy, dx)| (0..40).contains(&(y + dy)) && (0..40).contains(&(x + dx)))
            .count();
        inside as f32 / disc.len() as f32
    };
    let ratio = render[[20, 39, 0]] / render[[20, 30, 0]];
    let expected = share((20, 30)) / share((20, 39));
    assert!(
        (ratio / expected - 1.0).abs() < 0.03,
        "{ratio} against {expected}"
    );
}

#[test]
/// A lens-shaped disc's share at a pixel is its stencil's sum over the offsets whose source lies inside the frame.
fn a_lens_disc_share_sums_the_stencil_of_sources_in_the_frame() {
    const REACH: i64 = 3;
    const FRAME: (usize, usize) = (40, 30);
    let side = (2 * REACH + 1) as usize;
    let stencil: Vec<[f32; 4]> = (0..side * side)
        .map(|cell| [(cell * 7 % 5) as f32 + 1.0, 1.0, 0.0, (cell % 3) as f32])
        .collect();
    let mut total = [0.0; 4];
    for value in &stencil {
        for channel in 0..4 {
            total[channel] += value[channel];
        }
    }
    let highlight = Highlight {
        y: 1,
        x: 28,
        radius: 1.0,
        coc: 1.0,
        rgba: [1.0; 4],
    };
    let disc = Disc {
        highlight: &highlight,
        reach: REACH,
        total,
        edge_table: summed_area(&stencil, side),
        stencil: stencil.clone(),
        front: None,
        near_edge: true,
    };
    for pixel in [(0, 28), (2, 29), (4, 26), (20, 15), (39, 0)] {
        let mut inside = [0.0; 4];
        for dy in -REACH..=REACH {
            for dx in -REACH..=REACH {
                let source = (pixel.0 - dy, pixel.1 - dx);
                if (0..FRAME.0 as i64).contains(&source.0)
                    && (0..FRAME.1 as i64).contains(&source.1)
                {
                    let value = stencil[((dy + REACH) * side as i64 + dx + REACH) as usize];
                    for channel in 0..4 {
                        inside[channel] += value[channel];
                    }
                }
            }
        }
        let share = disc.stencil_share(pixel, FRAME);
        for channel in 0..4 {
            let expected = if total[channel] > 0.0 && inside[channel] > 0.0 {
                inside[channel] / total[channel]
            } else {
                1.0
            };
            assert!(
                (share[channel] - expected).abs() < 1e-5,
                "{pixel:?} channel {channel}: {} against {expected}",
                share[channel]
            );
        }
    }
}

#[test]
/// A foreground highlight is seen whole over a nearer, more blurred foreground surface, as in the front gather.
fn a_foreground_highlight_is_never_hidden() {
    let (mut rgba, mut coc) = frame(6.0, 40.0);
    let highlights = extract(&mut rgba, &coc, 32.0);
    let mut open = open_render();
    splat_into(&mut open, &canvas(&coc, false, ROUND), &highlights);
    for y in 22..40 {
        for x in 0..40 {
            coc[[y, x]] = 10.0;
        }
    }
    let mut covered = open_render();
    splat_into(&mut covered, &canvas(&coc, false, ROUND), &highlights);
    assert!((total(&covered) - total(&open)).abs() < 1e-4);
}

#[test]
/// A background highlight is hidden behind a far surface with a much smaller CoC, away from its silhouette, but
/// not behind a far surface that is about as blurred as itself.
fn a_less_blurred_far_surface_hides_a_background_highlight() {
    let (mut rgba, mut coc) = frame(-12.0, 40.0);
    let highlights = extract(&mut rgba, &coc, 32.0);
    let mut open = open_render();
    splat_into(&mut open, &canvas(&coc, false, ROUND), &highlights);
    for (surface, hidden) in [(-2.0, true), (-10.0, false)] {
        for y in 0..40 {
            for x in 0..20 {
                coc[[y, x]] = surface;
            }
        }
        let mut render = open_render();
        splat_into(&mut render, &canvas(&coc, false, ROUND), &highlights);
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
    splat_into(&mut open, &canvas(&coc, false, ROUND), &highlights);
    for x in 22..40 {
        for y in 0..40 {
            coc[[y, x]] = 0.0;
        }
    }
    let mut sharp = open_render();
    splat_into(&mut sharp, &canvas(&coc, false, ROUND), &highlights);
    assert!(sum(&sharp, 23..40) < 1e-3 && sum(&sharp, 14..22) > 0.0);
    for x in 22..40 {
        for y in 0..40 {
            coc[[y, x]] = -10.0;
        }
    }
    let mut blurred = open_render();
    splat_into(&mut blurred, &canvas(&coc, false, ROUND), &highlights);
    assert!((sum(&blurred, 14..27) - sum(&open, 14..27)).abs() < 1e-4);
}

#[test]
/// Two stripes of a frame, each splatted from its own origin, draw exactly the disc that the whole frame draws.
fn stripes_draw_the_same_disc_as_the_frame() {
    let (mut rgba, coc) = frame(-6.0, 40.0);
    let highlights = extract(&mut rgba, &coc, 32.0);
    assert!(!highlights.is_empty());
    let mut whole = open_render();
    splat_into(&mut whole, &canvas(&coc, false, ROUND), &highlights);
    let mut stripes = open_render();
    for rows in [0..17, 17..40] {
        let mut stripe = stripes.slice(ndarray::s![rows.clone(), .., ..]).to_owned();
        let stripe_canvas = Canvas {
            origin: [rows.start, 0],
            ..canvas(&coc, false, ROUND)
        };
        splat_into(&mut stripe, &stripe_canvas, &highlights);
        stripes.slice_mut(ndarray::s![rows, .., ..]).assign(&stripe);
    }
    assert!(
        whole
            .iter()
            .zip(stripes.iter())
            .all(|(a, b)| (a - b).abs() < 1e-6),
        "a stripe drew a different disc"
    );
}

#[test]
/// A background highlight behind a blurred foreground is dimmed by the front transmittance, not cut along its silhouette.
fn a_blurred_foreground_dims_a_background_highlight() {
    let (mut rgba, mut coc) = frame(-6.0, 40.0);
    let highlights = extract(&mut rgba, &coc, 32.0);
    let mut open = open_render();
    splat_into(&mut open, &canvas(&coc, false, ROUND), &highlights);
    let mut render = open_render();
    for y in 0..40 {
        for x in 22..40 {
            coc[[y, x]] = 10.0;
            render[[y, x, FRONT_TRANSMITTANCE]] = 0.25;
        }
    }
    splat_into(&mut render, &canvas(&coc, false, ROUND), &highlights);
    let sum = |image: &Array3<f32>| -> f32 { (23..27).map(|x| image[[20, x, 0]]).sum() };
    assert!(sum(&open) > 0.0);
    assert!((sum(&render) - 0.25 * sum(&open)).abs() < 1e-4 * sum(&open));
}

#[test]
/// A plain foreground disc moves by the inverse-foreground shift times its radius, as Accurate's gather draws it;
/// a background disc stays centred.
fn a_foreground_disc_takes_the_inverse_foreground_shift() {
    let coc = Array2::from_elem((40, 40), 8.0);
    let shifted = Canvas {
        phase: [0.05, 0.1],
        ..canvas(&coc, false, ROUND)
    };
    for (sign, expected) in [(1.0, [20.8, 20.4]), (-1.0, [20.0, 20.0])] {
        let mut render = open_render();
        let highlight = Highlight {
            y: 20,
            x: 20,
            radius: 8.0,
            coc: 8.0 * sign,
            rgba: [1.0; 4],
        };
        splat_into(&mut render, &shifted, &[highlight]);
        let [row, column] = centroid(&render);
        assert!(
            (row - expected[0]).abs() < 0.02 && (column - expected[1]).abs() < 0.02,
            "{sign}: ({row}, {column})"
        );
    }
}
