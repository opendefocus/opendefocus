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
    let (width, height) = SIZE;
    let near = |x: usize| x >= edge;
    let far = |x: usize, y: usize| {
        let bright = x.abs_diff(HIGHLIGHT.0) <= 1 && y.abs_diff(HIGHLIGHT.1) <= 1;
        if bright { BRIGHT } else { [0.0, 0.0, 0.0, 1.0] }
    };
    let prepared = uniform_layers(SIZE, |x, y| AdaptiveLayerPixel {
        near_rgba: if near(x) {
            [0.0, 0.0, 0.0, alpha]
        } else {
            [0.0; 4]
        },
        far_rgba: far(x, y),
        near_coc: if near(x) { NEAR_COC } else { 0.0 },
        far_coc: -FAR_COC,
        near_valid: if near(x) { 1.0 } else { 0.0 },
        far_valid: 1.0,
    });
    let source = Array3::from_shape_fn((height, width, 4), |(y, x, channel)| {
        if near(x) {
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
        Quality::Fast => AdaptiveSampleBudget::for_quality(Quality::Fast),
    };
    let features = vec![feature(-FAR_COC, NEAR_COC, 2.0); width.div_ceil(16) * height.div_ceil(16)];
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
    for quality in [Quality::Accurate, Quality::Fast] {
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
        for quality in [Quality::Accurate, Quality::Fast] {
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
