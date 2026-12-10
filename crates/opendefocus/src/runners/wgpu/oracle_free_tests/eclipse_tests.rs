//! Hardware tests of eclipsed bokeh: a blurred foreground edge cuts into the bokeh of a far highlight where the lens
//! geometry says so, and nowhere else.
use ndarray::Array3;

use super::references::max_abs_diff;
use super::scenes::{effect_settings, lens_for, uniform_layers};
use super::{feature, high, runner};
use crate::AdaptiveSampleBudget;
use crate::datamodel::defocus::DefocusMode;
use crate::datamodel::render::Quality;
use crate::runners::adaptive::AdaptiveLayerPixel;

/// Frame size (width, height).
const SIZE: (usize, usize) = (112, 96);
/// Position of the far highlight.
const HIGHLIGHT: (usize, usize) = (48, 48);
/// Far `CoC` of the background, in pixels, and the largest radius.
const FAR_COC: f32 = 24.0;
/// Near `CoC` of the foreground.
const NEAR_COC: f32 = 12.0;
/// First column of the foreground half plane.
const EDGE: usize = 57;
/// Colour of the highlight.
const BRIGHT: [f32; 4] = [400.0, 200.0, 100.0, 1.0];
/// Column beyond which the edge hides the highlight: a ray crosses the foreground at `x + (x - 48) * 12 / 24`.
const CUT: usize = 54;
/// A destination inside the bokeh that no foreground covers.
const OPEN: usize = 42;

/// Renders the highlight behind a foreground of opacity `alpha` that starts at column `edge`, with the lens effect
/// `effect`.
async fn render(
    edge: usize,
    alpha: f32,
    effect: usize,
    eclipsed: bool,
    quality: Quality,
) -> Array3<f32> {
    let far = |x: usize, y: usize| {
        let bright = x.abs_diff(HIGHLIGHT.0) <= 1 && y.abs_diff(HIGHLIGHT.1) <= 1;
        if bright { BRIGHT } else { [0.0, 0.0, 0.0, 1.0] }
    };
    let scene = Scene {
        near: &|x, _| x >= edge,
        far: &far,
        alpha,
        near_coc: NEAR_COC,
    };
    render_scene(&scene, effect, eclipsed, quality).await
}

/// Layers of a test frame: where the foreground is, the far layer (in the image and continued behind the
/// foreground), the opacity of the foreground and its `CoC`.
struct Scene<'a> {
    /// Whether the foreground covers a pixel.
    near: &'a dyn Fn(usize, usize) -> bool,
    /// Far layer colour of a pixel.
    far: &'a dyn Fn(usize, usize) -> [f32; 4],
    /// Opacity of the foreground.
    alpha: f32,
    /// Near `CoC` of the foreground.
    near_coc: f32,
}

/// Renders `scene` with the lens effect `effect`.
async fn render_scene(
    scene: &Scene<'_>,
    effect: usize,
    eclipsed: bool,
    quality: Quality,
) -> Array3<f32> {
    let (width, height) = SIZE;
    let near = scene.near;
    let far = scene.far;
    let prepared = uniform_layers(SIZE, |x, y| AdaptiveLayerPixel {
        near_rgba: if near(x, y) {
            [0.0, 0.0, 0.0, scene.alpha]
        } else {
            [0.0; 4]
        },
        far_rgba: far(x, y),
        near_coc: if near(x, y) { scene.near_coc } else { 0.0 },
        far_coc: -FAR_COC,
        near_valid: if near(x, y) { 1.0 } else { 0.0 },
        far_valid: 1.0,
    });
    let source = Array3::from_shape_fn((height, width, 4), |(y, x, channel)| {
        if near(x, y) {
            [0.0, 0.0, 0.0, 1.0][channel]
        } else {
            far(x, y)[channel]
        }
    });
    let mut settings = effect_settings(effect, SIZE, (width as f32 * 0.5, height as f32 * 0.5));
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.circle_of_confusion.max_size = FAR_COC;
    settings.non_uniform.eclipsed_bokeh = eclipsed;
    let budget = match quality {
        Quality::Accurate => high(),
        Quality::Unified => AdaptiveSampleBudget::for_quality(Quality::Unified),
    };
    let features =
        vec![feature(-FAR_COC, scene.near_coc, 2.0); width.div_ceil(16) * height.div_ceil(16)];
    runner()
        .await
        .gather_adaptive_frame_with_lens(
            &source,
            &prepared,
            &features,
            FAR_COC,
            budget,
            Some(&lens_for(&settings, SIZE, None)),
        )
        .await
        .unwrap()
}

