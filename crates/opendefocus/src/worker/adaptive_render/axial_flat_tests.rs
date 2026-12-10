//! Hardware test that axial aberration keeps a uniform surface's colour as it crosses the focal plane.
use ndarray::{Array2, Array3};

use crate::{
    OpenDefocusRenderer,
    datamodel::{Settings, UVector2, defocus::DefocusMode, render::Quality},
};

/// Frame height in pixels; the CoC ramps over it.
const HEIGHT: usize = 128;
/// Frame width in pixels.
const WIDTH: usize = 96;
/// CoC of the top row, in front of the focal plane; the bottom row has its negative.
const RAMP_COC: f32 = 16.0;
/// Grey of the source in every channel.
const GREY: f32 = 0.4;
/// Pixels next to the frame edge that the check skips.
const BORDER: usize = 16;
/// Largest relative error of any channel. The axial channels lost up to 17 % in front of the focal plane.
const TOLERANCE: f32 = 0.01;

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// A grey surface whose CoC ramps through focus stays grey in every channel with axial aberration, in both qualities.
async fn hardware_axial_aberration_keeps_a_uniform_surface_grey() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let mut settings = Settings::default();
        settings.render.resolution = UVector2 {
            x: WIDTH as u32,
            y: HEIGHT as u32,
        };
        settings.render.gui = false;
        settings.render.set_quality(quality);
        settings.render.set_farm_quality(quality);
        settings.defocus.set_defocus_mode(DefocusMode::Depth);
        settings.defocus.use_direct_math = true;
        settings.defocus.circle_of_confusion.max_size = RAMP_COC;
        settings.non_uniform.axial_aberration.enable = true;
        let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
        let mut image =
            Array3::from_shape_fn(
                (HEIGHT, WIDTH, 4),
                |(_, _, channel)| {
                    if channel == 3 { 1.0 } else { GREY }
                },
            );
        let coc = Array2::from_shape_fn((HEIGHT, WIDTH), |(y, _)| {
            RAMP_COC * (1.0 - 2.0 * y as f32 / (HEIGHT - 1) as f32)
        });
        renderer
            .render(settings, image.view_mut(), Some(coc), None)
            .await
            .unwrap();
        for y in BORDER..HEIGHT - BORDER {
            for x in BORDER..WIDTH - BORDER {
                for channel in 0..3 {
                    let error = (image[[y, x, channel]] - GREY).abs() / GREY;
                    assert!(
                        error < TOLERANCE,
                        "{quality:?}: channel {channel} at ({x},{y}) is {}",
                        image[[y, x, channel]]
                    );
                }
            }
        }
    }
}
