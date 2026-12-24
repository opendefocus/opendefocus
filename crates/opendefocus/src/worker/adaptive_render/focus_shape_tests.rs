//! Hardware tests of field curvature and focus tilt: the size of discs over the frame, a flat plane that crosses the focus, regions and
//! the focal-plane preview.
use ndarray::{Array2, Array3, s};

use super::post_tests::{
    HEIGHT, PARITY_TOLERANCE, WIDTH, check_roi_matches_full_frame, render_full, scene,
    settings as flat_settings,
};
use crate::{
    OpenDefocusRenderer, adaptive_coc_from_owned_depth,
    datamodel::{
        IVector4, Settings,
        circle_of_confusion::Math,
        defocus::DefocusMode,
        render::{Quality, ResultMode},
    },
};

/// Blur radius at the lens centre in pixels.
const SIZE: f32 = 12.0;
/// Lights (x, y): the lens centre, halfway and close to two corners, clear of each other and of the frame edge.
const LIGHTS: [(usize, usize); 4] = [(512, 384), (300, 260), (90, 90), (930, 670)];
/// Largest difference in pixels between the measured and the expected radius of a disc.
const RADIUS_TOLERANCE: f32 = 0.25;
/// Both qualities.
const QUALITIES: [Quality; 2] = [Quality::Accurate, Quality::Unified];

/// Settings of a 2D render at `quality` with curvature of `amount`.
fn settings(quality: Quality, amount: f32) -> Settings {
    let mut settings = flat_settings(quality);
    settings.defocus.circle_of_confusion.size = SIZE;
    settings.non_uniform.field_curvature.enable = true;
    settings.non_uniform.field_curvature.amount = amount;
    settings
}

/// Returns the squared distance of a pixel from the frame centre over the half diagonal.
fn squared_height(x: usize, y: usize) -> f32 {
    let across = x as f32 + 0.5 - WIDTH as f32 / 2.0;
    let down = y as f32 + 0.5 - HEIGHT as f32 / 2.0;
    (across * across + down * down) * 4.0 / (WIDTH * WIDTH + HEIGHT * HEIGHT) as f32
}

/// Returns the radius of the even disc around (`x`, `y`) that spreads as wide as the light there.
fn disc_radius(image: &Array3<f32>, (x, y): (usize, usize)) -> f32 {
    let reach = 45;
    let window = image.slice(s![y - reach..=y + reach, x - reach..=x + reach, 0]);
    let mut sums = [0.0f64; 4];
    for ((row, column), &value) in window.indexed_iter() {
        let (value, column, row) = (f64::from(value), column as f64, row as f64);
        sums[0] += value;
        sums[1] += value * column;
        sums[2] += value * row;
        sums[3] += value * (column * column + row * row);
    }
    let (across, down) = (sums[1] / sums[0], sums[2] / sums[0]);
    let spread = sums[3] / sums[0] - across * across - down * down;
    (2.0 * spread).sqrt() as f32
}

/// In 2D mode the disc of a light has the size of the formula at the centre and towards the corners, for a blur that
/// grows, one that shrinks, and one that crosses the focus.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_disc_size_follows_the_field_height() {
    let mut image = Array3::from_shape_fn((HEIGHT, WIDTH, 4), |(_, _, c)| f32::from(c == 3));
    for (x, y) in LIGHTS {
        image.slice_mut(s![y, x, ..3]).fill(400.0);
    }
    for quality in QUALITIES {
        for amount in [-20.0, 8.0, 40.0] {
            let rendered = render_full(&settings(quality, amount), &image).await;
            for (x, y) in LIGHTS {
                let expected = (SIZE - amount * squared_height(x, y)).abs();
                let radius = disc_radius(&rendered, (x, y));
                assert!(
                    (radius - expected).abs() < RADIUS_TOLERANCE,
                    "{quality:?} {amount} at {x}, {y}: {radius} for {expected}"
                );
            }
        }
    }
}

/// An even plane stays even where its focus crosses from behind to in front, in Depth and in 2D mode.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_a_plane_crosses_the_focus_without_a_seam() {
    let image = Array3::from_shape_fn((HEIGHT, WIDTH, 4), |(_, _, c)| [0.5, 0.3, 0.2, 1.0][c]);
    for quality in QUALITIES {
        for (mode, amount) in [(DefocusMode::Twod, 40.0), (DefocusMode::Depth, -40.0)] {
            let mut settings = settings(quality, amount);
            settings.defocus.set_defocus_mode(mode);
            settings.defocus.use_direct_math = true;
            settings.defocus.circle_of_confusion.max_size = 40.0;
            let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
            let mut rendered = image.clone();
            let coc = Array2::from_elem((HEIGHT, WIDTH), -SIZE);
            renderer
                .render(settings, rendered.view_mut(), Some(coc), None)
                .await
                .unwrap();
            let worst = (&rendered - &image).mapv(f32::abs);
            let worst = worst.iter().copied().fold(0.0, f32::max);
            assert!(worst < 1.0e-3, "{quality:?} {mode:?}: {worst}");
        }
    }
}

