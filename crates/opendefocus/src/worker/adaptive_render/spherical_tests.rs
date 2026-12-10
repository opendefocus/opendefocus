//! Hardware tests of spherical aberration: the radial profile in front of and behind focus, energy, agreement of the
//! qualities, and that a disabled effect changes nothing.
use ndarray::{Array2, Array3};

use crate::{
    OpenDefocusRenderer,
    datamodel::{Settings, UVector2, defocus::DefocusMode, render::Quality},
    spherical,
};

/// Frame side in pixels.
const SIDE: usize = 192;
/// Row and column of the light.
const CENTRE: usize = SIDE / 2;
/// Radius of the discs in pixels, well above the radius at which the profile has faded in.
const RADIUS: f32 = 40.0;
/// Peak value of the light.
const LIGHT: f32 = 100.0;
/// Share of the disc radius in which the core is measured, and from which the rim is measured.
const CORE_END: f32 = 0.4;
/// Share of the disc radius from which the rim is measured.
const RIM_START: f32 = 0.9;
/// Largest relative energy change of a lone disc.
const ENERGY_TOLERANCE: f32 = 0.005;
/// Largest relative difference between the qualities in how much the effect changes a ring of the disc. Fast's sampled
/// gather draws a flat disc with a ring noise of up to a tenth of its brightness, which the ratio only partly cancels.
const RING_AGREEMENT: f32 = 0.2;
/// Largest relative error of Fast's core ring against the analytic profile: its sampled gather of a lone pixel has a
/// ring noise of a few percent that the flat render only partly cancels.
const FAST_CORE_TOLERANCE: f32 = 0.12;
/// Largest difference in pixels between the qualities in how far the effect moves the centroid of the disc. Accurate
/// moves it by nothing; Fast's samples of the same disc land 0.1 to 0.2 pixels differently with every change of weights.
const CENTROID_AGREEMENT: f32 = 0.3;

/// How the light is drawn: a single pixel, which Fast scatters, or a block that its gather samples.
#[derive(Clone, Copy, Debug)]
enum Light {
    /// One pixel.
    Pixel,
    /// A square of nine pixels.
    Block,
}

/// Renders a lone `light` on black with a CoC of `coc` everywhere at `quality`, with spherical aberration of `amount`
/// (`None` leaves the effect off), and returns the alpha channel.
async fn render(quality: Quality, light: Light, coc: f32, amount: Option<f32>) -> Array2<f32> {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: SIDE as u32,
        y: SIDE as u32,
    };
    settings.render.gui = false;
    settings.render.set_quality(quality);
    settings.render.set_farm_quality(quality);
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = RADIUS;
    if let Some(amount) = amount {
        settings.non_uniform.spherical_aberration.enable = true;
        settings.non_uniform.spherical_aberration.amount = amount;
    }
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let mut image = Array3::<f32>::zeros((SIDE, SIDE, 4));
    let half = match light {
        Light::Pixel => 0,
        Light::Block => 1,
    };
    let value = LIGHT / ((2 * half + 1) * (2 * half + 1)) as f32;
    image
        .slice_mut(ndarray::s![
            CENTRE - half..=CENTRE + half,
            CENTRE - half..=CENTRE + half,
            ..
        ])
        .fill(value);
    let depth = Array2::from_elem((SIDE, SIDE), coc);
    renderer
        .render(settings, image.view_mut(), Some(depth), None)
        .await
        .unwrap();
    image.index_axis_move(ndarray::Axis(2), 3)
}

/// Returns the mean of `alpha` over the pixels whose distance from the light is between `from` and `to` times `RADIUS`.
fn ring_mean(alpha: &Array2<f32>, from: f32, to: f32) -> f32 {
    let (mut sum, mut count) = (0.0, 0.0);
    for ((y, x), value) in alpha.indexed_iter() {
        let share = (y as f32 - CENTRE as f32).hypot(x as f32 - CENTRE as f32) / RADIUS;
        if (from..to).contains(&share) {
            sum += value;
            count += 1.0;
        }
    }
    sum / count
}

/// Returns the centroid (row, column) of `alpha`.
fn centroid(alpha: &Array2<f32>) -> [f32; 2] {
    let total = alpha.sum();
    let mut sum = [0.0; 2];
    for ((y, x), value) in alpha.indexed_iter() {
        sum[0] += y as f32 * value;
        sum[1] += x as f32 * value;
    }
    sum.map(|value| value / total)
}

