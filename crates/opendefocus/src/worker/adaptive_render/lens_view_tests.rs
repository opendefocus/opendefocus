//! Hardware tests of the bokeh view and the bokeh grid.
use ndarray::{Array2, Array3, ArrayView3, s};

use super::post_tests::{self, PARITY_TOLERANCE, check_roi_matches_full_frame, render_full};
use crate::{
    OpenDefocusRenderer,
    datamodel::{
        IVector4, Settings, UVector2, Vector2,
        circle_of_confusion::CameraData,
        defocus::DefocusMode,
        render::{FilterMode, Quality, ResultMode},
    },
    error::Error,
    view::Grid,
};

/// Frame size in pixels (rows, columns).
const FRAME: [usize; 2] = [270, 480];
/// Blur radius in pixels, which fits the grid of the frame.
const RADIUS: f32 = 18.0;
/// Half the side in pixels of the square around a point that is compared.
const REACH: usize = 26;
/// Largest difference of a disc of the grid from the same light on its own, as a share of the brightness of a disc.
const TOLERANCE: f32 = 2.0e-3;

/// Lens effects that change a disc across the frame.
const EFFECTS: [(&str, fn(&mut Settings)); 10] = [
    ("none", |_| {}),
    ("catseye", |s| s.non_uniform.catseye.enable = true),
    ("barndoors", |s| {
        s.non_uniform.barndoors.enable = true;
        s.non_uniform.barndoors.left = 40.0;
    }),
    ("astigmatism", |s| s.non_uniform.astigmatism.enable = true),
    ("axial aberration", |s| {
        s.non_uniform.axial_aberration.enable = true;
    }),
    ("spherical aberration", |s| {
        s.non_uniform.spherical_aberration.enable = true;
    }),
    ("coma", |s| s.non_uniform.coma.enable = true),
    ("shimmer", |s| s.non_uniform.shimmer.enable = true),
    ("field curvature", |s| {
        s.non_uniform.field_curvature.enable = true;
    }),
    ("focus tilt", |s| s.non_uniform.focus_tilt.enable = true),
];

/// Returns settings of a grid at `quality` in Depth mode, in front of focus or behind it.
fn grid(quality: Quality, in_front: bool) -> Settings {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: FRAME[1] as u32,
        y: FRAME[0] as u32,
    };
    settings.render.set_quality(quality);
    settings.render.set_farm_quality(quality);
    settings.render.set_result_mode(ResultMode::BokehGrid);
    settings.render.bokeh_grid_in_front = in_front;
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.circle_of_confusion.max_size = RADIUS;
    settings
}

/// Renders `settings` over an image that only a normal render reads, with the CoC `coc` everywhere where one is given.
async fn render(mut settings: Settings, mut image: Array3<f32>, coc: Option<f32>) -> Array3<f32> {
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let depth = coc.map(|coc| Array2::from_elem((FRAME[0], FRAME[1]), coc));
    renderer
        .render(settings, image.view_mut(), depth, None)
        .await
        .unwrap();
    image
}

/// Returns the square around the point (x, y).
fn around(image: &Array3<f32>, [x, y]: [i32; 2]) -> ArrayView3<'_, f32> {
    let (x, y) = (x as usize, y as usize);
    image.slice(s![
        y - REACH..=y + REACH,
        x.saturating_sub(REACH)..(x + REACH + 1).min(FRAME[1]),
        ..
    ])
}

