//! Hardware tests of the far occlusion: a far surface hides the more blurred far background behind it, while a
//! receding far surface keeps the full reach of its farther parts.
use ndarray::{Array2, Array3};

use crate::runners::adaptive::{AdaptiveLayerPixel, CocPolarity, PreparedLayers};

use super::references::{assert_close, far_reference};
use super::scenes::{effect_settings, far_pixel, lens_for, uniform_layers};
use super::{feature, high, runner};
use crate::AdaptiveSampleBudget;
use crate::datamodel::render::Quality;

/// Frame size (width, height) of the far occlusion scenes.
const SIZE: (usize, usize) = (96, 32);
/// Column where the far surface of the occluder scene ends and the background starts.
const SILHOUETTE: usize = 48;
/// Far `CoC` of the occluding surface, in pixels.
const SURFACE_COC: f32 = 2.0;
/// Far `CoC` of the background behind it, and the largest radius of every scene.
const BACKGROUND_COC: f32 = 24.0;
/// Opaque surface colour.
const SURFACE: [f32; 4] = [0.1, 0.2, 0.3, 1.0];
/// Bright HDR background colour, so that any leak is large.
const BACKGROUND: [f32; 4] = [4.0, 2.0, 1.0, 1.0];
/// Distance in pixels from the silhouette beyond which rays reaching a surface pixel cross only the surface: twice
/// its probe radius.
const HIDDEN_DISTANCE: usize = 8;

/// Index of the axial aberration effect (amount 1.5) in `effect_settings`: its channel radii differ by about a
/// quarter.
const AXIAL_EFFECT: usize = 4;

/// Renders opaque far-only `color` with far `coc` through the exact and the sampled gather.
async fn render_far_layer(
    color: impl Fn(usize, usize) -> [f32; 4],
    coc: impl Fn(usize, usize) -> f32,
) -> (Array3<f32>, [Array3<f32>; 2]) {
    render_far_layer_with_lens(color, coc, None).await
}

/// Renders opaque far-only `color` with far `coc` through the exact and the sampled gather, with the lens `lens`.
async fn render_far_layer_with_lens(
    color: impl Fn(usize, usize) -> [f32; 4],
    coc: impl Fn(usize, usize) -> f32,
    lens: Option<&crate::convolve_settings::ConvolveSettings>,
) -> (Array3<f32>, [Array3<f32>; 2]) {
    let runner = runner().await;
    let (width, height) = SIZE;
    let source = Array3::from_shape_fn((height, width, 4), |(y, x, c)| color(x, y)[c]);
    let prepared: PreparedLayers = uniform_layers(SIZE, |x, y| far_pixel(color(x, y), -coc(x, y)));
    let features =
        vec![feature(-BACKGROUND_COC, 0.0, 2.0); width.div_ceil(16) * height.div_ceil(16)];
    let mut outputs = Vec::new();
    for budget in [high(), AdaptiveSampleBudget::for_quality(Quality::Unified)] {
        outputs.push(
            runner
                .gather_adaptive_frame_with_lens(
                    &source,
                    &prepared,
                    &features,
                    BACKGROUND_COC,
                    budget,
                    lens,
                )
                .await
                .unwrap(),
        );
    }
    let sampled = outputs.pop().unwrap();
    let exact = outputs.pop().unwrap();
    (source, [exact, sampled])
}

/// A slightly blurred far surface in front of a strongly blurred far background (the right edge of the glossy
/// sphere in the bundled `render3d` scene). The rays that reach a surface pixel cross the surface's depth inside a
/// disc of its own `CoC`, so away from the silhouette the background must not show through. A single normalised far
/// gather lets every background disc that reaches a surface pixel bleed into it; in `render3d` that washed out the
/// sphere's rim, and the hand-over from the sharp source to the far gather drew a hard line across it.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_far_surface_hides_the_background_behind_it() {
    let (_, outputs) = render_far_layer(
        |x, _| if x < SILHOUETTE { SURFACE } else { BACKGROUND },
        |x, _| {
            if x < SILHOUETTE {
                SURFACE_COC
            } else {
                BACKGROUND_COC
            }
        },
    )
    .await;
    assert_surface_hides_background(&outputs, SILHOUETTE - HIDDEN_DISTANCE, [1e-4, 1e-2]);
}

/// Far `CoC` of the farther part of a stepped surface, beyond the probe of its nearer part (4 px).
const DEEPER_COC: f32 = 8.0;
/// Largest leak beside the step, before enough of the probe disc is open to look deeper.
const STEP_LEAK: f32 = 1e-2;
/// Column where the nearer part of that surface ends.
const STEP: usize = 28;

/// The occluder scene with a surface that has a step in depth. At the step, a ray to the background crosses the probe
/// of the nearer part over the farther part, which is more blurred than that probe and still in front of the
/// background. It counted as open, and the background showed through as a bright crack along the step.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_step_in_depth_shows_no_background_behind_it() {
    let (_, outputs) = render_far_layer(
        |x, _| if x < SILHOUETTE { SURFACE } else { BACKGROUND },
        |x, _| match x {
            0..STEP => SURFACE_COC,
            STEP..SILHOUETTE => DEEPER_COC,
            _ => BACKGROUND_COC,
        },
    )
    .await;
    assert_surface_hides_background(&outputs, STEP, [STEP_LEAK, 1e-2]);
}

