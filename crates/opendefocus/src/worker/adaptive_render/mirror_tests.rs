//! Hardware test that the effects that cut a disc cut it from the other side in front of focus.
use ndarray::{Array2, Array3, s};

use crate::{
    OpenDefocusRenderer,
    datamodel::{Settings, UVector2, defocus::DefocusMode, render::Quality},
};

/// Width of the frame in pixels.
const WIDTH: usize = 480;
/// Height of the frame in pixels.
const HEIGHT: usize = 270;
/// Column and row of the light, near the left edge at half height.
const LIGHT: (usize, usize) = (53, 135);
/// Blur radius in pixels.
const RADIUS: f32 = 30.0;
/// Largest difference between the shifts of the two discs, as a share of the shift. Barndoors cut by where a pixel lies
/// in the frame, which differs a little between the two sides of the light.
const TOLERANCE: f32 = 0.12;

/// Returns how far the light moves to the right, in pixels, when a frame at the depth `coc` is rendered.
async fn shift(mut settings: Settings, coc: f32, quality: Quality) -> f32 {
    settings.render.resolution = UVector2 {
        x: WIDTH as u32,
        y: HEIGHT as u32,
    };
    settings.render.set_quality(quality);
    settings.render.set_farm_quality(quality);
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = RADIUS;
    let mut image = Array3::zeros((HEIGHT, WIDTH, 4));
    image
        .slice_mut(s![LIGHT.1, LIGHT.0, ..])
        .assign(&ndarray::arr1(&[1000.0, 1000.0, 1000.0, 1.0]));
    let depth = Array2::from_elem((HEIGHT, WIDTH), coc);
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    renderer
        .render(settings, image.view_mut(), Some(depth), None)
        .await
        .unwrap();
    let (mut sum, mut moment) = (0.0, 0.0);
    for ((_, x), &value) in image.slice(s![.., .., 0]).indexed_iter() {
        sum += value;
        moment += value * x as f32;
    }
    moment / sum - LIGHT.0 as f32
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// Light rays cross in the focus, so the same edge of the lens cuts a disc in front of focus from the other side. With
/// Inverse Foreground off, of all effects or of the one, both discs are cut from the same side.
async fn hardware_cuts_are_mirrored_in_front_of_focus() {
    let mut catseye = Settings::default();
    catseye.non_uniform.catseye.enable = true;
    catseye.non_uniform.catseye.amount = 0.8;
    let mut barndoors = Settings::default();
    barndoors.non_uniform.barndoors.enable = true;
    barndoors.non_uniform.barndoors.amount = 1.0;
    barndoors.non_uniform.barndoors.left = 30.0;
    for (name, settings) in [("catseye", catseye), ("barndoors", barndoors)] {
        for quality in [Quality::Accurate, Quality::Unified] {
            let behind = shift(settings.clone(), -RADIUS, quality).await;
            assert!(behind.abs() > 3.0, "{name} {quality:?}: {behind}");
            let front = shift(settings.clone(), RADIUS, quality).await;
            assert!(
                (behind + front).abs() < TOLERANCE * behind.abs(),
                "{name} {quality:?}: {behind} and {front}"
            );
            let mut all_off = settings.clone();
            all_off.non_uniform.inverse_foreground = false;
            let mut own_off = settings.clone();
            own_off.non_uniform.catseye.inverse_foreground = false;
            own_off.non_uniform.barndoors.inverse_foreground = false;
            for off in [all_off, own_off] {
                let front = shift(off, RADIUS, quality).await;
                assert!(
                    (behind - front).abs() < TOLERANCE * behind.abs(),
                    "{name} {quality:?}, not mirrored: {behind} and {front}"
                );
            }
        }
    }
}
