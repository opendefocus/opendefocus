//! Tests of the radius of the blur of water drops: from the focus in Depth and 2D mode, or set by hand.
use super::*;
use crate::{
    adaptive_coc_from_depth,
    datamodel::{
        UVector2,
        circle_of_confusion::{CameraData, WorldUnit},
    },
};

/// Width of the test frame, whose 48th is 40 pixels.
const WIDTH: u32 = 1920;
/// Distance of the glass in the tests, in metres.
const DISTANCE: f32 = 0.5;

/// Depth settings with drops, a focal plane at 5 m and a maximum size of 200 pixels.
fn depth_settings(math: Math, camera: bool) -> Settings {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 { x: WIDTH, y: 1080 };
    settings.post.water_drops.enable = true;
    settings.post.water_drops.distance = DISTANCE;
    let defocus = &mut settings.defocus;
    defocus.set_defocus_mode(DefocusMode::Depth);
    defocus.camera_max_size = 200.0;
    let coc = &mut defocus.circle_of_confusion;
    coc.math = math as i32;
    coc.size = 10.0;
    coc.max_size = 200.0;
    coc.focal_plane = depth_value(math, 5.0);
    coc.camera_data = camera.then(|| CameraData {
        world_unit: WorldUnit::M as i32,
        ..CameraData::default()
    });
    settings
}

/// The value of a depth map at `distance`.
fn depth_value(math: Math, distance: f32) -> f32 {
    match math {
        Math::Real => distance,
        Math::OneDividedByZ => distance.recip(),
    }
}

/// Every depth math, with and without a camera.
const CASES: [(Math, bool); 4] = [
    (Math::Real, false),
    (Math::Real, true),
    (Math::OneDividedByZ, false),
    (Math::OneDividedByZ, true),
];

/// The blur is the circle of confusion that the scene has at the distance of the glass, within the maximum size.
#[test]
fn depth_blur_is_the_coc_of_the_scene() {
    for (math, camera) in CASES {
        let settings = depth_settings(math, camera);
        let depth = Array2::from_elem((1, 1), depth_value(math, DISTANCE));
        let scene = adaptive_coc_from_depth(&depth, &settings)[[0, 0]].abs();
        assert!(scene > 1.0, "{math:?}, camera {camera}: {scene}");
        assert_eq!(blur_radius(&settings), scene, "{math:?}, camera {camera}");

        let mut limited = settings;
        limited.defocus.circle_of_confusion.max_size = 0.5;
        limited.defocus.camera_max_size = 0.5;
        assert_eq!(blur_radius(&limited), 0.5, "{math:?}, camera {camera}");
    }
}

/// Focused on the glass, the drops are sharp and need no second render.
#[test]
fn focus_on_the_glass_gives_no_blur() {
    for (math, camera) in CASES {
        let mut settings = depth_settings(math, camera);
        settings.defocus.circle_of_confusion.focal_plane = depth_value(math, DISTANCE);
        assert_eq!(blur_radius(&settings), 0.0, "{math:?}, camera {camera}");
        assert!(blur_settings(&settings).is_none());
    }
}

/// In 2D the blur is a 48th of the width less the size, and 0 from there.
#[test]
fn twod_blur_falls_as_the_size_grows() {
    let mut settings = depth_settings(Math::Real, false);
    settings.defocus.set_defocus_mode(DefocusMode::Twod);
    for (size, radius) in [(0.0, 40.0), (20.0, 20.0), (40.0, 0.0), (90.0, 0.0)] {
        settings.defocus.circle_of_confusion.size = size;
        assert_eq!(blur_radius(&settings), radius, "size {size}");
    }
}

/// By hand the radius is the blur, and with blur sizes for depth the automatic one is the maximum size.
#[test]
fn blur_by_hand_and_with_direct_depth() {
    let mut settings = depth_settings(Math::Real, false);
    settings.defocus.use_direct_math = true;
    assert_eq!(blur_radius(&settings), 200.0);
    settings.post.water_drops.auto_blur = false;
    settings.post.water_drops.blur = 7.0;
    assert_eq!(blur_radius(&settings), 7.0);
}

/// The render of the drops has the automatic radius, whatever multiplies the size of the defocus.
#[test]
fn automatic_blur_is_not_scaled_twice() {
    for mode in [DefocusMode::Depth, DefocusMode::Twod] {
        let mut settings = depth_settings(Math::Real, false);
        settings.defocus.set_defocus_mode(mode);
        settings.defocus.size_multiplier = 0.5;
        settings.defocus.proxy_scale = Some(0.5);
        settings.defocus.circle_of_confusion.pixel_aspect = 2.0;
        let radius = blur_radius(&settings);
        let blur = blur_settings(&settings).unwrap();
        assert!(radius > 0.0);
        assert_eq!(blur.defocus.get_size(), radius, "{mode:?}");
        assert_eq!(blur.defocus.get_max_size(), radius, "{mode:?}");
    }
}

/// A render at half scale, as the plugin scales its frame and pixel sizes, has half the blur.
#[test]
fn automatic_blur_scales_with_the_frame() {
    for (mode, camera) in [
        (DefocusMode::Depth, false),
        (DefocusMode::Depth, true),
        (DefocusMode::Twod, false),
    ] {
        let mut full = depth_settings(Math::Real, camera);
        full.defocus.set_defocus_mode(mode);
        let mut half = full.clone();
        half.render.resolution = UVector2 {
            x: WIDTH / 2,
            y: 540,
        };
        half.defocus.circle_of_confusion.size *= 0.5;
        half.defocus.circle_of_confusion.max_size *= 0.5;
        half.defocus.camera_max_size *= 0.5;
        let (full, half) = (blur_radius(&full), blur_radius(&half));
        assert!(
            (half - 0.5 * full).abs() < 1.0e-3 * full,
            "{mode:?}, camera {camera}: {full} and {half}"
        );
    }
}