/// Asserts that the exact and the sampled output of the occluder scene show the surface colour in every channel
/// left of column `hidden_end`, away from the frame edge, within `tolerances` (exact, sampled).
fn assert_surface_hides_background(
    outputs: &[Array3<f32>; 2],
    hidden_end: usize,
    tolerances: [f32; 2],
) {
    // The sampled gather reads filtered layers and a sampled probe disc.
    for ((label, tolerance), output) in ["exact", "sampled"].iter().zip(tolerances).zip(outputs) {
        for y in 8..SIZE.1 - 8 {
            for x in 8..hidden_end {
                for (channel, expected) in SURFACE.iter().enumerate() {
                    let actual = output[[y, x, channel]];
                    assert!(
                        (actual - expected).abs() <= tolerance,
                        "{label}: background leaks into the surface at ({x}, {y}) channel {channel}: {actual}"
                    );
                }
            }
        }
    }
}

/// The occluder scene through axial aberration, whose channel radii differ: the hidden background is subtracted
/// with each channel's own aperture weights, so no channel keeps a residue of the background. One weight for every
/// channel (that of alpha) left the other channels' background partly in the gather.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_far_surface_hides_the_background_in_every_channel_with_axial_aberration() {
    let center = (SIZE.0 as f32 * 0.5, SIZE.1 as f32 * 0.5);
    let lens = lens_for(&effect_settings(AXIAL_EFFECT, SIZE, center), SIZE, None);
    let (_, outputs) = render_far_layer_with_lens(
        |x, _| if x < SILHOUETTE { SURFACE } else { BACKGROUND },
        |x, _| {
            if x < SILHOUETTE {
                SURFACE_COC
            } else {
                BACKGROUND_COC
            }
        },
        Some(&lens),
    )
    .await;
    assert_surface_hides_background(&outputs, SILHOUETTE - HIDDEN_DISTANCE, [1e-4, 1e-2]);
}

/// A far surface that recedes steeply (0.75 px of `CoC` per row) is not an occluder: its farther rows lie on the
/// open side of every pixel's probe disc, so the exact gather must still match the unoccluded brute-force far
/// reference. Tolerance 1e-5 relative, as for the other brute-force layer references.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_receding_far_surface_keeps_its_far_reach() {
    let coc = |_: usize, y: usize| (1.5 + 0.75 * (SIZE.1 - 1 - y) as f32).min(BACKGROUND_COC);
    let color = |x: usize, y: usize| {
        let checker = if (x / 4 + y / 2).is_multiple_of(2) {
            0.8
        } else {
            0.2
        };
        [checker, 0.5 * checker, 0.25, 1.0]
    };
    let (_, [exact, _]) = render_far_layer(color, coc).await;
    assert_close(
        &exact,
        &far_reference(SIZE, color, coc),
        1e-5,
        "receding far surface",
    );
}

/// Far `CoC` of the ring between the surface and the background in the ring scene: above the surface's probe radius
/// (twice [`RING_SURFACE_COC`]) but below the `CoC` at which a source is wholly behind it.
const RING_COC: f32 = 9.4;
/// Far `CoC` of the surface in front of the ring.
const RING_SURFACE_COC: f32 = 4.0;
/// Columns of the ring in the ring scene; the background starts at its end.
const RING: std::ops::Range<usize> = 48..52;
/// Colour of the ring: no red, so that channel 0 measures the background alone.
const RING_COLOR: [f32; 4] = [0.0, 0.0, 4.0, 1.0];
/// Largest step in channel 0 (the background alone) between neighbouring surface pixels of the ring scene. The
/// background fades in over the probe radius (8 px) in steps of up to 0.2; a probe that switched from hiding it to
/// hiding nothing as it reached the ring drew a step of about 0.6 at 8 px from the ring.
const RING_MAX_STEP: f32 = 0.3;

/// A far surface in front of a moderately blurred ring and a strongly blurred background behind it (the blue sphere
/// of the bundled `render3d` scene at focal plane 5.44, with the 13.3-deep ring around it). Every occlusion weight is
/// continuous in space, so the surface shows no hard arc where its probe disc first reaches the ring.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_far_occlusion_has_no_step_where_the_probe_reaches_a_ring() {
    let (_, outputs) = render_far_layer(
        |x, _| {
            if x < RING.start {
                SURFACE
            } else if x < RING.end {
                RING_COLOR
            } else {
                BACKGROUND
            }
        },
        |x, _| {
            if x < RING.start {
                RING_SURFACE_COC
            } else if x < RING.end {
                RING_COC
            } else {
                BACKGROUND_COC
            }
        },
    )
    .await;
    for (label, output) in ["exact", "sampled"].iter().zip(&outputs) {
        for y in 8..SIZE.1 - 8 {
            for x in 8..RING.start - 4 {
                let step = (output[[y, x + 1, 0]] - output[[y, x, 0]]).abs();
                assert!(
                    step <= RING_MAX_STEP,
                    "{label}: step {step} between ({x}, {y}) and ({}, {y})",
                    x + 1
                );
            }
        }
    }
}

