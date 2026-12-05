//! Hardware tests of the error of weighing tree nodes at disc edges in blocks.
use ndarray::Array3;

use super::image_aperture_tests::{NO_EFFECT, SIZE, color, far, largest_difference, near};
use super::scenes::{effect_settings, lens_for, uniform_layers};
use super::{feature, high, runner};
use crate::datamodel::Settings;
use crate::runners::adaptive::AdaptiveLayerPixel;

/// Error an Accurate disc may have, relative to the value of the pixel.
const MAX_RELATIVE_ERROR: f32 = 5e-3;
/// Error from adding up floats in another order.
const EXACT_ERROR: f32 = 1e-5;
/// Index of catseye in `effect_settings`.
const CATSEYE: usize = 0;
/// Index of barndoors in `effect_settings`.
const BARNDOORS: usize = 1;
/// Index of astigmatism in `effect_settings`.
const ASTIGMATISM: usize = 2;
/// Index of axial aberration in `effect_settings`.
const AXIAL: usize = 3;
/// CoC of the tiles for the exact render: below the radius at which the blocks are used.
const SMALL_COC: f32 = 8.0;

/// Settings of `effect` with the lens centred on the frame.
fn centred(effect: usize) -> Settings {
    effect_settings(effect, SIZE, (SIZE.0 as f32 * 0.5, SIZE.1 as f32 * 0.5))
}

/// Gathers layers made by `pixel` with blocks and exactly.
async fn blocks_and_exact(
    settings: &Settings,
    max_radius: f32,
    pixel: impl Fn(usize, usize) -> AdaptiveLayerPixel,
) -> [Array3<f32>; 2] {
    let runner = runner().await;
    let (width, height) = SIZE;
    let source = Array3::from_shape_fn((height, width, 4), |(y, x, c)| color(x, y)[c]);
    let prepared = uniform_layers(SIZE, pixel);
    let lens = lens_for(settings, SIZE, None);
    let mut outputs = Vec::new();
    for coc in [max_radius, SMALL_COC] {
        let features = vec![feature(-coc, coc, 3.0); width.div_ceil(16) * height.div_ceil(16)];
        outputs.push(
            runner
                .gather_adaptive_frame_with_lens(
                    &source,
                    &prepared,
                    &features,
                    max_radius,
                    high(),
                    Some(&lens),
                )
                .await
                .unwrap(),
        );
    }
    outputs.try_into().unwrap()
}

/// Asserts that blocks are used and stay within the error bound on far and near layers of one radius and of a varying
/// radius.
async fn check_blocks(settings: &Settings, radius: f32, case: &str) {
    let slope = |x: usize| radius - 0.02 * x as f32;
    let behind = |x, y, coc| {
        if x + y < 220 {
            near(x, y, coc)
        } else {
            far(x, y, -24.0)
        }
    };
    let scenes = [
        blocks_and_exact(settings, radius, |x, y| far(x, y, -radius)).await,
        blocks_and_exact(settings, radius, |x, y| far(x, y, -slope(x))).await,
        blocks_and_exact(settings, radius, |x, y| behind(x, y, radius)).await,
        blocks_and_exact(settings, radius, |x, y| behind(x, y, slope(x))).await,
    ];
    for (scene, [blocks, exact]) in scenes.iter().enumerate() {
        let error = largest_difference(blocks, exact);
        assert!(
            error <= MAX_RELATIVE_ERROR,
            "{case} radius {radius} scene {scene}: {error}"
        );
        assert!(
            blocks != exact,
            "{case} radius {radius} scene {scene} used no blocks"
        );
    }
}

/// Layers through the lens effects that use blocks.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_disc_edge_blocks_stay_within_the_error_bound() {
    // These close the middle of the discs in the corners, which then read every pixel.
    let mut extreme_barndoors = centred(BARNDOORS);
    extreme_barndoors.non_uniform.barndoors.amount = 2.0;
    extreme_barndoors.non_uniform.barndoors.gamma = 1.0;
    for (settings, case) in [
        (centred(NO_EFFECT), "disc"),
        (centred(CATSEYE), "catseye"),
        (centred(BARNDOORS), "barndoors"),
        (extreme_barndoors, "extreme barndoors"),
        (centred(ASTIGMATISM), "astigmatism"),
        (centred(AXIAL), "axial"),
    ] {
        for radius in [44.0, 64.0] {
            check_blocks(&settings, radius, case).await;
        }
    }
}

/// Astigmatism that tears blocks apart, discs with a tiny axial channel and small discs read every pixel.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_disc_edges_without_blocks_stay_exact() {
    let mut tiny_channel = centred(AXIAL);
    tiny_channel.non_uniform.axial_aberration.amount = 4.0;
    for (settings, coc, case) in [
        (
            effect_settings(ASTIGMATISM, SIZE, (0.5, 0.5)),
            64.0,
            "astigmatism",
        ),
        (tiny_channel, 64.0, "axial channel without radius"),
        (centred(NO_EFFECT), 24.0, "small radius"),
    ] {
        let [blocks, exact] = blocks_and_exact(&settings, 64.0, |x, y| far(x, y, -coc)).await;
        assert!(exact.iter().any(|value| *value != 0.0), "{case} is empty");
        let error = largest_difference(&blocks, &exact);
        assert!(error <= EXACT_ERROR, "{case}: {error}");
    }
}