/// Regions at a corner and in the middle render as in the full frame, with a blur that grows past the size.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_curved_regions_match_the_full_frame() {
    let region = |x, y, z, w| IVector4 { x, y, z, w };
    for quality in QUALITIES {
        let mut settings = settings(quality, -25.0);
        settings.non_uniform.focus_tilt.enable = true;
        settings.non_uniform.focus_tilt.angle = 30.0;
        for requested in [region(0, 0, 200, 150), region(400, 300, 640, 460)] {
            check_roi_matches_full_frame(&settings, quality, &scene(), requested, PARITY_TOLERANCE)
                .await;
        }
    }
}

/// A flat wall in focus stays sharp along a line through the lens centre and blurs evenly to both sides: the discs of two
/// lights at the same distance from that line match, and a light on it stays a single pixel.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_a_tilted_wall_is_sharp_along_a_line() {
    let (middle, away) = ((512, 384), 280);
    let lights = [
        (middle, 0.0),
        ((512, 384 - away), 1.0),
        ((512, 384 + away), 1.0),
        ((200, 384), 0.0),
    ];
    let mut image = Array3::from_shape_fn((HEIGHT, WIDTH, 4), |(_, _, c)| f32::from(c == 3));
    for ((x, y), _) in lights {
        image.slice_mut(s![y, x, ..3]).fill(400.0);
    }
    let slope = 40.0 / ((WIDTH as f32).hypot(HEIGHT as f32) * 0.5);
    for quality in QUALITIES {
        let mut settings = settings(quality, 0.0);
        settings.non_uniform.focus_tilt.enable = true;
        settings.non_uniform.focus_tilt.amount = 40.0;
        settings.defocus.set_defocus_mode(DefocusMode::Depth);
        settings.defocus.use_direct_math = true;
        settings.defocus.circle_of_confusion.max_size = 40.0;
        let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
        let mut rendered = image.clone();
        let wall = Array2::zeros((HEIGHT, WIDTH));
        renderer
            .render(settings, rendered.view_mut(), Some(wall), None)
            .await
            .unwrap();
        for ((x, y), side) in lights {
            if side == 0.0 {
                let kept = rendered[[y, x, 0]];
                assert!(kept > 399.0, "{quality:?} at {x}, {y}: {kept} is left");
                continue;
            }
            let expected = slope * away as f32;
            let radius = disc_radius(&rendered, (x, y));
            assert!(
                (radius - expected).abs() < RADIUS_TOLERANCE,
                "{quality:?} at {x}, {y}: {radius} for {expected}"
            );
        }
    }
}

/// A floor that a matching tilt brings into focus stays as it is, also close to the camera, where its blur without the
/// tilt is far over the maximum size.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_a_matching_tilt_keeps_a_floor_sharp() {
    let half = (WIDTH as f32).hypot(HEIGHT as f32) * 0.5;
    let (size, rise) = (30.0, 0.8 / HEIGHT as f32);
    // Focus at the lens centre: one over the depth is a half there and rises towards the camera.
    let floor = Array2::from_shape_fn((HEIGHT, WIDTH), |(y, _)| {
        1.0 / (0.5 + rise * (y as f32 + 0.5 - HEIGHT as f32 * 0.5))
    });
    for quality in QUALITIES {
        let mut settings = settings(quality, 0.0);
        settings.defocus.set_defocus_mode(DefocusMode::Depth);
        settings.defocus.circle_of_confusion.size = size;
        settings.defocus.circle_of_confusion.max_size = 10.0;
        settings.defocus.circle_of_confusion.focal_plane = 2.0;
        settings.defocus.circle_of_confusion.math = Math::Real as i32;
        let blurred = adaptive_coc_from_owned_depth(floor.clone(), &settings, 1000.0);
        assert!(blurred[[HEIGHT - 1, 0]] > 15.0);
        settings.non_uniform.focus_tilt.enable = true;
        settings.non_uniform.focus_tilt.amount =
            (blurred[[HEIGHT - 1, 0]] - blurred[[0, 0]]) / (HEIGHT - 1) as f32 * half;
        let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
        let mut rendered = scene();
        renderer
            .render(settings, rendered.view_mut(), Some(floor.clone()), None)
            .await
            .unwrap();
        let worst = (&rendered - &scene()).mapv(f32::abs);
        let worst = worst.iter().copied().fold(0.0, f32::max);
        assert!(worst < 1.0e-3, "{quality:?}: {worst}");
    }
}

/// The focal-plane preview shows the bend: a plane behind the focus is in front of it at the corners.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_the_focal_plane_preview_is_bent() {
    let mut settings = settings(Quality::Accurate, -40.0);
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.render.set_result_mode(ResultMode::FocalPlaneSetup);
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let mut image = Array3::zeros((HEIGHT, WIDTH, 4));
    let coc = Array2::from_elem((HEIGHT, WIDTH), -SIZE);
    renderer
        .render(settings, image.view_mut(), Some(coc), None)
        .await
        .unwrap();
    let side = |x: usize, y: usize| (image[[y, x, 0]] > 0.0, image[[y, x, 2]] > 0.0);
    assert_eq!(side(WIDTH / 2, HEIGHT / 2), (false, true));
    assert_eq!(side(0, 0), (true, false));
}