/// Red value on the row of the highlight.
fn red(image: &Array3<f32>, x: usize) -> f32 {
    image[[HIGHLIGHT.1, x, 0]]
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Where the highlight's rays pass the edge its bokeh keeps the brightness of the open disc, beyond the cut it is
/// gone, while the gather without the eclipse fades it with the coverage of the foreground.
async fn hardware_edge_cuts_the_bokeh_of_a_highlight() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let open = render(SIZE.0, 1.0, usize::MAX, true, quality).await;
        let cut = render(EDGE, 1.0, usize::MAX, true, quality).await;
        let faded = render(EDGE, 1.0, usize::MAX, false, quality).await;
        let sum = |image: &Array3<f32>, columns: std::ops::RangeInclusive<usize>| -> f32 {
            columns
                .flat_map(|x| (40..57).map(move |y| image[[y, x, 0]]))
                .sum()
        };
        let reference = sum(&open, OPEN..=OPEN + 2);
        assert!(reference > 0.0);
        let visible = sum(&cut, CUT - 5..=CUT - 3) / sum(&open, CUT - 5..=CUT - 3);
        assert!(
            (visible - 1.0).abs() < 0.1,
            "{quality:?}: visible part {visible}"
        );
        let hidden = sum(&cut, CUT + 4..=CUT + 8) / reference;
        assert!(hidden < 0.02, "{quality:?}: hidden part {hidden}");
        assert!(sum(&faded, CUT + 4..=CUT + 8) > 0.2 * reference);
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A foreground of half opacity hides half of the highlight.
async fn hardware_half_opaque_foreground_hides_half() {
    let open = render(SIZE.0, 1.0, usize::MAX, true, Quality::Accurate).await;
    let half = render(EDGE, 0.5, usize::MAX, true, Quality::Accurate).await;
    let ratio = red(&half, CUT + 5) / red(&open, CUT + 5);
    assert!((ratio - 0.5).abs() < 0.1, "{ratio}");
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Without a foreground the option changes nothing, and with one every lens effect stays finite.
async fn hardware_eclipse_changes_nothing_without_foreground_and_stays_finite() {
    for effect in [0, 1, 2, 3, 4, 5, usize::MAX] {
        for quality in [Quality::Accurate, Quality::Unified] {
            let without = render(SIZE.0, 1.0, effect, false, quality).await;
            let with = render(SIZE.0, 1.0, effect, true, quality).await;
            assert_eq!(max_abs_diff(&without, &with), 0.0, "effect {effect}");
            let eclipsed = render(EDGE, 1.0, effect, true, quality).await;
            assert!(eclipsed.iter().all(|value| value.is_finite()));
            let plain = render(EDGE, 1.0, effect, false, quality).await;
            assert!(max_abs_diff(&eclipsed, &plain) > 0.1, "effect {effect}");
        }
    }
}

/// Rows of the horizontal bar of `hardware_continued_highlight_stays_hidden`.
const BAR: std::ops::Range<usize> = 40..64;
/// Column of the highlight above the bar.
const STREAK: usize = 48;
/// Column of the bar without a highlight above it.
const PLAIN: usize = 80;
/// Rows of the bar from which the lens sees the highlight neither above nor below the bar.
const HIDDEN: std::ops::Range<usize> = 44..55;
/// Largest amount by which the streak column may exceed the gather without the eclipse.
const SPOT_TOLERANCE: f32 = 0.05;

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Behind a foreground bar the far layer is a continuation, which copies a highlight just above the bar into a
/// streak. Where the bar leaves almost nothing of the lens open the eclipse hides nearly every far source, and the
/// streak must not show through as a bright spot.
async fn hardware_continued_highlight_stays_hidden() {
    let far = |x: usize, y: usize| {
        let streak = x.abs_diff(STREAK) <= 1 && (37..52).contains(&y);
        if streak {
            BRIGHT
        } else {
            [0.01, 0.01, 0.01, 1.0]
        }
    };
    for quality in [Quality::Accurate, Quality::Unified] {
        let scene = Scene {
            near: &|_, y| BAR.contains(&y),
            far: &far,
            alpha: 1.0,
            near_coc: NEAR_COC,
        };
        let eclipsed = render_scene(&scene, usize::MAX, true, quality).await;
        let plain = render_scene(&scene, usize::MAX, false, quality).await;
        for y in HIDDEN {
            let spot = eclipsed[[y, STREAK, 0]] - eclipsed[[y, PLAIN, 0]];
            let reference = (plain[[y, STREAK, 0]] - plain[[y, PLAIN, 0]]).max(0.0);
            assert!(
                spot <= reference + SPOT_TOLERANCE,
                "{quality:?} row {y}: spot {spot}, without eclipse {reference}"
            );
        }
    }
}

/// Columns and rows of the uniform far area of `hardware_cut_bokeh_has_a_smooth_edge`.
const AREA: (std::ops::Range<usize>, std::ops::Range<usize>) = (20..56, 24..72);
/// Rows of that test on which the profile is checked.
const PROFILE_ROWS: [usize; 3] = [40, 48, 56];
/// Part of the open brightness between which a profile value lies on the slope of the cut.
const SLOPE: std::ops::RangeInclusive<f32> = 0.15..=0.85;
/// Largest change of the slope between neighbouring pixels, as a part of the open brightness.
const SLOPE_CURVATURE: f32 = 0.012;

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// An edge in front of a uniform far area cuts away a smooth slope of its blur. Testing a group of far pixels with one
/// ray moved the cut in steps of the group, which showed as stripes.
async fn hardware_cut_bokeh_has_a_smooth_edge() {
    let far = |x: usize, y: usize| {
        if AREA.0.contains(&x) && AREA.1.contains(&y) {
            [4.0, 2.0, 1.0, 1.0]
        } else {
            [0.01, 0.01, 0.01, 1.0]
        }
    };
    let scene = Scene {
        near: &|x, _| x >= EDGE,
        far: &far,
        alpha: 1.0,
        near_coc: NEAR_COC,
    };
    let image = render_scene(&scene, usize::MAX, true, Quality::Accurate).await;
    for y in PROFILE_ROWS {
        let row: Vec<f32> = (0..SIZE.0).map(|x| image[[y, x, 0]]).collect();
        let open = row.iter().copied().fold(0.0, f32::max);
        let on_slope = |x: usize| SLOPE.contains(&(row[x] / open));
        for x in 1..SIZE.0 - 1 {
            if on_slope(x - 1) && on_slope(x) && on_slope(x + 1) {
                let curvature = (row[x - 1] - 2.0 * row[x] + row[x + 1]).abs() / open;
                assert!(
                    curvature <= SLOPE_CURVATURE,
                    "row {y} column {x}: {curvature}"
                );
            }
        }
    }
}