/// Columns of the blurred foreground strip in the strip scene.
const STRIP: std::ops::Range<usize> = 44..52;
/// Columns of the focused surface that the strip crosses in the strip scene.
const FOCUSED: std::ops::Range<usize> = 24..72;
/// Near `CoC` of the strip and far `CoC` of the background, in pixels.
const STRIP_COC: f32 = 12.0;
/// Colour of the strip.
const STRIP_COLOR: [f32; 4] = [0.8, 0.03, 0.01, 1.0];

/// A blurred foreground strip across a focused surface with a blurred far background behind that surface (the
/// `occlusion` scene). Beside the strip the focused surface lies in the near layer and the background in the far
/// layer under it; under the strip the far layer continues the focused surface. The far occlusion probe of a pixel
/// at the strip's side must not reach into the neighbouring column, where the far layer is the background: that
/// let the background through and drew it as a sharp line along each side of the strip.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_blurred_strip_over_focus_has_no_line_at_its_sides() {
    let runner = runner().await;
    let (width, height) = SIZE;
    let pixel = |x: usize| {
        if STRIP.contains(&x) {
            AdaptiveLayerPixel {
                near_rgba: STRIP_COLOR,
                far_rgba: SURFACE,
                near_coc: STRIP_COC,
                far_coc: 0.0,
                near_valid: 1.0,
                far_valid: 1.0,
            }
        } else if FOCUSED.contains(&x) {
            AdaptiveLayerPixel {
                near_rgba: SURFACE,
                far_rgba: BACKGROUND,
                near_coc: 0.0,
                far_coc: -STRIP_COC,
                near_valid: 1.0,
                far_valid: 1.0,
            }
        } else {
            far_pixel(BACKGROUND, -STRIP_COC)
        }
    };
    let prepared = uniform_layers(SIZE, |x, _| pixel(x));
    let source = Array3::from_shape_fn((height, width, 4), |(_, x, c)| {
        let pixel = pixel(x);
        if pixel.near_valid > 0.0 {
            pixel.near_rgba[c]
        } else {
            pixel.far_rgba[c]
        }
    });
    let features =
        vec![feature(-STRIP_COC, STRIP_COC, 2.0); width.div_ceil(16) * height.div_ceil(16)];
    let output = runner
        .gather_adaptive_frame_with_budget(&source, &prepared, &features, STRIP_COC, high())
        .await
        .unwrap();
    let y = height / 2;
    for x in [STRIP.start, STRIP.end - 1] {
        for channel in 0..3 {
            let (left, here, right) = (
                output[[y, x - 1, channel]],
                output[[y, x, channel]],
                output[[y, x + 1, channel]],
            );
            assert!(
                here >= left.min(right) - 0.02 && here <= left.max(right) + 0.02,
                "line at the strip side x={x} channel {channel}: {left} {here} {right}"
            );
        }
    }
}

/// A blurred slat hides the edge between a focused surface and a blurred background, so that the far surface continued
/// behind it goes out of focus gradually. No column under the slat may be clearly darker than both its neighbours.
/// A nearly sharp far pixel once took the colour of the background past it: green 0.62 between 0.79 and 0.68.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_far_surface_leaving_the_focus_under_a_slat_draws_no_dark_column() {
    let (w, h) = (96usize, 64usize);
    let (slat, focused_end) = (40..53, 59);
    let coc = Array2::from_shape_fn((h, w), |(_, x)| {
        if slat.contains(&x) {
            24.0
        } else if x < focused_end {
            0.0
        } else {
            -12.0
        }
    });
    let source = Array3::from_shape_fn((h, w, 4), |(_, x, c)| match c {
        3 => 1.0,
        1 if !slat.contains(&x) && x < focused_end => 1.2,
        _ => 0.03,
    });
    let runner = runner().await;
    let prepared = runner
        .prepare_adaptive_layers(&source, &coc, 24.0, CocPolarity::PositiveForeground)
        .await
        .unwrap();
    let features = vec![feature(-12.0, 24.0, 2.0); w.div_ceil(16) * h.div_ceil(16)];
    let output = runner
        .gather_adaptive_frame_with_budget(&source, &prepared, &features, 24.0, high())
        .await
        .unwrap();
    let green = |x: usize| output[[h / 2, x, 1]];
    let blurred = |x: &usize| prepared.pixels[h / 2 * w + x].far_coc < -1.0;
    assert!(
        slat.clone().any(|x| blurred(&x)),
        "nothing leaves the focus"
    );
    for x in slat.start + 1..slat.end - 1 {
        let lower = green(x - 1).min(green(x + 1));
        assert!(
            green(x) > lower - 0.03,
            "column {x}: {} beside {} and {}",
            green(x),
            green(x - 1),
            green(x + 1)
        );
    }
}
