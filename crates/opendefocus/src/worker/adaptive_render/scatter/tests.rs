//! Tests for the search for highlights.
use super::*;
use ndarray::s;

/// Side of the test frames.
pub(super) const SIZE: usize = 40;

/// A dark 40x40 frame with one bright pixel at the centre and a constant CoC.
pub(super) fn frame(coc_radius: f32, peak: f32) -> (Array3<f32>, Array2<f32>) {
    let mut rgba = Array3::zeros((SIZE, SIZE, 4));
    rgba.slice_mut(s![SIZE / 2, SIZE / 2, ..]).fill(peak);
    (rgba, Array2::from_elem((SIZE, SIZE), coc_radius))
}

/// Sums the colour values of the array: highlights move colour only, alpha stays with the gather.
pub(super) fn total(array: &Array3<f32>) -> f32 {
    array.slice(s![.., .., ..ALPHA]).sum()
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
        ..Highlight::default()
    };
    let full = at_full_size(vec![half], &source, [0, 0], 30.0);
    let discs: Vec<_> = full
        .iter()
        .map(|h| (h.y, h.x, h.coc, h.radius, h.rgba[0]))
        .collect();
    assert_eq!(discs, vec![(0, 0, 4.0, 4.0, 3.0), (0, 1, -10.0, 10.0, 1.0)]);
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
    for (radius, peak) in [(6.0, 0.15), (1.0, 40.0)] {
        let (mut rgba, coc) = frame(radius, peak);
        assert!(extract(&mut rgba, &coc, 32.0).is_empty());
        assert_eq!(rgba[[20, 20, 0]], peak);
    }
}

#[test]
/// A few highlights stay as they are, a crowd fades out, and the light taken from the gather is the light of the discs.
fn only_crowded_highlights_go_to_the_gather() {
    let kept = |spacing: usize| {
        let (mut rgba, coc) = frame(-16.0, 0.0);
        for y in (2..SIZE - 2).step_by(spacing) {
            for x in (2..SIZE - 2).step_by(spacing) {
                rgba[[y, x, 0]] = 30.0;
            }
        }
        let before = total(&rgba);
        let highlights = extract(&mut rgba, &coc, 16.0);
        let light: f32 = highlights.iter().map(|highlight| highlight.rgba[0]).sum();
        assert!((before - total(&rgba) - light).abs() < 1e-3 * before);
        let central = |highlight: &&Highlight| {
            highlight.y.abs_diff(SIZE / 2) < 4 && highlight.x.abs_diff(SIZE / 2) < 4
        };
        let centre = highlights
            .iter()
            .filter(central)
            .map(|highlight| highlight.rgba[0]);
        centre.fold(0.0, f32::max) / 30.0
    };
    // About 53, 95 and 214 highlights lie within a disc at the centre.
    assert_eq!(kept(4), 1.0);
    let middle = kept(3);
    assert!(middle > 0.1 && middle < 0.9, "{middle}");
    assert_eq!(kept(2), 0.0);
}

#[test]
/// A larger disc takes more highlights before the gather does: its samples lie farther apart, and the same highlights,
/// which are a crowd in a small disc, showed them as a mesh.
fn a_large_disc_takes_more_highlights() {
    let left = |radius: f32| {
        let (mut rgba, coc) = frame(-radius, 0.0);
        for y in (2..SIZE - 2).step_by(2) {
            for x in (2..SIZE - 2).step_by(2) {
                rgba[[y, x, 0]] = 30.0;
            }
        }
        extract(&mut rgba, &coc, radius);
        rgba[[SIZE / 2, SIZE / 2, 0]]
    };
    assert!(left(32.0) > 1.0, "a crowd goes to the gather");
    assert_eq!(left(4.0 * SIZE as f32), 0.0);
}

#[test]
/// The light the gather takes over is spread over the same surface only, and none is lost.
fn crowded_light_stays_on_its_surface() {
    let split = SIZE / 2;
    let (mut rgba, _) = frame(-16.0, 0.0);
    let coc = Array2::from_shape_fn((SIZE, SIZE), |(_, x)| if x < split { -16.0 } else { -3.0 });
    for y in (2..SIZE - 2).step_by(2) {
        for x in (3..split).step_by(2) {
            rgba[[y, x, 0]] = 30.0;
        }
    }
    let before = total(&rgba);
    let highlights = extract(&mut rgba, &coc, 16.0);
    let discs: f32 = highlights.iter().map(|highlight| highlight.rgba[0]).sum();
    assert!((before - total(&rgba) - discs).abs() < 1e-3 * before);
    assert!(
        rgba[[split, split - 2, 0]] > 1.0,
        "spread to a dark neighbour"
    );
    let beyond = rgba.slice(s![.., split.., ..ALPHA]);
    assert!(beyond.iter().all(|&value| value == 0.0));
}

#[test]
/// A light of several pixels is scattered whole, with one disc per 2x2 block, while a larger area and its edges stay with
/// the gather. So does an opaque patch on a transparent background.
fn a_wide_light_is_scattered_with_a_disc_per_block() {
    let lit = |side: usize, around: f32| {
        let (mut rgba, coc) = frame(-16.0, 0.0);
        rgba.slice_mut(s![.., .., ALPHA]).fill(around);
        let from = SIZE / 2 - side / 2;
        rgba.slice_mut(s![from..from + side, from..from + side, ..])
            .fill(1.0);
        let before = total(&rgba);
        let highlights = extract(&mut rgba, &coc, 32.0);
        (highlights, total(&rgba) / before)
    };
    let (highlights, left) = lit(4, 1.0);
    assert!(highlights.len() == 16 && left < 1e-4, "{left}");
    let source = SourceFrame {
        rgba: Array3::ones((2 * SIZE, 2 * SIZE, 4)),
        coc: Array2::from_elem((2 * SIZE, 2 * SIZE), -32.0),
    };
    let full = at_full_size(highlights, &source, [0, 0], 64.0);
    assert_eq!(full.len(), 16);
    let centred = |shift: &f32| (shift - 0.5).abs() < 1e-6;
    assert!(full.iter().all(|disc| disc.shift.iter().all(centred)));
    assert!(lit(20, 1.0).0.is_empty());
    assert!(lit(4, 0.0).0.is_empty());
}
