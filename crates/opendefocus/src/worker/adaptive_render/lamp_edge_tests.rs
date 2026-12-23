//! Hardware test that the light of a blurred lamp stays inside its disc when the background behind it is blurred more.
use ndarray::{Array2, Array3};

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
/// Light of the lamp, and of the background.
const LIGHT: [f32; 2] = [100.0, 0.02];
/// `CoC` of the lamp and of the background in pixels.
const COC: [f32; 2] = [-60.0, -104.0];
/// Pixels beyond the disc of the lamp over which Fast's filtered samples may soften its edge.
const SOFT_EDGE: f32 = 10.0;
/// Largest light beyond that, as a share of the light in the middle of the disc. An even mix of the blurs at the edge of
/// the lamp reached 0.1.
const LARGEST_LEAK: f32 = 0.02;

/// Distance of pixel `(x, y)` from the middle of the lamp.
fn distance(x: usize, y: usize) -> f32 {
    (x as f32 - CENTER.0).hypot(y as f32 - CENTER.1)
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// Beyond the disc of the lamp is only the background, in both qualities.
async fn hardware_a_lamp_stays_inside_its_disc() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let mut settings = Settings::default();
        settings.render.resolution = UVector2 {
            x: SIDE as u32,
            y: SIDE as u32,
        };
        settings.defocus.set_defocus_mode(DefocusMode::Depth);
        settings.defocus.use_direct_math = true;
        settings.defocus.circle_of_confusion.max_size = -COC[1];
        settings.render.set_quality(quality);
        settings.render.set_farm_quality(quality);
        let mut image = Array3::from_shape_fn((SIDE, SIDE, 4), |(y, x, channel)| {
            let share = (LAMP + 0.5 - distance(x, y)).clamp(0.0, 1.0);
            if channel == 3 {
                1.0
            } else {
                LIGHT[0] * share + LIGHT[1] * (1.0 - share)
            }
        });
        let coc = Array2::from_shape_fn((SIDE, SIDE), |(y, x)| {
            COC[usize::from(distance(x, y) >= LAMP + 0.5)]
        });
        let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
        renderer
            .render(settings, image.view_mut(), Some(coc), None)
            .await
            .unwrap();
        let middle = image[[SIDE / 2, SIDE / 2, 0]];
        let disc = LAMP - COC[0] + SOFT_EDGE;
        let leak = image
            .indexed_iter()
            .filter(|((y, x, channel), _)| *channel == 0 && distance(*x, *y) > disc)
            .fold(0.0_f32, |leak, (_, value)| leak.max(value - LIGHT[1]));
        assert!(
            leak < LARGEST_LEAK * middle,
            "{quality:?}: {leak} beyond a disc of {middle}"
        );
    }
}