/// Returns the mean of the profile of the coefficient `k` over the shares `from` to `to`, weighted by area.
fn expected_mean(k: f32, from: f32, to: f32) -> f32 {
    const STEPS: usize = 2000;
    let (mut sum, mut weight) = (0.0, 0.0);
    for step in 0..STEPS {
        let u = from + (to - from) * (step as f32 + 0.5) / STEPS as f32;
        sum += spherical::profile(u, k) * u;
        weight += u;
    }
    sum / weight
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Behind focus a positive amount draws a bright rim, in front of it a bright core, in both qualities, and the ring
/// means follow the analytic profile.
async fn hardware_spherical_aberration_shapes_the_disc_by_side_of_focus() {
    for quality in [Quality::Accurate, Quality::Unified] {
        for light in [Light::Pixel, Light::Block] {
            for (coc, sign) in [(-RADIUS, -1.0), (RADIUS, 1.0)] {
                let flat = render(quality, light, coc, None).await;
                let alpha = render(quality, light, coc, Some(1.0)).await;
                let k = spherical::SPHERICAL_K_MAX * sign;
                let name = format!("{quality:?} {light:?} coc {coc}");
                let core = ring_mean(&alpha, 0.0, CORE_END) / ring_mean(&flat, 0.0, CORE_END);
                let rim = ring_mean(&alpha, RIM_START, 0.98) / ring_mean(&flat, RIM_START, 0.98);
                let expected_core = expected_mean(k, 0.0, CORE_END);
                let expected_rim = expected_mean(k, RIM_START, 0.98);
                let core_tolerance = if quality == Quality::Accurate {
                    0.08
                } else {
                    FAST_CORE_TOLERANCE
                };
                assert!(
                    (core / expected_core - 1.0).abs() < core_tolerance,
                    "{name}: core {core} expected {expected_core}"
                );
                assert!(
                    (rim / expected_rim - 1.0).abs() < 0.15,
                    "{name}: rim {rim} expected {expected_rim}"
                );
                if sign < 0.0 {
                    assert!(rim > 1.5 * core, "{name}: rim {rim} core {core}");
                } else {
                    assert!(core > 1.05 * rim, "{name}: core {core} rim {rim}");
                }
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A lone disc keeps its energy, behind and in front of focus, at half and full amount, in both qualities.
async fn hardware_spherical_aberration_keeps_the_energy_of_a_disc() {
    for quality in [Quality::Accurate, Quality::Unified] {
        for light in [Light::Pixel, Light::Block] {
            for coc in [-RADIUS, RADIUS] {
                let reference = render(quality, light, coc, None).await.sum();
                for amount in [0.5, -1.0] {
                    let total = render(quality, light, coc, Some(amount)).await.sum();
                    assert!(
                        (total / reference - 1.0).abs() < ENERGY_TOLERANCE,
                        "{quality:?} {light:?} coc {coc} amount {amount}: {total} against {reference}"
                    );
                }
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// What the effect changes agrees between the qualities: the profile along the radius, the centroid and the
/// difference from the plain disc, which Fast already has a share of (soft edge, block centre of a lone pixel).
async fn hardware_spherical_aberration_agrees_between_qualities() {
    const RINGS: [(f32, f32); 5] = [(0.0, 0.2), (0.2, 0.4), (0.4, 0.6), (0.6, 0.8), (0.8, 0.9)];
    for light in [Light::Pixel, Light::Block] {
        for coc in [-RADIUS, RADIUS] {
            let mut change = Vec::new();
            for quality in [Quality::Accurate, Quality::Unified] {
                let flat = render(quality, light, coc, None).await;
                let alpha = render(quality, light, coc, Some(1.0)).await;
                let (before, after) = (centroid(&flat), centroid(&alpha));
                let rings = RINGS
                    .map(|(from, to)| ring_mean(&alpha, from, to) / ring_mean(&flat, from, to));
                change.push((rings, [after[0] - before[0], after[1] - before[1]]));
            }
            let ((accurate, shifted), (fast, fast_shifted)) = (&change[0], &change[1]);
            for (ring, (a, f)) in accurate.iter().zip(fast).enumerate() {
                assert!(
                    (a / f - 1.0).abs() < RING_AGREEMENT,
                    "{light:?} coc {coc} ring {ring}: {a} {f}"
                );
            }
            assert!(
                (shifted[0] - fast_shifted[0]).abs() < CENTROID_AGREEMENT
                    && (shifted[1] - fast_shifted[1]).abs() < CENTROID_AGREEMENT,
                "{light:?} coc {coc}: centroid moves {shifted:?} {fast_shifted:?}"
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A disabled effect, or an enabled one without amount, renders exactly as the lens without it.
async fn hardware_disabled_spherical_aberration_changes_nothing() {
    for quality in [Quality::Accurate, Quality::Unified] {
        for coc in [-RADIUS, RADIUS] {
            let reference = render(quality, Light::Block, coc, None).await;
            let zero = render(quality, Light::Block, coc, Some(0.0)).await;
            assert_eq!(reference, zero, "{quality:?} coc {coc}");
        }
    }
}