/// Returns the largest difference between two images.
fn largest_difference(a: &ArrayView3<'_, f32>, b: &ArrayView3<'_, f32>) -> f32 {
    (a - b)
        .iter()
        .fold(0.0, |worst, value| value.abs().max(worst))
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Every disc of the grid is what a normal render makes of one light at its place, for each effect and on both sides.
async fn hardware_grid_discs_are_those_of_a_normal_render() {
    let noise = Array3::from_shape_fn((FRAME[0], FRAME[1], 4), |(y, x, c)| {
        ((x * y + c) % 7) as f32
    });
    for quality in [Quality::Accurate, Quality::Unified] {
        for (in_front, coc) in [(false, -RADIUS), (true, RADIUS)] {
            for (name, effect) in EFFECTS {
                let mut settings = grid(quality, in_front);
                effect(&mut settings);
                let discs = render(settings.clone(), noise.clone(), None).await;
                let grid = Grid::new(&settings);
                let positions: Vec<_> = grid.positions().collect();
                // A corner, the middle and a point between.
                for at in [positions[0], positions[22], positions[33]] {
                    let mut shot = settings.clone();
                    shot.render.set_result_mode(ResultMode::Result);
                    shot.defocus.use_direct_math = true;
                    let mut light = Array3::zeros((FRAME[0], FRAME[1], 4));
                    light.slice_mut(s![.., .., 3]).fill(1.0);
                    light
                        .slice_mut(s![at[1] as usize, at[0] as usize, ..3])
                        .fill(1000.0);
                    let mut alone = render(shot, light, Some(coc)).await;
                    let (expected, drawn) = (around(&alone, at), around(&discs, at));
                    let scale =
                        drawn.slice(s![.., .., ..3]).sum() / expected.slice(s![.., .., ..3]).sum();
                    alone.slice_mut(s![.., .., ..3]).mapv_inplace(|v| v * scale);
                    let error = largest_difference(&around(&discs, at), &around(&alone, at));
                    let brightest = around(&discs, at).fold(0.0_f32, |a, b| a.max(*b));
                    assert!(brightest > 0.3, "{name} {quality:?}: {brightest} at {at:?}");
                    assert!(
                        error < TOLERANCE * brightest,
                        "{name} {quality:?} front {in_front} at {at:?}: {error} of {brightest}"
                    );
                }
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Without lens effects every disc is the same, and as bright at each size, in 2D and in Depth mode.
async fn hardware_plain_grid_discs_are_alike() {
    for quality in [Quality::Accurate, Quality::Unified] {
        for mode in [DefocusMode::Twod, DefocusMode::Depth] {
            for size in [8.0, RADIUS, 500.0] {
                let mut settings = grid(quality, false);
                settings.defocus.set_defocus_mode(mode);
                settings.defocus.circle_of_confusion.size = size;
                settings.defocus.circle_of_confusion.max_size = size;
                let positions: Vec<_> = Grid::new(&settings).positions().collect();
                let image = render(settings, Array3::zeros((FRAME[0], FRAME[1], 4)), None).await;
                let middle = around(&image, positions[22]);
                let bright = middle[[REACH, REACH, 0]];
                assert!((bright - 0.4).abs() < 0.02, "{quality:?} {size}: {bright}");
                for at in &positions {
                    let error = largest_difference(&around(&image, *at), &middle);
                    assert!(error < 0.01, "{quality:?} {mode:?} {size} {at:?}: {error}");
                }
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Regions of both views match the full frame.
async fn hardware_lens_view_regions_match_the_full_frame() {
    for view in [ResultMode::BokehGrid, ResultMode::Bokeh] {
        for quality in [Quality::Accurate, Quality::Unified] {
            let mut settings = post_tests::settings(quality);
            settings.defocus.circle_of_confusion.size = 40.0;
            settings.render.set_result_mode(view);
            settings.render.center = Vector2 {
                x: post_tests::WIDTH as f32 / 2.0,
                y: post_tests::HEIGHT as f32 / 2.0,
            };
            settings.non_uniform.catseye.enable = true;
            settings.non_uniform.field_curvature.enable = true;
            settings.post.bloom.enable = true;
            let requested = IVector4 {
                x: 100,
                y: 60,
                z: 500,
                w: 420,
            };
            check_roi_matches_full_frame(
                &settings,
                quality,
                &post_tests::scene(),
                requested,
                PARITY_TOLERANCE,
            )
            .await;
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// The bokeh view draws the shape of every filter in the middle of the frame: the generated one as the filter preview
/// does, an even disc for the simple filter, and a connected image in its own proportions.
async fn hardware_the_bokeh_view_shows_the_shape() {
    let (width, height) = (post_tests::WIDTH, post_tests::HEIGHT);
    let side = (height as f32 * 0.9) as usize;
    let mut settings = post_tests::settings(Quality::Unified);
    settings.render.set_result_mode(ResultMode::Bokeh);
    settings.bokeh.angle = 20.0;
    settings.render.filter.mode = FilterMode::BokehCreator.into();
    let mut preview = settings.clone();
    preview.render.filter.preview = true;
    let shape = render_full(&preview, &Array3::zeros((side, side, 4))).await;
    let view = render_full(&settings, &post_tests::scene()).await;
    let (top, left) = ((height - side) / 2, (width - side) / 2);
    let middle = view.slice(s![top..top + side, left..left + side, ..]);
    assert!(shape.sum() > 1.0);
    assert_eq!(middle, shape);
    assert_eq!(view.slice(s![.., ..left, ..]).sum(), 0.0);

    settings.render.filter.mode = FilterMode::Simple.into();
    let disc = render_full(&settings, &post_tests::scene()).await;
    assert!((disc[[height / 2, width / 2, 3]] - 1.0).abs() < 1.0e-6);
    let radius = (disc.slice(s![.., .., 3]).sum() / core::f32::consts::PI).sqrt();
    assert!((radius - side as f32 / 2.0).abs() < 4.0, "{radius}");

    settings.render.filter.mode = FilterMode::Image.into();
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let missing = renderer
        .render(settings.clone(), post_tests::scene().view_mut(), None, None)
        .await;
    assert!(matches!(missing, Err(Error::NoFilterProvided)));
    let mut image = post_tests::scene();
    let filter = Array3::from_elem((20, 40, 4), 0.5);
    renderer
        .render(settings, image.view_mut(), None, Some(filter))
        .await
        .unwrap();
    let (wide, high) = (width as f32 * 0.9, width as f32 * 0.45);
    let covered = image.slice(s![.., .., 0]).sum() / 0.5;
    assert!((covered / (wide * high) - 1.0).abs() < 0.01, "{covered}");
    assert!((image[[height / 2, width / 2, 0]] - 0.5).abs() < 1.0e-3);
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// The grid shows the iris at the f-stop of the camera, though no depth map gives the blur.
async fn hardware_the_grid_follows_the_iris() {
    let mut images = Vec::new();
    for f_stop in [1.4, 5.6] {
        let mut settings = grid(Quality::Accurate, false);
        settings.non_uniform.catseye.enable = true;
        settings.defocus.camera_max_size = RADIUS;
        settings.defocus.iris.enable = true;
        settings.defocus.circle_of_confusion.camera_data = Some(CameraData {
            f_stop,
            ..CameraData::default()
        });
        images.push(render(settings, Array3::zeros((FRAME[0], FRAME[1], 4)), None).await);
    }
    let corner = Grid::new(&grid(Quality::Accurate, false))
        .positions()
        .next()
        .unwrap();
    let lit = |image: &Array3<f32>| {
        around(image, corner)
            .slice(s![.., .., 0])
            .iter()
            .filter(|value| **value > 0.3)
            .count()
    };
    let (wide_open, stopped_down) = (lit(&images[0]), lit(&images[1]));
    assert!(
        wide_open * 10 < stopped_down * 9,
        "{wide_open} pixels wide open, {stopped_down} stopped down"
    );
}
