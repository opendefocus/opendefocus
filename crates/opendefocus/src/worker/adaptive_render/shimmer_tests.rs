//! Hardware tests of shimmer: a pattern per disc that changes gradually, energy, agreement of the qualities, regions and
//! proxies, and that a disabled effect changes nothing.
use ndarray::{Array2, Array3, Axis, s};

use super::post_tests::{HEIGHT, WIDTH, render_full, render_roi, scene};
use crate::{
    OpenDefocusRenderer,
    datamodel::{IVector4, Settings, UVector2, defocus::DefocusMode, render::Quality},
    shimmer::TILE_SIZE,
};

/// Frame side in pixels.
const SIDE: usize = 384;
/// Radius of the discs in pixels, well above the radius at which the pattern has faded in.
const RADIUS: f32 = 40.0;
/// Size of the pattern as a share of the frame width: three texels per pixel, so that a disc holds a few bands.
const SCALE: f32 = TILE_SIZE as f32 / (3 * SIDE) as f32;
/// Peak value of a light.
const LIGHT: f32 = 400.0;
/// Pixels from the middle of a disc within which its pattern is read, clear of the soft edge.
const REACH: i32 = 26;
/// Largest relative change of the total light of a grid of highlights.
const ENERGY_TOLERANCE: f64 = 0.005;
/// Largest correlation of unrelated patterns: a disc holds a few bands in one direction, which can partly line up.
const UNRELATED: f32 = 0.6;
/// Smallest difference that an 8-bit image can show.
const VISIBLE: f32 = 1.0 / 255.0;
/// Both qualities.
const QUALITIES: [Quality; 2] = [Quality::Accurate, Quality::Unified];
/// Thin lines, the default mix and broad bands.
const SOFTNESSES: [f32; 3] = [0.0, 0.9, 1.0];

/// Depth-mode settings at `quality` for a frame of `side` pixels, `proxy` times the full size, with shimmer of `amount`.
fn settings(quality: Quality, side: usize, proxy: f32, amount: f32) -> Settings {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: side as u32,
        y: side as u32,
    };
    settings.render.gui = false;
    settings.render.set_farm_quality(quality);
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.proxy_scale = Some(proxy);
    settings.defocus.circle_of_confusion.max_size = 1.5 * RADIUS;
    settings.non_uniform.shimmer.enable = amount > 0.0;
    settings.non_uniform.shimmer.amount = amount;
    settings.non_uniform.shimmer.scale = SCALE;
    settings
}

/// Renders `image` with a CoC of `coc` everywhere and returns its red channel.
async fn render(settings: Settings, image: Array3<f32>, coc: f32) -> Array2<f32> {
    render_channels(settings, image, coc)
        .await
        .index_axis_move(Axis(2), 0)
}

/// Renders `image` with a CoC of `coc` everywhere.
async fn render_channels(mut settings: Settings, mut image: Array3<f32>, coc: f32) -> Array3<f32> {
    let depth = Array2::from_elem((image.dim().0, image.dim().1), coc);
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    renderer
        .render(settings, image.view_mut(), Some(depth), None)
        .await
        .unwrap();
    image
}

/// Returns a black frame of `side` pixels with squares of `size` pixels from the corners `lights` (x, y), each with the
/// total light of a pixel of `LIGHT`.
fn lights(side: usize, size: usize, lights: &[(usize, usize)]) -> Array3<f32> {
    let mut image = Array3::zeros((side, side, 4));
    for &(x, y) in lights {
        image
            .slice_mut(s![y..y + size, x..x + size, ..])
            .fill(LIGHT / (size * size) as f32);
    }
    image
}

/// Returns the pattern of the disc around `centre` (x, y): the render `on` over the one without shimmer, per offset.
fn pattern(on: &Array2<f32>, off: &Array2<f32>, centre: (usize, usize)) -> Array2<f32> {
    let side = (2 * REACH + 1) as usize;
    Array2::from_shape_fn((side, side), |(y, x)| {
        let at = [centre.1 + y - REACH as usize, centre.0 + x - REACH as usize];
        on[at] / off[at]
    })
}

