//! Hardware tests of a highlight blurred with onion rings: visible rings in a large disc, none in a small one, the same
//! total light, and agreement of the qualities.
use ndarray::{Array2, Array3, Axis, s};

use crate::{
    OpenDefocusRenderer,
    datamodel::{
        Settings, UVector2,
        defocus::DefocusMode,
        render::{FilterMode, Quality},
    },
};

/// Frame side in pixels.
const SIDE: usize = 192;
/// Row and column of the highlight.
const CENTRE: usize = SIDE / 2;
/// Peak value of the highlight.
const LIGHT: f32 = 1000.0;
/// Number of rings in the bokeh.
const COUNT: u32 = 8;
/// Strength of the rings.
const INTENSITY: f32 = 0.8;
/// Rings too weak to see: the reference, sampled from the same mips as strong rings.
const FAINT: f32 = 0.001;
/// Radius in pixels of a disc that shows every ring.
const LARGE: f32 = 70.0;
/// Radius in pixels of a disc that is too small for rings.
const SMALL: f32 = 3.0;
/// Largest relative change of the total light.
const ENERGY_TOLERANCE: f64 = 0.001;
/// Largest relative change of a pixel in the small disc.
const SMALL_TOLERANCE: f32 = 0.05;
/// Largest difference between the qualities as a share of the mean brightness of the disc.
const AGREEMENT: f32 = 0.05;

/// Renders an opaque highlight of one pixel as a disc of `radius` pixels at `quality` with onion rings of `intensity`,
/// and returns the red channel.
async fn render(quality: Quality, radius: f32, intensity: f32) -> Array2<f32> {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: SIDE as u32,
        y: SIDE as u32,
    };
    settings.render.gui = false;
    settings.render.set_farm_quality(quality);
    settings.render.filter.set_mode(FilterMode::BokehCreator);
    settings.defocus.set_defocus_mode(DefocusMode::Twod);
    settings.defocus.circle_of_confusion.size = radius;
    settings.defocus.circle_of_confusion.max_size = LARGE;
    settings.bokeh.noise.intensity = 0.0;
    settings.bokeh.rings.count = COUNT;
    settings.bokeh.rings.intensity = intensity;
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let mut image = Array3::zeros((SIDE, SIDE, 4));
    image.slice_mut(s![.., .., 3]).fill(1.0);
    image.slice_mut(s![CENTRE, CENTRE, ..3]).fill(LIGHT);
    renderer
        .render(settings, image.view_mut(), None, None)
        .await
        .unwrap();
    image.index_axis_move(Axis(2), 0)
}

/// Returns the sum of `image`.
fn total(image: &Array2<f32>) -> f64 {
    image.iter().map(|&value| f64::from(value)).sum()
}

/// Rings redistribute the light of a disc: the total stays, a large disc shows each ring and a small one hardly changes.
#[tokio::test]
#[ignore = "requires a hardware GPU with FLOAT32_FILTERABLE"]
async fn hardware_onion_rings_show_in_large_discs_and_keep_the_light() {
    for quality in [Quality::Accurate, Quality::Unified] {
        for radius in [SMALL, 10.0, 25.0, LARGE] {
            let plain = render(quality, radius, FAINT).await;
            let rings = render(quality, radius, INTENSITY).await;
            let change = total(&rings) / total(&plain) - 1.0;
            assert!(
                change.abs() < ENERGY_TOLERANCE,
                "{quality:?} radius {radius}: {change}"
            );
            assert!(rings.iter().all(|&value| value >= 0.0));

            let ratios: Vec<f32> = (0..(radius * 0.75) as usize)
                .map(|x| rings[[CENTRE, CENTRE + x]] / plain[[CENTRE, CENTRE + x]])
                .collect();
            if radius <= SMALL {
                let worst = ratios.iter().map(|r| (r - 1.0).abs()).fold(0.0, f32::max);
                assert!(worst < SMALL_TOLERANCE, "{quality:?} small disc: {worst}");
            }
            if radius >= LARGE {
                let dark = ratios
                    .windows(2)
                    .filter(|pair| pair[0] >= 1.0 && pair[1] < 1.0)
                    .count();
                // Within 0.75 of the radius lie the rings k with (k + 1/4) / count < 0.75 * 0.75.
                assert_eq!(dark, 5, "{quality:?}: {ratios:?}");
            }
        }
    }
}

/// Both qualities draw the same rings.
#[tokio::test]
#[ignore = "requires a hardware GPU with FLOAT32_FILTERABLE"]
async fn hardware_onion_rings_agree_between_the_qualities() {
    let accurate = render(Quality::Accurate, LARGE, INTENSITY).await;
    let unified = render(Quality::Unified, LARGE, INTENSITY).await;
    let mean = LIGHT / (std::f32::consts::PI * LARGE * LARGE);
    let worst = accurate
        .iter()
        .zip(&unified)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert!(worst < AGREEMENT * mean, "{worst} of {mean}");
}
