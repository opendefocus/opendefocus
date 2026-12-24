//! Hardware tests of the wet lens: the disabled path, frames without lights, alpha, the light in the flares, ROI and
//! stripe parity, movement, planes that stay in place, and flares that differ over the frame.
use super::post_tests::{
    HEIGHT, WIDTH, check_roi_matches_full_frame, render_full, scene, settings,
};
use super::*;
use crate::datamodel::{IVector4, render::Quality};
use ndarray::s;

/// Largest difference between a ROI and the full frame, relative to the largest value of the frame, with soft drops: a
/// sampler places a sample to 1/256 of a texel, and rounds it differently in a window of another size.
const ROI_TOLERANCE: f32 = 1.0e-4;
/// Radiance of the lights in the tests.
const LIGHT: f32 = 100.0;
/// Edge in pixels of the lights in the tests.
const LIGHT_SIZE: usize = 6;

/// Seed with a drop in front of the middle of the frame.
const DROP_SEED: u32 = 7;

/// Settings at `quality` with flares and planes, and soft drops of the share `drops`.
fn with_water(quality: Quality, drops: f32) -> Settings {
    let mut settings = settings(quality);
    settings.post.wet_lens.enable = true;
    settings.post.wet_lens.drops = drops;
    settings
}

/// Returns a black, opaque frame with a square light at each of `places` (x, y).
fn lights_at(places: &[(usize, usize)]) -> Array3<f32> {
    let mut source = Array3::from_elem((HEIGHT, WIDTH, 4), 0.0);
    source.slice_mut(s![.., .., 3]).fill(1.0);
    for (x, y) in places {
        source
            .slice_mut(s![*y..y + LIGHT_SIZE, *x..x + LIGHT_SIZE, ..3])
            .fill(LIGHT);
    }
    source
}

