//! Hardware tests that Fast's exact regions bring it to Accurate at a sharp occlusion edge, and that stripes and ROIs
//! of a Fast frame with exact regions match the whole frame.
use ndarray::{Array2, Array3};

use crate::{
    OpenDefocusRenderer,
    datamodel::{
        Settings, UVector2,
        defocus::DefocusMode,
        render::{Quality, RenderSpecs},
    },
};

/// Frame height in pixels.
const HEIGHT: usize = 128;
/// Frame width in pixels.
const WIDTH: usize = 192;
/// CoC of the background, blurred behind the in-focus disc.
const BACKGROUND_COC: f32 = -12.0;
/// Radius in pixels of the in-focus disc.
const DISC_RADIUS: usize = 30;
/// Largest share of pixels where Fast may differ visibly from Accurate.
const VISIBLE_SHARE: f32 = 0.01;
/// Difference in display-referred 8-bit steps that counts as visible.
const VISIBLE_STEP: f32 = 8.0 / 255.0;
/// Largest difference between a stripe or ROI and the whole frame, which render the same exact blocks with
/// different extents.
const REGION_TOLERANCE: f32 = 1e-4;

/// Returns a textured frame and its CoC: an in-focus disc in front of a blurred background.
fn scene() -> (Array3<f32>, Array2<f32>) {
    let (cy, cx) = (HEIGHT / 2, WIDTH / 2);
    let coc = Array2::from_shape_fn((HEIGHT, WIDTH), |(y, x)| {
        if y.abs_diff(cy).pow(2) + x.abs_diff(cx).pow(2) < DISC_RADIUS.pow(2) {
            0.0
        } else {
            BACKGROUND_COC
        }
    });
    let image = Array3::from_shape_fn((HEIGHT, WIDTH, 4), |(y, x, channel)| {
        if channel == 3 {
            1.0
        } else {
            ((x * 7 + y * 3 + channel * 11) % 23) as f32 / 22.0
        }
    });
    (image, coc)
}

/// Renders the scene at `quality`, whole or only `region` (x, y, z, w) of it.
async fn render(quality: Quality, region: Option<[i32; 4]>) -> Array3<f32> {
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
    settings.defocus.circle_of_confusion.max_size = BACKGROUND_COC.abs();
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let (mut image, coc) = scene();
    let full = glam::IVec4::new(0, 0, WIDTH as i32, HEIGHT as i32);
    let requested = region.map_or(full, glam::IVec4::from_array);
    renderer
        .render_stripe(
            RenderSpecs::from_rects(full, requested),
            settings,
            image.view_mut(),
            Some(coc),
            None,
        )
        .await
        .unwrap();
    image
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// Fast renders the sharp edge of an in-focus disc over a blurred background like Accurate, which the half-size
/// render alone does not, and its stripes and ROIs match the whole frame.
async fn hardware_fast_exact_regions_match_accurate_and_join() {
    let fast = render(Quality::Unified, None).await;
    let accurate = render(Quality::Accurate, None).await;
    let visible = fast
        .iter()
        .zip(accurate.iter())
        .filter(|&(a, b)| (a.clamp(0.0, 1.0) - b.clamp(0.0, 1.0)).abs() > VISIBLE_STEP)
        .count();
    let share = visible as f32 / fast.len() as f32;
    assert!(
        share <= VISIBLE_SHARE,
        "{:.2}% of values differ visibly",
        share * 100.0
    );
    for region in [[0, 40, WIDTH as i32, 88], [50, 20, 150, 100]] {
        let part = render(Quality::Unified, Some(region)).await;
        for y in region[1] as usize..region[3] as usize {
            for x in region[0] as usize..region[2] as usize {
                for channel in 0..4 {
                    let (a, b) = (part[[y, x, channel]], fast[[y, x, channel]]);
                    assert!(
                        (a - b).abs() <= REGION_TOLERANCE,
                        "{region:?} ({x},{y}): {a} != {b}"
                    );
                }
            }
        }
    }
}
