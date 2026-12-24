//! Hardware tests of water drops: the disabled path, flat frames, alpha, what the drops leave alone, ROI and stripe
//! parity, proxies, movement, colour fringes and dark edges.
use super::post_tests::{
    HEIGHT, WIDTH, check_roi_matches_full_frame, render_full, scene, settings,
};
use super::*;
use crate::OpenDefocusRenderer;
use crate::datamodel::bokeh_creator::FilterType;
use crate::datamodel::render::{FilterMode, Quality};
use crate::datamodel::{IVector4, UVector2};
use crate::post::water;
use ndarray::{ArrayView2, s};

/// Radius in pixels of the blur in the tests of drops that are out of focus.
const BLUR: f32 = 12.0;
/// Largest relative change of a flat frame: the drops read it from half floats.
const FLAT_TOLERANCE: f32 = 2.0e-3;

/// Largest difference between a ROI and the full frame, relative to the largest value of the frame: a sampler places a
/// sample to 1/256 of a texel, and rounds it differently in a window of another size.
const ROI_TOLERANCE: f32 = 1.0e-4;

/// Settings at `quality` with drops whose blur is `blur` pixels, set by hand.
fn with_drops(quality: Quality, blur: f32) -> Settings {
    let mut settings = settings(quality);
    settings.post.water_drops.enable = true;
    settings.post.water_drops.auto_blur = false;
    settings.post.water_drops.blur = blur;
    settings
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Without the effect, or without drops, the output is bit-identical whatever the other settings are.
async fn hardware_no_drops_leave_the_render_untouched() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let reference = render_full(&settings(quality), &scene()).await;
        let mut off = with_drops(quality, BLUR);
        off.post.water_drops.enable = false;
        let mut none = with_drops(quality, BLUR);
        none.post.water_drops.amount = 0.0;
        none.post.water_drops.running = 0.0;
        for settings in [off, none] {
            let rendered = render_full(&settings, &scene()).await;
            assert!(
                reference
                    .iter()
                    .zip(rendered.iter())
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "{quality:?}: the output changed"
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A frame of one colour has nothing to bend, so it stays flat, with drops in and out of focus, once their edges are not
/// darkened.
async fn hardware_drops_keep_a_flat_frame_flat() {
    let source = Array3::from_elem((HEIGHT, WIDTH, 4), 0.7);
    for quality in [Quality::Accurate, Quality::Unified] {
        for blur in [0.0, BLUR] {
            let mut settings = with_drops(quality, blur);
            settings.post.water_drops.edges = 0.0;
            let rendered = render_full(&settings, &source).await;
            let worst = rendered.fold(0.0f32, |worst, value| worst.max((value / 0.7 - 1.0).abs()));
            assert!(
                worst < FLAT_TOLERANCE,
                "{quality:?}, blur {blur}: a flat frame changed by {worst}"
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Drops keep alpha and the glass between them, cover a part of the frame, and are finite and never negative.
async fn hardware_drops_change_only_what_they_cover() {
    let plain = render_full(&settings(Quality::Accurate), &scene()).await;
    let rendered = render_full(&with_drops(Quality::Accurate, 0.0), &scene()).await;
    assert_eq!(
        plain.slice(s![.., .., 3]),
        rendered.slice(s![.., .., 3]),
        "alpha changed"
    );
    assert!(
        rendered
            .iter()
            .all(|value| value.is_finite() && *value >= 0.0)
    );
    let changed = plain
        .rows()
        .into_iter()
        .zip(rendered.rows())
        .filter(|(plain, rendered)| plain != rendered)
        .count() as f32
        / (WIDTH * HEIGHT) as f32;
    assert!(
        (0.05..0.6).contains(&changed),
        "the drops cover {changed} of the frame"
    );
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A light shows in drops far outside its own disc, and turns into discs when the drops are out of focus.
async fn hardware_drops_catch_a_distant_light() {
    let mut source = Array3::from_elem((HEIGHT, WIDTH, 4), 0.0);
    source.slice_mut(s![.., .., 3]).fill(1.0);
    source
        .slice_mut(s![
            HEIGHT / 2 - 8..HEIGHT / 2 + 8,
            WIDTH / 2 - 8..WIDTH / 2 + 8,
            ..3
        ])
        .fill(500.0);
    // The brightest value and the sum of the light far from the light itself.
    let far = |image: &Array3<f32>| {
        image
            .indexed_iter()
            .filter(|((y, x, channel), _)| {
                let distance =
                    (*x as f32 - WIDTH as f32 / 2.0).hypot(*y as f32 - HEIGHT as f32 / 2.0);
                *channel == 1 && distance > 100.0
            })
            .fold((0.0f32, 0.0f32), |(peak, sum), (_, value)| {
                (peak.max(*value), sum + value)
            })
    };
    let plain = far(&render_full(&settings(Quality::Accurate), &source).await);
    let sharp = far(&render_full(&with_drops(Quality::Accurate, 0.0), &source).await);
    let blurred = far(&render_full(&with_drops(Quality::Accurate, BLUR), &source).await);
    assert!(plain.0 < 1.0e-3, "the light itself reaches {}", plain.0);
    assert!(
        sharp.0 > 1.0,
        "the brightest drop shows only {} of the light",
        sharp.0
    );
    assert!(
        blurred.0 < 0.3 * sharp.0,
        "the drops peak at {} when sharp and {} when blurred",
        sharp.0,
        blurred.0
    );
    let change = blurred.1 / sharp.1 - 1.0;
    assert!(
        change.abs() < 0.1,
        "blurring the drops changed their light by {change}"
    );
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A ROI or stripe render matches the same pixels of the full frame, for sharp and blurred drops.
async fn hardware_drops_in_a_roi_match_the_full_frame() {
    for (quality, blur) in [
        (Quality::Accurate, 0.0),
        (Quality::Unified, 0.0),
        (Quality::Accurate, BLUR),
        (Quality::Unified, BLUR),
    ] {
        let mut settings = with_drops(quality, blur);
        settings.post.water_drops.refraction = 0.15;
        for requested in [
            IVector4 {
                x: 301,
                y: 277,
                z: 611,
                w: 413,
            },
            IVector4 {
                x: 0,
                y: 640,
                z: WIDTH as i32,
                w: HEIGHT as i32,
            },
        ] {
            check_roi_matches_full_frame(&settings, quality, &scene(), requested, ROI_TOLERANCE)
                .await;
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A half-size proxy shows the same drops in the same places as the full frame.
async fn hardware_drops_look_the_same_in_a_proxy() {
    check_proxy_matches_full_frame(&with_drops(Quality::Accurate, 0.0), None).await;
}

/// Asserts that a half-size proxy with `full_settings`, whose drops use `map`, shows the same as the full frame.
pub(super) async fn check_proxy_matches_full_frame(
    full_settings: &Settings,
    map: Option<&Array3<f32>>,
) {
    let renderer = OpenDefocusRenderer::new(&mut full_settings.clone())
        .await
        .unwrap();
    let renderer = map.map_or(renderer.clone(), |map| {
        renderer.with_water_map(map, None).unwrap()
    });
    let render = async |settings: &Settings, source: &Array3<f32>| {
        let mut image = source.clone();
        let result = renderer.render(settings.clone(), image.view_mut(), None, None);
        result.await.unwrap();
        image
    };
    let halved = |image: &Array3<f32>| {
        Array3::from_shape_fn((HEIGHT / 2, WIDTH / 2, 4), |(y, x, channel)| {
            image
                .slice(s![2 * y..2 * y + 2, 2 * x..2 * x + 2, channel])
                .sum()
                / 4.0
        })
    };
    let ramp = Array3::from_shape_fn((HEIGHT, WIDTH, 4), |(y, x, channel)| match channel {
        0 => x as f32 / WIDTH as f32,
        1 => y as f32 / HEIGHT as f32,
        _ => 1.0,
    });
    let mut proxy_settings = full_settings.clone();
    proxy_settings.render.resolution = UVector2 {
        x: WIDTH as u32 / 2,
        y: HEIGHT as u32 / 2,
    };
    proxy_settings.defocus.proxy_scale = Some(0.5);
    let full = halved(&render(full_settings, &ramp).await);
    let proxy = render(&proxy_settings, &halved(&ramp)).await;
    let plain = halved(&ramp);
    let distance = |a: &Array3<f32>, b: &Array3<f32>| (a - b).mapv(f32::abs).sum() / a.len() as f32;
    let (error, effect) = (distance(&full, &proxy), distance(&full, &plain));
    assert!(
        error < 0.25 * effect,
        "the proxy differs by {error}, and the drops change the frame by {effect}"
    );
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// The automatic blur renders like the same radius set by hand, and a ROI matches the full frame with it.
async fn hardware_drops_with_automatic_blur() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let mut automatic = with_drops(quality, 0.0);
        automatic.post.water_drops.auto_blur = true;
        automatic.post.water_drops.refraction = 0.15;
        // In 2D the drops are soft by what the Size leaves of a 48th of the width.
        automatic.defocus.circle_of_confusion.size = WIDTH as f32 / 48.0 - BLUR;
        let radius = water::blur_radius(&automatic);
        assert!((radius - BLUR).abs() < 1.0e-3, "radius {radius}");
        let mut manual = automatic.clone();
        manual.post.water_drops.auto_blur = false;
        manual.post.water_drops.blur = radius;
        assert_eq!(
            render_full(&automatic, &scene()).await,
            render_full(&manual, &scene()).await,
            "{quality:?}: the automatic blur differs from the same blur set by hand"
        );
        let requested = IVector4 {
            x: 301,
            y: 277,
            z: 611,
            w: 413,
        };
        check_roi_matches_full_frame(&automatic, quality, &scene(), requested, ROI_TOLERANCE).await;
    }
}

/// Returns the share of the pixels of `a` that differ from `b` by more than `limit` in some channel.
fn changed(a: &Array3<f32>, b: &Array3<f32>, limit: f32) -> f32 {
    let changed = a
        .rows()
        .into_iter()
        .zip(b.rows())
        .filter(|(a, b)| a.iter().zip(b.iter()).any(|(a, b)| (a - b).abs() > limit))
        .count();
    changed as f32 / (WIDTH * HEIGHT) as f32
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// The drops move from frame to frame without jumping, stand still at a speed of zero, and are the same whenever a frame
/// is rendered again.
async fn hardware_drops_move_smoothly() {
    let ramp = Array3::from_shape_fn((HEIGHT, WIDTH, 4), |(_, x, _)| x as f32 / WIDTH as f32);
    let at = async |frame: f32, speed: f32| {
        let mut settings = with_drops(Quality::Accurate, 0.0);
        settings.post.water_drops.running = 1.0;
        settings.post.water_drops.frame = frame;
        settings.post.water_drops.speed = speed;
        render_full(&settings, &ramp).await
    };
    let start = at(100.0, 1.0).await;
    assert_eq!(start, at(100.0, 1.0).await, "the frame is not repeatable");
    assert_eq!(
        at(0.0, 0.0).await,
        at(100.0, 0.0).await,
        "still drops moved"
    );
    let (step, long) = (
        changed(&start, &at(100.1, 1.0).await, 0.02),
        changed(&start, &at(148.0, 1.0).await, 0.02),
    );
    assert!(long > 0.02, "only {long} of the frame changed in 48 frames");
    assert!(
        step < 0.1 * long,
        "{step} of the frame changed in a tenth of a frame, and {long} in 48"
    );
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Dispersion colours the light in the drops of a gray scene without changing its amount, and dark edges only take light
/// away.
async fn hardware_drops_spread_colours_and_darken_edges() {
    let mut source = Array3::from_elem((HEIGHT, WIDTH, 4), 0.1);
    source
        .slice_mut(s![
            HEIGHT / 2 - 40..HEIGHT / 2 + 40,
            WIDTH / 2 - 40..WIDTH / 2 + 40,
            ..3
        ])
        .fill(5.0);
    let render = async |dispersion: f32, edges: f32| {
        let mut settings = with_drops(Quality::Accurate, 0.0);
        settings.post.water_drops.dispersion = dispersion;
        settings.post.water_drops.edges = edges;
        render_full(&settings, &source).await
    };
    let colour = |image: &Array3<f32>| {
        image
            .rows()
            .into_iter()
            .map(|pixel| (pixel[0] - pixel[2]).abs())
            .fold(0.0f32, f32::max)
    };
    let light = |image: &Array3<f32>| image.slice(s![.., .., ..3]).sum();
    let gray = render(0.0, 0.0).await;
    let fringed = render(0.1, 0.0).await;
    let dark = render(0.0, 1.0).await;
    assert!(colour(&gray) < 1.0e-4, "gray drops are coloured");
    assert!(colour(&fringed) > 0.5, "no fringes: {}", colour(&fringed));
    let change = light(&fringed) / light(&gray) - 1.0;
    assert!(change.abs() < 0.01, "the light changed by {change}");
    assert!(
        dark.iter()
            .zip(gray.iter())
            .all(|(dark, gray)| dark <= gray),
        "dark edges added light"
    );
    assert!(light(&dark) < light(&gray));
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// The glass lies in front of the focus, so a point on it blurs into a triangular bokeh, generated or an image, that is
/// turned by half a turn. With Inverse Foreground off it stays upright.
async fn hardware_drops_turn_the_bokeh() {
    let drops = Array3::from_shape_fn((HEIGHT, WIDTH, 4), |(y, x, channel)| {
        match (y / 2, x / 2) == (HEIGHT / 4, WIDTH / 4) {
            true if channel < 3 => 2000.0,
            covered => f32::from(u8::from(covered)),
        }
    });
    let region = IVector4 {
        x: 0,
        y: 0,
        z: WIDTH as i32,
        w: HEIGHT as i32,
    };
    let triangle = Array3::from_shape_fn((64, 64, 4), |(y, x, _)| {
        f32::from(u8::from(y > 16 && y < 50 && x.abs_diff(32) * 2 < y - 16))
    });
    let around = s![
        HEIGHT / 2 - 60..HEIGHT / 2 + 62,
        WIDTH / 2 - 60..WIDTH / 2 + 62,
        0
    ];
    for quality in [Quality::Accurate, Quality::Unified] {
        for image in [None, Some(triangle.clone())] {
            let mut settings = with_drops(quality, 4.0 * BLUR);
            settings.bokeh.filter_type = FilterType::Blade.into();
            settings.bokeh.blades = 3;
            settings.bokeh.curvature = 0.0;
            let mode = image
                .as_ref()
                .map_or(FilterMode::BokehCreator, |_| FilterMode::Image);
            settings.render.filter.mode = mode.into();
            let runner = WgpuRunner::new_adaptive().await.unwrap();
            let blur = async |inverse_foreground: bool| {
                let mut settings = settings.clone();
                settings.non_uniform.inverse_foreground = inverse_foreground;
                let layer =
                    post::blurred_layer(&runner, drops.clone(), &region, &settings, image.clone());
                layer.await.unwrap().slice_move(around)
            };
            let (turned, upright) = (blur(true).await, blur(false).await);
            let differs = |other: ArrayView2<'_, f32>| {
                0.5 * (&other - &upright).mapv(f32::abs).sum() / upright.sum()
            };
            let (same, half_turn) = (
                differs(turned.view()),
                differs(turned.slice(s![..;-1, ..;-1])),
            );
            assert!(
                same > 0.1 && half_turn < 0.05,
                "{mode:?} {quality:?}: {same} as it is, {half_turn} after half a turn"
            );
        }
    }
}
