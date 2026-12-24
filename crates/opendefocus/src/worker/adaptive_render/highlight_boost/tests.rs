//! Tests of the highlight boost: the gain curve on single pixels, and hardware renders of a clipped light at several
//! blurs, in both qualities, in regions and at proxy size.
use ndarray::{Array2, Array3, s};

use super::*;
use crate::{
    OpenDefocusRenderer,
    datamodel::{
        IVector4, UVector2,
        defocus::DefocusMode,
        render::{Quality, RenderSpecs},
    },
};

/// Frame side in pixels of the hardware renders.
const SIDE: usize = 256;
/// First row and column of the clipped light, which is [`LIGHT_SIDE`] pixels wide.
const LIGHT: usize = 126;
/// Side in pixels of the clipped light.
const LIGHT_SIDE: usize = 4;
/// Blur radius in pixels at which the boost has its full strength.
const RADIUS: f32 = 24.0;
/// Both qualities.
const QUALITIES: [Quality; 2] = [Quality::Accurate, Quality::Unified];

/// Returns a boost that makes a clipped light of any size five times as bright.
fn boost() -> HighlightBoost {
    HighlightBoost {
        enable: true,
        amount: 4.0,
        threshold: 0.8,
        maximum: 10.0,
        adapt: 0.0,
    }
}

/// Boosts a frame with a CoC of `coc` pixels everywhere.
fn boost_frame(boost: HighlightBoost, rgba: Array3<f32>, coc: f32) -> Array3<f32> {
    let coc = Array2::from_elem((rgba.dim().0, rgba.dim().1), coc);
    let mut source = SourceFrame { rgba, coc };
    let curve = Curve {
        boost,
        max_radius: f32::MAX,
        full_size_scale: 1.0,
    };
    curve.apply(&mut source);
    source.rgba
}

/// Boosts one `pixel` with a CoC of `coc` pixels.
fn boost_pixel(boost: HighlightBoost, pixel: [f32; 4], coc: f32) -> [f32; 4] {
    let rgba = Array3::from_shape_fn((1, 1, 4), |(_, _, channel)| pixel[channel]);
    let rgba = boost_frame(boost, rgba, coc);
    std::array::from_fn(|channel| rgba[[0, 0, channel]])
}

/// A clipped light gets the full gain with its hue kept; pixels at or below the threshold and pixels in focus do not
/// change, on either side of focus.
#[test]
fn boost_lifts_blurred_highlights_and_leaves_the_rest() {
    for coc in [RADIUS, -RADIUS] {
        let lifted = boost_pixel(boost(), [1.0, 0.5, 0.25, 1.0], coc);
        assert_eq!(lifted, [5.0, 2.5, 1.25, 1.0]);
        for unchanged in [[0.8, 0.1, 0.0, 1.0], [0.4, 0.4, 0.4, 0.5], [0.0; 4]] {
            assert_eq!(boost_pixel(boost(), unchanged, coc), unchanged);
        }
    }
    for coc in [0.0, 0.5, -0.5] {
        assert_eq!(boost_pixel(boost(), [1.0; 4], coc), [1.0; 4]);
    }
}

/// Over a wide range of values, blurs and alphas no channel ends above the maximum or below its input, alpha stays, and
/// brighter pixels stay at least as bright as darker ones.
#[test]
fn boost_stays_within_its_limits_and_keeps_the_order() {
    let boost = boost();
    for coc in [1.0, 4.0, RADIUS] {
        for alpha in [0.0, 0.25, 1.0] {
            let scale = if alpha > 0.0 { alpha } else { 1.0 };
            let mut previous = 0.0;
            for step in 0..2000 {
                let value = step as f32 * 0.01;
                let pixel = [value * scale, -0.1, 0.5 * value * scale, alpha];
                let lifted = boost_pixel(boost, pixel, coc);
                assert_eq!(lifted[3].to_bits(), alpha.to_bits());
                assert!(lifted.iter().zip(pixel).all(|(out, source)| *out >= source));
                let limit = value.max(boost.maximum) * scale;
                assert!(lifted[0] <= limit * (1.0 + f32::EPSILON), "{value}");
                assert!(lifted[0] >= previous * (1.0 - f32::EPSILON), "{value}");
                previous = lifted[0];
            }
        }
    }
}

