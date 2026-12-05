//! Hardware tests of the error bound for aggregating tree nodes through an image aperture.
use ndarray::Array3;

use super::scenes::{effect_settings, lens_for, uniform_layers};
use super::{feature, high, runner};
use crate::convolve_settings::GlobalFlags;
use crate::renders::resize::{MipmapBuffer, create_mipmaps};
use crate::runners::adaptive::AdaptiveLayerPixel;

/// Frame size (width, height), not a multiple of the tiles the traversal shares.
pub(super) const SIZE: (usize, usize) = (203, 171);
/// Index outside `effect_settings`: no lens effect.
pub(super) const NO_EFFECT: usize = usize::MAX;
/// Error an Accurate pixel may have, relative to its value. Nodes across the disc edge take one CoC and colour, as
/// the blocks of the plain disc do, which moves the pixels on the rim of the disc by up to half their CoC range.
const MAX_RELATIVE_ERROR: f32 = 5e-3;
/// Values below this are compared as if they were this large.
const REFERENCE_FLOOR: f32 = 0.01;
/// Strength of the highlights in the test frame.
const HIGHLIGHT: f32 = 400.0;

/// Frame colour: a smooth slope, grain in one half, and sparse highlights.
pub(super) fn color(x: usize, y: usize) -> [f32; 4] {
    let grain = if x < SIZE.0 / 2 {
        ((x * 7919 + y * 104_729) % 97) as f32 / 970.0
    } else {
        0.0
    };
    let base = 0.2 + 0.003 * x as f32 + grain;
    let light = if x % 61 == 7 && y % 53 == 11 {
        HIGHLIGHT
    } else {
        0.0
    };
    [base + light, 0.5 * base + 0.5 * light, 0.1 + light, 1.0]
}

/// Mip chain of a hexagon with a hard edge, a bright rim and a hole.
fn hexagon(side: usize) -> MipmapBuffer {
    let image = Array3::from_shape_fn((side, side, 4), |(y, x, _)| {
        let half = side as f32 / 2.0;
        let [u, v] = [x, y].map(|at| ((at as f32 + 0.5) / half - 1.0).abs());
        let reach = (0.866 * u + 0.5 * v).max(v) / 0.866;
        if reach >= 1.0 || u.hypot(v) < 0.2 {
            0.0
        } else if reach > 0.9 {
            1.0
        } else {
            0.5
        }
    });
    MipmapBuffer::from_vec(create_mipmaps(&image).unwrap()).unwrap()
}

/// Largest relative error between grouped and exact gathers of layers made by `pixel` with CoC up to `max_radius`,
/// with axial aberration of `axial_amount` unless it is `None`.
async fn largest_error(
    aperture_side: usize,
    max_radius: f32,
    inverse_foreground: bool,
    axial_amount: Option<f32>,
    pixel: impl Fn(usize, usize) -> AdaptiveLayerPixel,
) -> f32 {
    let runner = runner().await;
    let (width, height) = SIZE;
    let source = Array3::from_shape_fn((height, width, 4), |(y, x, c)| color(x, y)[c]);
    let prepared = uniform_layers(SIZE, pixel);
    let features =
        vec![feature(-max_radius, max_radius, 3.0); width.div_ceil(16) * height.div_ceil(16)];
    let aperture = hexagon(aperture_side);
    let mut settings = effect_settings(NO_EFFECT, SIZE, (0.5, 0.5));
    settings.non_uniform.inverse_foreground = inverse_foreground;
    if let Some(amount) = axial_amount {
        settings.non_uniform.axial_aberration.enable = true;
        settings.non_uniform.axial_aberration.amount = amount;
    }
    let mut lens = lens_for(&settings, SIZE, None);
    lens.filter_resolution = glam::UVec2::splat(aperture_side as u32);
    lens.flags &= !GlobalFlags::SIMPLE_DISC.bits();
    let mut exact = lens;
    // The general path without any effect reads every pixel.
    exact.flags |= GlobalFlags::USE_NON_UNIFORM.bits();
    exact.non_uniform_flags = 0;
    let mut outputs = Vec::new();
    for lens in [&lens, &exact] {
        outputs.push(
            runner
                .gather_adaptive_frame_with_aperture(
                    &source,
                    &prepared,
                    &features,
                    max_radius,
                    high(),
                    lens,
                    &aperture,
                )
                .await
                .unwrap(),
        );
    }
    assert_ne!(outputs[0], outputs[1], "no node was aggregated");
    largest_difference(&outputs[0], &outputs[1])
}

