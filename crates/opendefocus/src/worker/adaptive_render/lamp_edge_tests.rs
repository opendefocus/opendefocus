//! Hardware tests that the light of a lamp stays inside its disc when what surrounds it is blurred more.
use ndarray::{Array2, Array3, Axis};

use crate::{
    OpenDefocusRenderer,
    datamodel::{Settings, UVector2, defocus::DefocusMode, render::Quality},
};

/// Frame side in pixels.
const SIDE: usize = 320;
/// Centre of the lamp, off the pixel grid so that its edge covers pixels by varying amounts.
const CENTER: (f32, f32) = (160.3, 159.6);
/// Radius of the lamp in pixels.
const LAMP: f32 = 8.3;
/// Light of the lamp, and of what surrounds it.
const LIGHT: [f32; 2] = [100.0, 0.02];
/// Pixels beyond the disc of the lamp over which Fast's filtered samples may soften its edge.
const SOFT_EDGE: f32 = 10.0;
/// Largest light beyond that, as a share of the light in the middle of the disc. An even mix of the blurs at the edge of
/// the lamp reached 0.1.
const LARGEST_LEAK: f32 = 0.02;

/// `CoC` in pixels of a sharp lantern, and of the reeds to its left and the background to its right.
const LANTERN: f32 = 2.0;
/// See [`LANTERN`].
const REEDS: [f32; 2] = [104.0, -6.0];
/// Largest RMS difference between the qualities beside the lantern. With an even mix of the blurs of the lantern and the
/// reeds it was 0.18, and it is 0.02.
const LARGEST_COPIES: f32 = 0.05;

/// Light of a dimmer lamp and of the wall behind it, and their `CoC` in pixels.
const DIM_LIGHT: [f32; 2] = [2.0, 0.1];
/// See [`DIM_LIGHT`].
const DIM_COC: [f32; 2] = [-24.0, -90.0];
/// Largest difference between the qualities beyond the disc of that lamp, as a share of the wall. Mixing the blurs by
/// brightness alone it was 0.076.
const LARGEST_SPECK: f32 = 0.05;

/// Distance of pixel `(x, y)` from the middle of the lamp.
fn distance(x: usize, y: usize) -> f32 {
    (x as f32 - CENTER.0).hypot(y as f32 - CENTER.1)
}

/// Renders in `quality` the red channel of a lamp of the `light` of its own and of its surroundings, for the `CoC` in pixels of the `lamp` and of what lies to the `left`
/// and to the `right` of its middle.
async fn render(
    quality: Quality,
    light: [f32; 2],
    lamp: f32,
    [left, right]: [f32; 2],
) -> Array2<f32> {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: SIDE as u32,
        y: SIDE as u32,
    };
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = left.abs().max(right.abs());
    settings.render.set_quality(quality);
    settings.render.set_farm_quality(quality);
    let mut image = Array3::from_shape_fn((SIDE, SIDE, 4), |(y, x, channel)| {
        let share = (LAMP + 0.5 - distance(x, y)).clamp(0.0, 1.0);
        if channel == 3 {
            1.0
        } else {
            light[0] * share + light[1] * (1.0 - share)
        }
    });
    let coc = Array2::from_shape_fn((SIDE, SIDE), |(y, x)| {
        if distance(x, y) < LAMP + 0.5 {
            lamp
        } else if (x as f32) < CENTER.0 {
            left
        } else {
            right
        }
    });
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    renderer
        .render(settings, image.view_mut(), Some(coc), None)
        .await
        .unwrap();
    image.index_axis_move(Axis(2), 0)
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// Beyond the disc of the lamp is only the background, in both qualities.
async fn hardware_a_lamp_stays_inside_its_disc() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let image = render(quality, LIGHT, -60.0, [-104.0; 2]).await;
        let middle = image[[SIDE / 2, SIDE / 2]];
        let disc = LAMP + 60.0 + SOFT_EDGE;
        let leak = image
            .indexed_iter()
            .filter(|((y, x), _)| distance(*x, *y) > disc)
            .fold(0.0_f32, |leak, (_, value)| leak.max(value - LIGHT[1]));
        assert!(
            leak < LARGEST_LEAK * middle,
            "{quality:?}: {leak} beyond a disc of {middle}"
        );
    }
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// A sharp lantern beside reeds that stand closer to the camera leaves no copies of itself in Unified.
async fn hardware_a_lantern_is_not_copied_beside_blurred_reeds() {
    let [accurate, unified] = [
        render(Quality::Accurate, LIGHT, LANTERN, REEDS).await,
        render(Quality::Unified, LIGHT, LANTERN, REEDS).await,
    ];
    let disc = LAMP + LANTERN + SOFT_EDGE;
    let squares: f32 = (unified - accurate)
        .indexed_iter()
        .filter(|((y, x), _)| distance(*x, *y) > disc)
        .map(|(_, difference)| difference * difference)
        .sum();
    let error = (squares / (SIDE * SIDE) as f32).sqrt();
    assert!(
        error < LARGEST_COPIES,
        "{error} beside the disc of the lantern"
    );
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// A lamp that is blurred less than the wall behind it leaves no specks on the wall around its disc.
async fn hardware_a_dim_lamp_draws_no_specks_around_its_disc() {
    let [lamp, wall] = DIM_COC;
    let [accurate, unified] = [
        render(Quality::Accurate, DIM_LIGHT, lamp, [wall; 2]).await,
        render(Quality::Unified, DIM_LIGHT, lamp, [wall; 2]).await,
    ];
    let disc = LAMP - lamp + SOFT_EDGE;
    let speck = (unified - accurate)
        .indexed_iter()
        .filter(|((y, x), _)| distance(*x, *y) > disc)
        .fold(0.0_f32, |speck, (_, difference)| {
            speck.max(difference.abs())
        });
    assert!(
        speck < LARGEST_SPECK * DIM_LIGHT[1],
        "{speck} beyond the disc of the lamp"
    );
}
