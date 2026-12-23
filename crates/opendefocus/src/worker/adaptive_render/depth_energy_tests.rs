//! Hardware tests that small highlights keep their energy in Depth mode.
use ndarray::{Array2, Array3};

use crate::{
    OpenDefocusRenderer,
    datamodel::{Settings, defocus::DefocusMode, render::Quality},
};

/// Frame height in pixels.
const HEIGHT: usize = 270;
/// Frame width in pixels.
const WIDTH: usize = 480;
/// Depth of every pixel, which puts the whole frame out of focus.
const DEPTH: f32 = 0.55;
/// Focal plane of the render.
const FOCAL_PLANE: f32 = 0.4;
/// Blur size of the render.
const SIZE: f32 = 10.0;
/// Maximum blur size of the render.
const MAX_SIZE: f32 = 30.0;
/// Share of the highlight's alpha that the result may gain or lose.
const ENERGY_TOLERANCE: f32 = 0.01;
/// Peak alpha below which the highlight counts as blurred.
const BLURRED_PEAK: f32 = 0.5;

/// Renders a white `side` x `side` highlight on black in Depth mode with Fast and returns the ratio of the result's
/// alpha total to the input's, and the result's peak alpha.
async fn fast_alpha_ratio(side: usize) -> (f32, f32) {
    let mut settings = Settings::default();
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    let coc = &mut settings.defocus.circle_of_confusion;
    (coc.size, coc.max_size, coc.focal_plane) = (SIZE, MAX_SIZE, FOCAL_PLANE);
    settings.render.set_quality(Quality::Unified);
    settings.render.set_farm_quality(Quality::Unified);
    settings.render.gui = false;
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let mut image = Array3::<f32>::zeros((HEIGHT, WIDTH, 4));
    let (top, left) = (HEIGHT / 2, WIDTH / 2);
    image
        .slice_mut(ndarray::s![top..top + side, left..left + side, ..])
        .fill(1.0);
    let input = (side * side) as f32;
    let depth = Array2::from_elem((HEIGHT, WIDTH), DEPTH);
    renderer
        .render(settings, image.view_mut(), Some(depth), None)
        .await
        .unwrap();
    let alpha = image.index_axis(ndarray::Axis(2), 3);
    (
        alpha.sum() / input,
        alpha.fold(0.0f32, |peak, &value| peak.max(value)),
    )
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// Blurred highlights of 1, 4 and 16 pixels keep their alpha total in Fast's Depth mode, which once doubled it.
async fn hardware_fast_depth_mode_keeps_highlight_energy() {
    for side in [1, 4, 16] {
        let (ratio, peak) = fast_alpha_ratio(side).await;
        assert!(
            peak < BLURRED_PEAK || side == 16,
            "{side}px highlight was not blurred: peak {peak}"
        );
        assert!(
            (ratio - 1.0).abs() <= ENERGY_TOLERANCE,
            "{side}px highlight alpha ratio {ratio}"
        );
    }
}

/// Side of the frame of `transparent_pixel_alpha`.
const SMALL_SIDE: usize = 64;

/// Returns the alpha total of one opaque pixel on a transparent frame rendered with `quality`, every pixel at the
/// direct circle of confusion `coc`.
async fn transparent_pixel_alpha(quality: Quality, coc: f32) -> f32 {
    let mut settings = Settings::default();
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = MAX_SIZE;
    settings.render.set_quality(quality);
    settings.render.set_farm_quality(quality);
    settings.render.gui = false;
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let mut image = Array3::<f32>::zeros((SMALL_SIDE, SMALL_SIDE, 4));
    image
        .slice_mut(ndarray::s![SMALL_SIDE / 2, SMALL_SIDE / 2, ..])
        .fill(1.0);
    let depth = Array2::from_elem((SMALL_SIDE, SMALL_SIDE), coc);
    renderer
        .render(settings, image.view_mut(), Some(depth), None)
        .await
        .unwrap();
    image.index_axis(ndarray::Axis(2), 3).sum()
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// A transparent foreground pixel keeps its alpha total at every blur around the CoC of 1 to 2 px where the local and
/// the front layer share it; Accurate once counted it almost twice there.
async fn hardware_shared_near_pixels_keep_their_alpha() {
    for quality in [Quality::Accurate, Quality::Unified] {
        for coc in [0.8, 1.2, 1.5, 1.8, 1.95, 2.2] {
            let total = transparent_pixel_alpha(quality, coc).await;
            assert!(
                (total - 1.0).abs() <= ENERGY_TOLERANCE,
                "{quality:?}, CoC {coc}: alpha total {total}"
            );
        }
    }
}