/// Returns the correlation of `a` with `b` moved by `shift` (x, y) pixels, over the offsets both have.
fn correlation(a: &Array2<f32>, b: &Array2<f32>, shift: (i32, i32)) -> f32 {
    let side = a.dim().0 as i32;
    let pairs: Vec<(f32, f32)> = a
        .indexed_iter()
        .filter_map(|((y, x), &value)| {
            let (x, y) = (x as i32 - shift.0, y as i32 - shift.1);
            let inside = (0..side).contains(&x) && (0..side).contains(&y);
            inside.then(|| (value, b[[y as usize, x as usize]]))
        })
        .collect();
    let count = pairs.len() as f32;
    let mean = pairs
        .iter()
        .fold((0.0, 0.0), |sum, pair| (sum.0 + pair.0, sum.1 + pair.1));
    let mean = (mean.0 / count, mean.1 / count);
    let (mut product, mut squares) = (0.0, (0.0, 0.0));
    for (a, b) in pairs {
        let (a, b) = (a - mean.0, b - mean.1);
        product += a * b;
        squares = (squares.0 + a * a, squares.1 + b * b);
    }
    product / (squares.0 * squares.1).sqrt()
}

/// Returns the pattern of a lone light of one pixel at `centre` for a CoC of `coc`.
async fn lone_pattern(quality: Quality, centre: (usize, usize), coc: f32) -> Array2<f32> {
    let image = lights(SIDE, 1, &[centre]);
    let on = render(settings(quality, SIDE, 1.0, 1.0), image.clone(), coc).await;
    let off = render(settings(quality, SIDE, 1.0, 0.0), image, coc).await;
    pattern(&on, &off, centre)
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Equal highlights show unrelated patterns, a render repeats bit for bit, and another seed gives another pattern.
async fn hardware_shimmer_differs_per_disc_and_repeats() {
    let centres = [(100, 100), (260, 110), (180, 270)];
    let image = lights(SIDE, 1, &centres);
    for quality in QUALITIES {
        let with = settings(quality, SIDE, 1.0, 1.0);
        let mut reseeded = with.clone();
        reseeded.non_uniform.shimmer.seed = 7;
        let off = render(settings(quality, SIDE, 1.0, 0.0), image.clone(), -RADIUS).await;
        let on = render(with.clone(), image.clone(), -RADIUS).await;
        assert_eq!(on, render(with, image.clone(), -RADIUS).await);
        let other = render(reseeded, image.clone(), -RADIUS).await;
        let patterns = centres.map(|centre| pattern(&on, &off, centre));
        for (a, b) in [(0, 1), (0, 2), (1, 2)] {
            let same = correlation(&patterns[a], &patterns[b], (0, 0));
            assert!(same.abs() < UNRELATED, "{quality:?} discs {a} {b}: {same}");
        }
        // Some discs are nearly clean, but not all of them.
        let peak = patterns
            .iter()
            .flatten()
            .fold(0.0f32, |peak, value| peak.max(*value));
        assert!(peak > 1.15, "{quality:?}: peak {peak}");
        for (centre, pattern_before) in centres.iter().zip(&patterns) {
            let same = correlation(pattern_before, &pattern(&other, &off, *centre), (0, 0));
            assert!(
                same.abs() < UNRELATED,
                "{quality:?} {centre:?} seed: {same}"
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// The pattern inside a disc changes a little when its light moves by a pixel or its CoC by half a pixel, and wholly
/// over a longer way, in front of and behind focus.
async fn hardware_shimmer_changes_gradually() {
    let centre = (190, 192);
    for quality in QUALITIES {
        for coc in [-RADIUS, RADIUS] {
            let start = lone_pattern(quality, centre, coc).await;
            let name = format!("{quality:?} coc {coc}");
            for step in 1..=3 {
                let moved = lone_pattern(quality, (centre.0 + step, centre.1), coc).await;
                let before = lone_pattern(quality, (centre.0 + step - 1, centre.1), coc).await;
                let same = correlation(&before, &moved, (0, 0));
                assert!(same > 0.9, "{name} light at +{step}: {same}");
            }
            let far = lone_pattern(quality, (centre.0, centre.1 + 48), coc).await;
            let same = correlation(&start, &far, (0, 0));
            assert!(same < UNRELATED, "{name} light at +48: {same}");
            let refocused = lone_pattern(quality, centre, coc * 1.0125).await;
            let same = correlation(&start, &refocused, (0, 0));
            assert!(same > 0.95, "{name} other CoC: {same}");
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A grid of highlights keeps its total light, and an even area stays even.
async fn hardware_shimmer_keeps_energy_and_flat_areas() {
    let grid: Vec<(usize, usize)> = (64..SIDE - 60)
        .step_by(23)
        .flat_map(|y| (64..SIDE - 60).step_by(23).map(move |x| (x, y)))
        .collect();
    let total = |image: &Array2<f32>| image.iter().map(|value| f64::from(*value)).sum::<f64>();
    for quality in QUALITIES {
        for size in [1, 3] {
            let image = lights(SIDE, size, &grid);
            let off = render(settings(quality, SIDE, 1.0, 0.0), image.clone(), -RADIUS).await;
            for softness in SOFTNESSES {
                let mut shimmer = settings(quality, SIDE, 1.0, 1.0);
                shimmer.non_uniform.shimmer.softness = softness;
                let on = render(shimmer, image.clone(), -RADIUS).await;
                let change = total(&on) / total(&off) - 1.0;
                assert!(
                    change.abs() < ENERGY_TOLERANCE,
                    "{quality:?} lights of {size} softness {softness}: {change}"
                );
            }
        }
        let flat = Array3::ones((SIDE, SIDE, 4));
        let on = render(settings(quality, SIDE, 1.0, 1.0), flat, -RADIUS).await;
        let worst = on.fold(0.0f32, |worst, value| worst.max((value - 1.0).abs()));
        assert!(worst < VISIBLE, "{quality:?} flat: {worst}");
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// The colours tint the disc of a white light in the same places in both qualities, keep the total light of every
/// channel, leave an even area neutral and alpha alone, and are gone at a colour of zero.
async fn hardware_shimmer_colours_the_bands_only() {
    let centre = (190, 192);
    for rainbow in [0.0, 1.0] {
        let mut tints = Vec::new();
        for quality in QUALITIES {
            let mut colourful = settings(quality, SIDE, 1.0, 1.0);
            colourful.non_uniform.shimmer.color = 1.0;
            colourful.non_uniform.shimmer.rainbow = rainbow;
            let mut grey = colourful.clone();
            grey.non_uniform.shimmer.color = 0.0;
            let image = lights(SIDE, 1, &[centre]);
            let on = render_channels(colourful.clone(), image.clone(), -RADIUS).await;
            let without = render_channels(grey, image, -RADIUS).await;
            let channel = |image: &Array3<f32>, index| image.index_axis(Axis(2), index).to_owned();
            assert_eq!(channel(&on, 3), channel(&without, 3), "{quality:?} alpha");
            assert_eq!(channel(&without, 0), channel(&without, 2), "{quality:?}");
            let tint = pattern(&channel(&on, 0), &channel(&without, 0), centre)
                - pattern(&channel(&on, 2), &channel(&without, 2), centre);
            let strongest = tint.fold(0.0f32, |most, value| most.max(value.abs()));
            assert!(strongest > 0.1, "{quality:?} tint {strongest}");
            tints.push(tint);
            for index in 0..3 {
                let change = channel(&on, index).sum() / channel(&without, index).sum() - 1.0;
                assert!(change.abs() < 0.02, "{quality:?} channel {index}: {change}");
            }
            let flat = render_channels(colourful, Array3::ones((SIDE, SIDE, 4)), -RADIUS).await;
            let worst = flat.fold(0.0f32, |worst, value| worst.max((value - 1.0).abs()));
            assert!(worst < VISIBLE, "{quality:?} flat: {worst}");
        }
        let same = correlation(&tints[0], &tints[1], (0, 0));
        assert!(same > 0.9, "tints at {rainbow}: {same}");
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Fast shows Accurate's pattern in the same place, for a light that it scatters and for one that its gather samples.
async fn hardware_shimmer_agrees_between_qualities() {
    let centre = (190, 192);
    for size in [1, 5] {
        let corner = (centre.0 - size / 2, centre.1 - size / 2);
        let image = lights(SIDE, size, &[corner]);
        for (coc, softness) in [(-RADIUS, 0.9), (RADIUS, 0.9), (-RADIUS, 0.0)] {
            let mut patterns = Vec::new();
            for quality in QUALITIES {
                let mut shimmer = settings(quality, SIDE, 1.0, 1.0);
                shimmer.non_uniform.shimmer.softness = softness;
                let on = render(shimmer, image.clone(), coc).await;
                let off = render(settings(quality, SIDE, 1.0, 0.0), image.clone(), coc).await;
                patterns.push(pattern(&on, &off, centre));
            }
            let same = correlation(&patterns[0], &patterns[1], (0, 0));
            assert!(
                same > 0.9,
                "light of {size} coc {coc} softness {softness}: {same}"
            );
            for shift in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let shifted = correlation(&patterns[0], &patterns[1], shift);
                assert!(
                    shifted < same,
                    "light of {size} coc {coc} softness {softness}: {shifted} at {shift:?} against {same}"
                );
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A half-size proxy shows the pattern of the full-size frame in the same place.
async fn hardware_shimmer_proxy_matches_full_size() {
    let centre = (190, 192);
    for quality in QUALITIES {
        let mut patterns = Vec::new();
        for amount in [1.0, 0.0] {
            let image = lights(SIDE, 2, &[centre]);
            let full = render(settings(quality, SIDE, 1.0, amount), image, -RADIUS).await;
            let half = lights(SIDE / 2, 1, &[(centre.0 / 2, centre.1 / 2)]);
            let half = render(
                settings(quality, SIDE / 2, 0.5, amount),
                half,
                -0.5 * RADIUS,
            )
            .await;
            let averaged = Array2::from_shape_fn(half.dim(), |(y, x)| {
                full.slice(s![2 * y..2 * y + 2, 2 * x..2 * x + 2])
                    .mean()
                    .unwrap()
            });
            patterns.push((averaged, half));
        }
        let read = |render: fn(&(Array2<f32>, Array2<f32>)) -> &Array2<f32>| {
            let reach = REACH as usize / 2;
            let (x, y) = (centre.0 / 2, centre.1 / 2);
            let disc = s![y - reach..=y + reach, x - reach..=x + reach];
            &render(&patterns[0]).slice(disc) / &render(&patterns[1]).slice(disc)
        };
        let (full, proxy) = (read(|pair| &pair.0), read(|pair| &pair.1));
        let same = correlation(&full, &proxy, (0, 0));
        assert!(same > 0.9, "{quality:?}: {same}");
        for shift in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            assert!(correlation(&full, &proxy, shift) < same, "{quality:?}");
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A ROI or stripe render matches the same pixels of the full frame, up to the approximation of tree nodes that lie
/// differently in the crop, and an enabled effect without amount renders
/// exactly as the lens without it.
async fn hardware_shimmer_regions_match_and_disabled_changes_nothing() {
    let region = |x, y, z, w| IVector4 { x, y, z, w };
    for quality in QUALITIES {
        let mut with = super::post_tests::settings(quality);
        with.defocus.circle_of_confusion.size = RADIUS;
        let plain = render_full(&with, &scene()).await;
        with.non_uniform.shimmer.enable = true;
        with.non_uniform.shimmer.amount = 0.0;
        assert_eq!(plain, render_full(&with, &scene()).await, "{quality:?}");
        with.non_uniform.shimmer.amount = 1.0;
        let full = render_full(&with, &scene()).await;
        for requested in [
            region(451, 337, 611, 413),
            region(0, 0, 357, 129),
            region(0, 384, WIDTH as i32, 400),
            region(0, HEIGHT as i32 - 90, WIDTH as i32, HEIGHT as i32),
        ] {
            let (roi, padded) = render_roi(&with, &scene(), requested).await;
            let inside = |region: IVector4, from: IVector4| {
                s![
                    region.y - from.y..region.w - from.y,
                    region.x - from.x..region.z - from.x,
                    ..
                ]
            };
            let whole = full.slice(inside(requested, region(0, 0, 0, 0)));
            let worst = (&roi.slice(inside(requested, padded)) - &whole)
                .fold(0.0f32, |worst, value| worst.max(value.abs()));
            assert!(
                worst < VISIBLE,
                "{quality:?} {requested:?}: ROI differs by {worst}"
            );
        }
    }
}