/// Largest difference of a pixel of `actual` from `exact`, relative to the value of the pixel.
pub(super) fn largest_difference(actual: &Array3<f32>, exact: &Array3<f32>) -> f32 {
    actual
        .rows()
        .into_iter()
        .zip(exact.rows())
        .map(|(actual, exact)| {
            let scale = exact
                .iter()
                .fold(REFERENCE_FLOOR, |largest, value| largest.max(value.abs()));
            (&actual - &exact)
                .iter()
                .fold(0.0f32, |largest, value| largest.max(value.abs()))
                / scale
        })
        .fold(0.0, f32::max)
}

/// Far layer pixel of the test frame with `coc`.
pub(super) fn far(x: usize, y: usize, coc: f32) -> AdaptiveLayerPixel {
    super::scenes::far_pixel(color(x, y), coc)
}

/// Near layer pixel of the test frame with `coc`, in front of a far layer.
pub(super) fn near(x: usize, y: usize, coc: f32) -> AdaptiveLayerPixel {
    AdaptiveLayerPixel {
        near_rgba: color(x, y),
        near_coc: coc,
        near_valid: 1.0,
        ..far(x, y, -24.0)
    }
}

/// Far layers of one radius, with the aperture minified, at its own scale and magnified, and of a varying radius.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_grouped_far_apertures_stay_within_the_error_bound() {
    for aperture_side in [48, 100, 256] {
        for radius in [24.0, 37.0, 64.0] {
            let error = largest_error(aperture_side, radius, false, None, |x, y| {
                far(x, y, -radius)
            })
            .await;
            assert!(
                error <= MAX_RELATIVE_ERROR,
                "{aperture_side} {radius}: {error}"
            );
        }
    }
    let error = largest_error(100, 64.0, false, None, |x, y| {
        far(x, y, -24.0 - 0.19 * x as f32)
    })
    .await;
    assert!(error <= MAX_RELATIVE_ERROR, "slope: {error}");
}

/// Near layers with a silhouette and a varying radius, also with the aperture turned around.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_grouped_near_apertures_stay_within_the_error_bound() {
    for aperture_side in [48, 100, 256] {
        for inverse_foreground in [false, true] {
            let error = largest_error(aperture_side, 48.0, inverse_foreground, None, |x, y| {
                if x + y < 220 {
                    near(x, y, 30.0 + 0.08 * x as f32)
                } else {
                    far(x, y, -24.0)
                }
            })
            .await;
            assert!(
                error <= MAX_RELATIVE_ERROR,
                "{aperture_side} inverse {inverse_foreground}: {error}"
            );
        }
    }
}

/// Axial aberration with both signs: each channel weighs the groups of its own scale of the aperture, far and near.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_grouped_axial_apertures_stay_within_the_error_bound() {
    for amount in [1.0, -1.0] {
        let error = largest_error(100, 37.0, false, Some(amount), |x, y| far(x, y, -37.0)).await;
        assert!(error <= MAX_RELATIVE_ERROR, "far {amount}: {error}");
        let error = largest_error(100, 48.0, true, Some(amount), |x, y| {
            if x + y < 220 {
                near(x, y, 30.0 + 0.08 * x as f32)
            } else {
                far(x, y, -24.0)
            }
        })
        .await;
        assert!(error <= MAX_RELATIVE_ERROR, "near {amount}: {error}");
    }
}