/// Returns the sum of the green light in `image`.
fn light(image: &Array3<f32>) -> f64 {
    image
        .slice(s![.., .., 1])
        .iter()
        .map(|v| f64::from(*v))
        .sum()
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Without the effect, or with every part of it at zero, the output is bit-identical.
async fn hardware_a_dry_lens_leaves_the_render_untouched() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let reference = render_full(&settings(quality), &scene()).await;
        let mut off = with_water(quality, 0.5);
        off.post.wet_lens.enable = false;
        let mut none = with_water(quality, 0.0);
        none.post.wet_lens.flares = 0.0;
        none.post.wet_lens.planes = 0.0;
        for settings in [off, none] {
            let rendered = render_full(&settings, &scene()).await;
            assert!(
                reference
                    .iter()
                    .zip(rendered.iter())
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "{quality:?}: the output changed"
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Without light above the threshold there is nothing to flare. With it, the water only adds light, and keeps alpha.
async fn hardware_water_adds_light_only_from_lights() {
    let plain = render_full(&settings(Quality::Accurate), &scene()).await;
    let mut calm = with_water(Quality::Accurate, 0.0);
    calm.post.wet_lens.threshold = 1000.0;
    assert_eq!(
        plain,
        render_full(&calm, &scene()).await,
        "it flares without a light"
    );
    let wet = render_full(&with_water(Quality::Accurate, 0.0), &scene()).await;
    assert_eq!(
        plain.slice(s![.., .., 3]),
        wet.slice(s![.., .., 3]),
        "alpha changed"
    );
    assert!(
        wet.iter()
            .zip(plain.iter())
            .all(|(wet, plain)| wet.is_finite() && wet >= plain)
    );
    assert!(light(&wet) > light(&plain), "the lights do not flare");
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// The light in the flares follows the setting, never exceeds its share, and is the same in both qualities and for many
/// lights: clear glass between the drops leaves the rest in the lamp.
async fn hardware_flares_hold_their_share_of_the_light() {
    let many: Vec<_> = (0..200)
        .map(|i| (380 + 13 * (i % 20), 300 + 17 * (i / 20)))
        .collect();
    let one = vec![(WIDTH / 2, HEIGHT / 2)];
    let mut shares = Vec::new();
    for (places, quality, flares) in [
        (&one, Quality::Accurate, 0.5),
        (&one, Quality::Unified, 0.5),
        (&one, Quality::Unified, 0.25),
        (&many, Quality::Unified, 0.5),
    ] {
        let source = lights_at(places);
        let plain = light(&render_full(&settings(quality), &source).await);
        let mut settings = with_water(quality, 0.0);
        settings.post.wet_lens.planes = 0.0;
        // All lights pass the same glass, and no flare leaves the frame.
        settings.post.wet_lens.variation = 0.0;
        settings.post.wet_lens.flare_size = 0.1;
        settings.post.wet_lens.flares = flares;
        let above = f64::from(flares * (1.0 - settings.post.wet_lens.threshold / LIGHT));
        shares.push((light(&render_full(&settings, &source).await) - plain) / (above * plain));
    }
    assert!((0.3..1.0).contains(&shares[0]), "{shares:?}");
    assert!(
        shares
            .iter()
            .all(|share| (share / shares[0] - 1.0).abs() < 0.03),
        "{shares:?}"
    );
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// On a long lens a flare moves along with its light and keeps its shape. On a wide one it changes, as the light passes
/// other drops.
async fn hardware_flares_change_on_the_way_only_on_a_wide_lens() {
    const STEP: usize = 60;
    let mut changes = Vec::new();
    for variation in [0.0, 4.0] {
        let flare = async |x: usize| {
            let source = lights_at(&[(x, HEIGHT / 2)]);
            let plain = render_full(&settings(Quality::Unified), &source).await;
            let mut settings = with_water(Quality::Unified, 0.0);
            settings.post.wet_lens.planes = 0.0;
            settings.post.wet_lens.variation = variation;
            settings.post.wet_lens.detail = 0.0;
            settings.post.wet_lens.seed = DROP_SEED;
            render_full(&settings, &source).await - plain
        };
        let (before, after) = (flare(WIDTH / 2).await, flare(WIDTH / 2 + STEP).await);
        let (before, after) = (
            before.slice(s![.., ..WIDTH - STEP, 1]),
            after.slice(s![.., STEP.., 1]),
        );
        let change: f32 = (&before - &after).iter().map(|v| v.abs()).sum();
        changes.push(change / (before.sum() + after.sum()));
    }
    assert!(changes[0] < 0.05 && changes[1] > 0.2, "{changes:?}");
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A ROI or stripe render matches the same pixels of the full frame, although the lights are outside it.
async fn hardware_a_wet_roi_matches_the_full_frame() {
    let mut source = scene();
    // Far from both regions.
    source.slice_mut(s![40..60, 940..960, ..3]).fill(LIGHT);
    for (quality, drops) in [
        (Quality::Accurate, 0.0),
        (Quality::Unified, 0.0),
        (Quality::Unified, 0.5),
    ] {
        let settings = with_water(quality, drops);
        for requested in [
            IVector4 {
                x: 301,
                y: 277,
                z: 611,
                w: 413,
            },
            IVector4 {
                x: 0,
                y: 641,
                z: WIDTH as i32,
                w: HEIGHT as i32,
            },
        ] {
            check_roi_matches_full_frame(&settings, quality, &source, requested, ROI_TOLERANCE)
                .await;
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// The flares change slowly with the frame number, not at all at a speed of zero, and are the same whenever a frame is
/// rendered again.
async fn hardware_flares_move_smoothly() {
    let source = lights_at(&[(WIDTH / 2, HEIGHT / 2)]);
    let at = async |frame: f32, speed: f32| {
        let mut settings = with_water(Quality::Unified, 0.0);
        settings.post.wet_lens.frame = frame;
        settings.post.wet_lens.speed = speed;
        render_full(&settings, &source).await
    };
    let distance = |a: &Array3<f32>, b: &Array3<f32>| (a - b).mapv(f32::abs).sum();
    let start = at(100.0, 1.0).await;
    assert_eq!(start, at(100.0, 1.0).await, "the frame is not repeatable");
    assert_eq!(
        at(0.0, 0.0).await,
        at(100.0, 0.0).await,
        "still water moved"
    );
    let step = distance(&start, &at(101.0, 1.0).await);
    let long = distance(&start, &at(196.0, 1.0).await);
    assert!(
        step < 0.2 * long,
        "a frame changes the flares by {step}, and 96 frames by {long}"
    );
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Planes stay where they are when a light moves, and are brighter the nearer it is.
async fn hardware_planes_stay_in_place() {
    let mut settings = with_water(Quality::Unified, 0.0);
    settings.post.wet_lens.flares = 0.0;
    settings.post.wet_lens.planes = 20.0;
    settings.post.wet_lens.plane_count = 1;
    let mut planes = Vec::new();
    for x in [100, 500, 900] {
        let source = lights_at(&[(x, HEIGHT / 2)]);
        let plain = render_full(&super::post_tests::settings(Quality::Unified), &source).await;
        let plane = render_full(&settings, &source).await - plain;
        planes.push(plane.slice(s![.., .., 1]).to_owned());
    }
    let sums: Vec<f32> = planes.iter().map(|plane| plane.sum()).collect();
    assert!(
        sums.is_sorted() || sums.iter().rev().is_sorted(),
        "the light of the plane is not ordered by distance: {sums:?}"
    );
    let shapes: Vec<_> = planes
        .iter()
        .zip(&sums)
        .map(|(plane, sum)| plane / *sum)
        .collect();
    for shape in &shapes[1..] {
        let moved = (shape - &shapes[0]).mapv(f32::abs).sum();
        assert!(moved < 0.01, "the plane moved with the light: {moved}");
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Without variation all lights flare alike. With it, lights at the two sides of the frame flare differently.
async fn hardware_flares_vary_over_the_frame() {
    let (left, right, half) = (212, 812, 180);
    let source = lights_at(&[(left, HEIGHT / 2), (right, HEIGHT / 2)]);
    let difference = async |variation: f32| {
        let mut settings = with_water(Quality::Accurate, 0.0);
        settings.post.wet_lens.planes = 0.0;
        settings.post.wet_lens.flare_size = 0.1;
        settings.post.wet_lens.variation = variation;
        let image = render_full(&settings, &source).await;
        let around = |x: usize| image.slice(s![.., x - half..x + half, 1]).to_owned();
        let (a, b) = (around(left), around(right));
        (&a - &b).mapv(f32::abs).sum() / (&a + &b).sum()
    };
    let (same, other) = (difference(0.0).await, difference(2.0).await);
    assert!(
        same < 0.05,
        "the flares differ by {same} without a variation"
    );
    assert!(
        other > 4.0 * same,
        "the flares differ by {other}, and by {same} without a variation"
    );
}
