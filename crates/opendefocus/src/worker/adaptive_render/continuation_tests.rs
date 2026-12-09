//! Hardware test that Accurate's background continuation behind a defocused near layer ends without a step.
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