/// Values the curve cannot scale are passed on, and a threshold of zero boosts everything above black.
#[test]
fn boost_handles_infinite_values_and_a_zero_threshold() {
    let infinite = [f32::INFINITY, 1.0, 1.0, 1.0];
    assert_eq!(boost_pixel(boost(), infinite, RADIUS), infinite);
    let not_a_number = boost_pixel(boost(), [f32::NAN, 0.1, 0.1, 1.0], RADIUS);
    assert_eq!(not_a_number[1..], [0.1, 0.1, 1.0]);
    let all = HighlightBoost {
        threshold: 0.0,
        ..boost()
    };
    assert_eq!(boost_pixel(all, [0.1, 0.0, 0.0, 1.0], RADIUS)[0], 0.5);
    assert_eq!(boost_pixel(all, [0.0; 4], RADIUS), [0.0; 4]);
}

/// A small light keeps nearly the full boost, one larger than its blur gets less than a doubling, up to the edge of the
/// frame, and half the setting lies between.
#[test]
fn boost_gives_way_on_large_bright_areas() {
    let gain = |adapt: f32, first: usize, size: usize, at: usize| {
        let boost = HighlightBoost { adapt, ..boost() };
        boost_frame(boost, source(SIDE, first, size, 1.0), RADIUS)[[at, at, 0]]
    };
    assert_eq!(gain(0.0, 64, 128, 128), 5.0);
    assert!(gain(1.0, LIGHT, LIGHT_SIDE, LIGHT) > 4.8);
    for at in [0, 32, 64] {
        assert!((gain(1.0, 0, 128, at) - 1.8).abs() < 1.0e-3, "{at}");
    }
    let half = gain(0.5, 64, 128, 128);
    assert!((half - (1.0 + 4.0 / 3.0)).abs() < 1.0e-3, "{half}");
}

/// The part of the blur that highlights fill follows a light as the blur grows over it, without steps.
#[test]
fn coverage_grows_and_falls_without_steps() {
    let coverage = Coverage::new((64, 64), |row, column| {
        f32::from(row.abs_diff(32) <= 2 && column.abs_diff(32) <= 2)
    });
    assert_eq!(coverage.mean(32, 32, 0.0), 1.0);
    let expected = 25.0 / (4.0 * 0.886_226_9f32.powi(2) * 100.0);
    assert!((coverage.mean(32, 32, 10.0) - expected).abs() < 1.0e-4);
    let mut previous = coverage.mean(32, 40, 0.0);
    for step in 0..400 {
        let covered = coverage.mean(32, 40, step as f32 * 0.1);
        assert!((covered - previous).abs() < 0.01, "{step}");
        previous = covered;
    }
}

/// Settings of a depth render of `side` pixels at `quality`, where the depth is the CoC in pixels.
fn settings(quality: Quality, side: usize, boost: HighlightBoost) -> Settings {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: side as u32,
        y: side as u32,
    };
    settings.render.gui = false;
    settings.render.set_farm_quality(quality);
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = 2.0 * RADIUS;
    settings.defocus.highlight_boost = boost;
    settings
}

/// Returns an opaque grey frame of `side` pixels with a light of `value` whose first pixel is at `first`, `size` wide.
fn source(side: usize, first: usize, size: usize, value: f32) -> Array3<f32> {
    let mut image = Array3::from_elem((side, side, 4), 0.1);
    image.slice_mut(s![.., .., 3]).fill(1.0);
    let light = first..first + size;
    image.slice_mut(s![light.clone(), light, ..3]).fill(value);
    image
}

/// Renders `image` with a CoC of `coc` pixels everywhere.
async fn render(mut settings: Settings, mut image: Array3<f32>, coc: f32) -> Array3<f32> {
    let depth = Array2::from_elem((image.dim().0, image.dim().1), coc);
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    renderer
        .render(settings, image.view_mut(), Some(depth), None)
        .await
        .unwrap();
    image
}

/// Returns the largest difference between `a` and `b`.
fn largest_difference(a: &Array3<f32>, b: &Array3<f32>) -> f32 {
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max)
}

/// A clipped light with the boost renders exactly like a light that was five times as bright, in both qualities.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_boost_equals_a_brighter_source() {
    for quality in QUALITIES {
        let clipped = source(SIDE, LIGHT, LIGHT_SIDE, 1.0);
        let boosted = render(settings(quality, SIDE, boost()), clipped, RADIUS).await;
        let bright = source(SIDE, LIGHT, LIGHT_SIDE, 5.0);
        let expected = render(
            settings(quality, SIDE, HighlightBoost::default()),
            bright,
            RADIUS,
        )
        .await;
        assert_eq!(boosted, expected, "{quality:?}");
    }
}

