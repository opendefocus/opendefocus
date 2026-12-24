//! Hardware tests of where the catseye starts and ends in the frame, and of the iris that opens past it.
use ndarray::{Array2, Array3, s};

use super::post_tests::{self, PARITY_TOLERANCE, check_roi_matches_full_frame};
use crate::{
    OpenDefocusRenderer,
    datamodel::{
        IVector4, Settings, UVector2, Vector2, circle_of_confusion::CameraData,
        defocus::DefocusMode, render::Quality,
    },
};

/// Frame size in pixels (rows, columns).
pub(super) const FRAME: [usize; 2] = [270, 480];
/// Row and column of the light, up and left of the lens centre.
pub(super) const LIGHT: [usize; 2] = [60, 80];
/// Blur radius in pixels.
pub(super) const RADIUS: f32 = 12.0;
/// Peak value of the light.
const PEAK: f32 = 1000.0;
/// Amount of the catseye.
const AMOUNT: f32 = 0.9;
/// Largest share of the light of a disc that may lie elsewhere than expected. Unified draws a disc that something can
/// cut texel by texel, which rounds its rim a little differently.
const TOLERANCE: f32 = 1.0e-3;
/// The same halfway between start and end. Every pixel weighs the light against its neighbours, whose share of the
/// catseye differs a little.
const HALFWAY_TOLERANCE: f32 = 1.0e-2;
/// Field height that the discs around the light and the sources they weigh it against stay within.
const NEIGHBOURS: f32 = 0.1;
/// Largest share for an iris so far down that the barrel is out of reach, with float error in where it cuts.
const STOPPED_DOWN_TOLERANCE: f32 = 2.0e-3;

/// Returns the field height of the light: its distance from the lens centre over half the frame diagonal.
fn height() -> f32 {
    let half = [FRAME[0], FRAME[1]].map(|side| side as f32 * 0.5);
    let offset = [0, 1].map(|axis| LIGHT[axis] as f32 + 0.5 - half[axis]);
    offset[0].hypot(offset[1]) / half[0].hypot(half[1])
}

/// Returns settings at `quality` with a catseye of `amount` that grows from `start` to `end`.
pub(super) fn settings(quality: Quality, amount: f32, start: f32, end: f32) -> Settings {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: FRAME[1] as u32,
        y: FRAME[0] as u32,
    };
    settings.render.set_quality(quality);
    settings.render.set_farm_quality(quality);
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = RADIUS;
    settings.non_uniform.catseye.enable = true;
    settings.non_uniform.catseye.amount = amount;
    settings.non_uniform.catseye.start = start;
    settings.non_uniform.catseye.end = end;
    settings
}

/// Renders the light on black at the depth value `depth` everywhere.
pub(super) async fn disc(mut settings: Settings, depth: f32) -> Array3<f32> {
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let mut image = Array3::<f32>::zeros((FRAME[0], FRAME[1], 4));
    image.slice_mut(s![LIGHT[0], LIGHT[1], ..]).fill(PEAK);
    let depth = Array2::from_elem((FRAME[0], FRAME[1]), depth);
    renderer
        .render(settings, image.view_mut(), Some(depth), None)
        .await
        .unwrap();
    image
}

/// Returns the share of the light by which `a` differs from `b`.
pub(super) fn difference(a: &Array3<f32>, b: &Array3<f32>) -> f32 {
    0.5 * (a - b).mapv(f32::abs).sum() / b.sum()
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A disc before the start is whole, one past the end has the full catseye, and one halfway has half the amount, on both
/// sides of the focus.
async fn hardware_catseye_grows_from_start_to_end() {
    let height = height();
    for quality in [Quality::Accurate, Quality::Unified] {
        for coc in [-RADIUS, RADIUS] {
            let mut plain = settings(quality, 0.0, 0.0, 0.0);
            plain.non_uniform.catseye.enable = false;
            let plain = disc(plain, coc).await;
            let full = disc(settings(quality, AMOUNT, 0.0, 0.0), coc).await;
            let half = disc(settings(quality, AMOUNT * 0.5, 0.0, 0.0), coc).await;
            assert!(difference(&full, &plain) > 0.05, "the catseye cuts nothing");
            let (before, after) = (height - NEIGHBOURS, height + NEIGHBOURS);
            for (name, start, end, expected, tolerance) in [
                ("before the start", after, 1.0, &plain, TOLERANCE),
                ("past the end", 0.0, before, &full, TOLERANCE),
                ("past a sudden start", before, 0.0, &full, TOLERANCE),
                ("halfway", 0.0, 2.0 * height, &half, HALFWAY_TOLERANCE),
            ] {
                let drawn = disc(settings(quality, AMOUNT, start, end), coc).await;
                let error = difference(&drawn, expected);
                assert!(error < tolerance, "{quality:?} {coc} {name}: {error}");
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Wide open, the iris leaves the catseye as it is. Stopped down, the barrel lies outside the disc and cuts nothing.
async fn hardware_the_iris_opens_past_the_catseye() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let at = |f_stop: f32, iris: bool, catseye: bool| {
            let mut settings = settings(quality, AMOUNT, 0.0, 0.0);
            settings.non_uniform.catseye.enable = catseye;
            settings.defocus.use_direct_math = false;
            settings.defocus.circle_of_confusion.focal_plane = 1.0;
            settings.defocus.camera_max_size = RADIUS;
            settings.defocus.circle_of_confusion.camera_data = Some(CameraData {
                focal_length: 200.0,
                f_stop,
                ..CameraData::default()
            });
            settings.defocus.iris.enable = iris;
            settings.defocus.iris.wide_open_f_stop = 1.4;
            disc(settings, 20.0)
        };
        let whole = at(1.4, false, false).await;
        let cut = at(1.4, false, true).await;
        let share = difference(&cut, &whole);
        assert!(share > 0.05, "{quality:?}: the catseye cuts {share}");
        assert_eq!(at(1.4, true, true).await, cut, "{quality:?}: wide open");
        let half_open = difference(&at(2.0, true, true).await, &whole);
        assert!(half_open < share, "{quality:?}: {half_open} after a stop");
        let stopped = difference(&at(11.2, true, true).await, &whole);
        assert!(
            stopped < STOPPED_DOWN_TOLERANCE,
            "{quality:?}: {stopped} of the light is still cut"
        );
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A region across the start of the catseye matches the full frame.
async fn hardware_catseye_range_regions_match_the_full_frame() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let mut settings = post_tests::settings(quality);
        settings.defocus.circle_of_confusion.size = RADIUS;
        settings.render.center = Vector2 {
            x: post_tests::WIDTH as f32 / 2.0,
            y: post_tests::HEIGHT as f32 / 2.0,
        };
        settings.non_uniform.catseye.enable = true;
        settings.non_uniform.catseye.start = 0.3;
        settings.non_uniform.catseye.end = 0.6;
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
