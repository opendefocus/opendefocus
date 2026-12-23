//! Hardware tests of the background continued behind a defocused near layer: it ends without a step, and it continues
//! surfaces on both sides of the focus alike.
use ndarray::{Array2, Array3, s};

use crate::{
    OpenDefocusRenderer,
    datamodel::{Settings, UVector2, defocus::DefocusMode, render::Quality},
};

/// Frame height in pixels.
const HEIGHT: usize = 128;
/// Frame width in pixels.
const WIDTH: usize = 192;
/// Rows of the semi-transparent strip along the top edge.
const STRIP_ROWS: usize = 3;
/// Alpha of the strip.
const STRIP_ALPHA: f32 = 0.65;
/// First column of the far half; the strip is near left of it.
const FAR_FROM: usize = 96;
/// CoC of the near half.
const NEAR_COC: f32 = 24.0;
/// CoC of the far half.
const FAR_COC: f32 = -12.0;
/// Largest alpha difference between neighbouring pixels of the strip's blur in the near half. The blur of 24 px
/// changes by about 0.03 per pixel there; the continuation once ended in a step of 0.53.
const MAX_STEP: f32 = 0.05;

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// A thin strip that is near on the left and far on the right: behind the near part the far strip continues up to
/// its reach, and seen through the blurred near strip that continuation must fade out rather than end in a line.
async fn hardware_continuation_fades_out_behind_a_thin_near_layer() {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: WIDTH as u32,
        y: HEIGHT as u32,
    };
    settings.render.gui = false;
    settings.render.set_quality(Quality::Accurate);
    settings.render.set_farm_quality(Quality::Accurate);
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = NEAR_COC;
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let mut image = Array3::<f32>::zeros((HEIGHT, WIDTH, 4));
    image.slice_mut(s![..STRIP_ROWS, .., 0]).fill(STRIP_ALPHA);
    image.slice_mut(s![..STRIP_ROWS, .., 3]).fill(STRIP_ALPHA);
    let coc = Array2::from_shape_fn((HEIGHT, WIDTH), |(_, x)| {
        if x < FAR_FROM { NEAR_COC } else { FAR_COC }
    });
    renderer
        .render(settings, image.view_mut(), Some(coc), None)
        .await
        .unwrap();
    for y in 0..STRIP_ROWS {
        for x in 1..FAR_FROM {
            let step = (image[[y, x, 3]] - image[[y, x - 1, 3]]).abs();
            assert!(step < MAX_STEP, "alpha step {step} at ({x},{y})");
        }
    }
}

/// Column of the silhouette between the blurred surface on the left and the one behind it.
const SILHOUETTE: usize = 96;
/// Value of the blurred surface.
const FRONT_VALUE: f32 = 0.02;
/// Value of the surface behind it.
const BEHIND_VALUE: f32 = 0.5;
/// Largest difference that the side of the focus may make beside the silhouette, where the continuation of a surface
/// on the near side was once missing, which made a step of 0.24.
const SIDE_TOLERANCE: f32 = 0.005;

/// Renders a surface with a CoC of [`NEAR_COC`] in front of one with a CoC of `behind` at `quality`, and returns the
/// middle row.
async fn render_behind(quality: Quality, behind: f32) -> Vec<f32> {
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
    settings.defocus.circle_of_confusion.max_size = NEAR_COC;
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let in_front = |x: usize| x < SILHOUETTE;
    let mut image = Array3::from_shape_fn((HEIGHT, WIDTH, 4), |(_, x, channel)| match channel {
        3 => 1.0,
        _ if in_front(x) => FRONT_VALUE,
        _ => BEHIND_VALUE,
    });
    let coc = Array2::from_shape_fn(
        (HEIGHT, WIDTH),
        |(_, x)| {
            if in_front(x) { NEAR_COC } else { behind }
        },
    );
    renderer
        .render(settings, image.view_mut(), Some(coc), None)
        .await
        .unwrap();
    image.slice(s![HEIGHT / 2, .., 0]).to_vec()
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// A surface that a focus pull brings from just behind the focus to just in front of it continues behind a blurred
/// silhouette all the same.
async fn hardware_continuation_does_not_depend_on_the_side_of_the_focus() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let expected = render_behind(quality, -0.3).await;
        for behind in [0.0, 0.1, 0.3, 0.6, 1.0] {
            let row = render_behind(quality, behind).await;
            for (x, (value, expected)) in row.iter().zip(&expected).enumerate() {
                assert!(
                    (value - expected).abs() < SIDE_TOLERANCE,
                    "{quality:?} CoC {behind}: {value} at column {x}, {expected} behind the focus"
                );
            }
        }
    }
}