/// During a focus pull a frame in focus equals the source, the total light grows smoothly with the blur, and the
/// qualities agree.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_focus_pull_brightens_without_a_jump() {
    /// Blur step of the focus pull in pixels.
    const STEP: f32 = 0.5;
    /// Largest growth of the light's total per step, as a share of what the boost adds in all: the steepest step of
    /// the ramp is 0.1.
    const LARGEST_STEP: f32 = 0.12;
    let image = source(SIDE, LIGHT, LIGHT_SIDE, 1.0);
    let added = 4.0 * (LIGHT_SIDE * LIGHT_SIDE) as f32;
    let plain: f32 = image.slice(s![.., .., 0]).sum();
    for quality in QUALITIES {
        let mut previous = 0.0;
        for step in 0..=20 {
            let coc = step as f32 * STEP;
            let result = render(settings(quality, SIDE, boost()), image.clone(), coc).await;
            if coc <= FADE_FROM {
                let off = settings(quality, SIDE, HighlightBoost::default());
                assert_eq!(result, render(off, image.clone(), coc).await, "{quality:?}");
            }
            let share = (result.slice(s![.., .., 0]).sum() - plain) / added;
            let growth = share - previous;
            assert!(
                (-0.02..LARGEST_STEP).contains(&growth),
                "{quality:?} at {coc}: {previous} to {share}"
            );
            previous = share;
        }
        assert!((previous - 1.0).abs() < 0.05, "{quality:?}: {previous}");
    }
}

/// A region of the frame, with its padding, renders like the same pixels of the full frame.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_boosted_region_matches_the_full_frame() {
    let region = IVector4 {
        x: 96,
        y: 112,
        z: 160,
        w: 144,
    };
    for quality in QUALITIES {
        let adapting = HighlightBoost {
            adapt: 1.0,
            ..boost()
        };
        let mut settings = settings(quality, SIDE, adapting);
        let mut image = source(SIDE, LIGHT, LIGHT_SIDE, 1.0);
        // A large light at the edge of the region's context, whose boost depends on what lies beyond.
        image.slice_mut(s![20..140, 176..240, ..3]).fill(1.0);
        let full = render(settings.clone(), image.clone(), -RADIUS).await;
        let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
        let padding = renderer.padding(&settings) as i32;
        let side = SIDE as i32;
        let full_region = IVector4 {
            x: (region.x - padding).max(0),
            y: (region.y - padding).max(0),
            z: (region.z + padding).min(side),
            w: (region.w + padding).min(side),
        };
        let window = s![
            full_region.y as usize..full_region.w as usize,
            full_region.x as usize..full_region.z as usize,
            ..
        ];
        let mut part = image.slice(window).to_owned();
        let depth = Array2::from_elem((part.dim().0, part.dim().1), -RADIUS);
        let specs = RenderSpecs {
            full_region,
            render_region: region,
        };
        renderer
            .render_stripe(specs, settings, part.view_mut(), Some(depth), None)
            .await
            .unwrap();
        for y in region.y..region.w {
            for x in region.x..region.z {
                let at = [
                    (y - full_region.y) as usize,
                    (x - full_region.x) as usize,
                    0,
                ];
                let difference = (part[at] - full[[y as usize, x as usize, 0]]).abs();
                assert!(difference < 1.0e-4, "{quality:?} {x},{y}: {difference}");
            }
        }
    }
}

/// A half-size proxy, whose CoC is half as large, gets the same gain as the full frame while the boost fades in.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_proxy_gets_the_gain_of_the_full_frame() {
    for quality in QUALITIES {
        for coc in [4.0, RADIUS] {
            let image = source(SIDE, LIGHT, LIGHT_SIDE, 1.0);
            let full = render(settings(quality, SIDE, boost()), image, coc).await;
            let mut half = settings(quality, SIDE / 2, boost());
            half.defocus.proxy_scale = Some(0.5);
            let image = source(SIDE / 2, LIGHT / 2, LIGHT_SIDE / 2, 1.0);
            let proxy = render(half, image, coc * 0.5).await;
            let reduced = Array3::from_shape_fn(proxy.dim(), |(y, x, channel)| {
                full.slice(s![2 * y..2 * y + 2, 2 * x..2 * x + 2, channel])
                    .sum()
                    / 4.0
            });
            let total = |image: &Array3<f32>| image.slice(s![.., .., 0]).sum();
            let change = total(&proxy) / total(&reduced) - 1.0;
            assert!(change.abs() < 0.002, "{quality:?} at {coc}: {change}");
            let peak = reduced
                .slice(s![.., .., 0])
                .iter()
                .copied()
                .fold(0.0, f32::max);
            let difference = largest_difference(&proxy, &reduced);
            assert!(
                difference < 0.2 * peak,
                "{quality:?} at {coc}: {difference}"
            );
        }
    }
}
