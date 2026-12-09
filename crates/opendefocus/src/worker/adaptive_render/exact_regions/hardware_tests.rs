//! Hardware tests that Fast's exact regions bring it to Accurate at a sharp occlusion edge, and that stripes and ROIs
//! of a Fast frame with exact regions match the whole frame, and that a small blur keeps a point in place.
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

/// CoC of the point scene, too small a disc for the half-size render.
const POINT_COC: f32 = 3.0;
/// Position `(y, x)` of the point, on an even pixel, so that a half-size render would move it to its 2x2 block's centre.
const POINT: (usize, usize) = (52, 20);
/// Largest distance in pixels of the blurred point's centroid from the point.
const CENTROID_TOLERANCE: f64 = 0.1;

/// Renders the scene at `quality`, whole or only `region` (x, y, z, w) of it.
async fn render(quality: Quality, region: Option<[i32; 4]>) -> Array3<f32> {
    let (image, coc) = scene();
    render_frame(quality, region, image, coc, BACKGROUND_COC.abs()).await
}

/// Renders `image` with the CoC `coc` and largest CoC `max_size` at `quality`, whole or only `region` (x, y, z, w)
/// of it.
async fn render_frame(
    quality: Quality,
    region: Option<[i32; 4]>,
    mut image: Array3<f32>,
    coc: Array2<f32>,
    max_size: f32,
) -> Array3<f32> {
    let (height, width, _) = image.dim();
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: width as u32,
        y: height as u32,
    };
    settings.render.gui = false;
    settings.render.set_quality(quality);
    settings.render.set_farm_quality(quality);
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = max_size;
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let full = glam::IVec4::new(0, 0, width as i32, height as i32);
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

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// A single pixel blurred by a few pixels stays where it is in Fast, as in Accurate. The half-size render moved it to
/// the centre of its 2x2 block, half a pixel off on both axes.
async fn hardware_fast_keeps_a_slightly_blurred_point_in_place() {
    let mut image = Array3::zeros((HEIGHT, WIDTH, 4));
    for channel in 0..4 {
        image[[POINT.0, POINT.1, channel]] = 1.0;
    }
    let coc = Array2::from_elem((HEIGHT, WIDTH), POINT_COC);
    let fast = render_frame(Quality::Unified, None, image, coc, POINT_COC).await;
    let (mut energy, mut y, mut x) = (0.0_f64, 0.0_f64, 0.0_f64);
    for ((py, px, channel), &value) in fast.indexed_iter() {
        if channel == 0 {
            energy += f64::from(value);
            y += f64::from(value) * py as f64;
            x += f64::from(value) * px as f64;
        }
    }
    let centroid = (y / energy - POINT.0 as f64, x / energy - POINT.1 as f64);
    assert!(
        centroid.0.abs() <= CENTROID_TOLERANCE && centroid.1.abs() <= CENTROID_TOLERANCE,
        "centroid off by {centroid:?}"
    );
}
