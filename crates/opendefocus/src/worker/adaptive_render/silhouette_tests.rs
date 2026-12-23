//! Hardware tests that a sharp, bright subject over a strongly blurred background keeps an antialiased silhouette and
//! does not glow, also when the depth misses the edge of the colour.
use ndarray::{Array2, Array3};

use crate::{
    OpenDefocusRenderer,
    datamodel::{Settings, defocus::DefocusMode, render::Quality},
};

/// Frame side in pixels.
const SIDE: usize = 128;
/// Centre of the subject, off the pixel grid so that its edge covers pixels by varying amounts.
const CENTER: (f32, f32) = (63.8, 64.3);
/// Radius of the disc that is the subject, in pixels.
const RADIUS: f32 = 24.0;
/// Colour of the subject.
const SUBJECT: [f32; 3] = [2.0, 1.0, 0.1];
/// Colour of the background.
const BACKGROUND: [f32; 3] = [0.02, 0.02, 0.03];
/// `CoC` of the background in pixels.
const BACKGROUND_COC: f32 = -16.0;
/// Distances outside the silhouette between which a glow is measured.
const GLOW_RING: std::ops::Range<f32> = 5.0..20.0;
/// Largest red of the background in that ring. One pixel row of the subject left in the background reached 0.08 to 0.11;
/// Unified's half-size gather keeps up to 0.04 for a subject just behind focus.
const MAX_RING_RED: f32 = 0.045;

/// Distance of pixel `(x, y)` from the silhouette, negative inside the subject.
fn distance(x: usize, y: usize) -> f32 {
    (x as f32 - CENTER.0).hypot(y as f32 - CENTER.1) - RADIUS
}

/// Share of pixel `(x, y)` that the subject covers.
fn coverage(x: usize, y: usize) -> f32 {
    (0.5 - distance(x, y)).clamp(0.0, 1.0)
}

/// The antialiased subject over the background.
fn plate() -> Array3<f32> {
    Array3::from_shape_fn((SIDE, SIDE, 4), |(y, x, channel)| {
        if channel == 3 {
            return 1.0;
        }
        let share = coverage(x, y);
        SUBJECT[channel] * share + BACKGROUND[channel] * (1.0 - share)
    })
}

/// Renders `image` with `coc` as direct `CoC` input.
async fn render(mut image: Array3<f32>, coc: Array2<f32>, quality: Quality) -> Array3<f32> {
    let mut settings = Settings::default();
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = -BACKGROUND_COC;
    settings.render.set_quality(quality);
    settings.render.set_farm_quality(quality);
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    renderer
        .render(settings, image.view_mut(), Some(coc), None)
        .await
        .unwrap();
    image
}

/// Share of the subject in the depth of pixel `(x, y)`, for every depth edge that has to render cleanly.
const DEPTH_EDGES: [(&str, fn(usize, usize) -> f32); 4] = [
    ("aligned", |x, y| f32::from(coverage(x, y) >= 0.5)),
    ("antialiased", coverage),
    ("filtered", |x, y| {
        let t = (0.5 - distance(x, y) / 5.0).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }),
    ("one pixel small", |x, y| f32::from(distance(x, y) < -1.0)),
];

/// Asserts that `output` has no glow of the subject in the ring and the plate's coverage along the silhouette.
fn assert_clean_silhouette(output: &Array3<f32>, label: &str) {
    for ((y, x, _), &red) in output.slice(ndarray::s![.., .., ..1]).indexed_iter() {
        let expected = SUBJECT[0] * coverage(x, y);
        assert!(
            !GLOW_RING.contains(&distance(x, y)) || red < MAX_RING_RED,
            "{label}: glow of {red} at ({x}, {y})"
        );
        assert!(
            distance(x, y) >= 1.0 || (red - expected).abs() < 0.25 * SUBJECT[0],
            "{label}: edge {red} for {expected} at ({x}, {y})"
        );
    }
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// The subject's colour does not spread into the blurred background, and its edge keeps the coverage of the plate.
async fn hardware_sharp_silhouette_is_antialiased_and_does_not_glow() {
    for quality in [Quality::Accurate, Quality::Unified] {
        for subject_coc in [0.0f32, 0.3, -0.3] {
            for (name, share) in DEPTH_EDGES {
                let coc = Array2::from_shape_fn((SIDE, SIDE), |(y, x)| {
                    BACKGROUND_COC + (subject_coc - BACKGROUND_COC) * share(x, y)
                });
                let output = render(plate(), coc, quality).await;
                let label = format!("{quality:?}, subject at {subject_coc}, {name} depth");
                assert_clean_silhouette(&output, &label);
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// A light of the background right beside the silhouette is no mixture with the subject, so it keeps its bokeh.
async fn hardware_background_light_beside_silhouette_keeps_its_bokeh() {
    let mut image = plate();
    let light = (CENTER.0 as usize + RADIUS as usize + 3, CENTER.1 as usize);
    image[[light.1, light.0, 2]] = 50.0;
    let coc = Array2::from_shape_fn((SIDE, SIDE), |(y, x)| {
        if coverage(x, y) >= 0.5 {
            0.0
        } else {
            BACKGROUND_COC
        }
    });
    let output = render(image, coc, Quality::Accurate).await;
    let blue = output[[light.1, light.0 + 8, 2]];
    assert!(blue > 2.0 * BACKGROUND[2], "bokeh lost: {blue}");
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// Where an edge inside the background crosses the silhouette of a darker subject, the darker side of that edge has the
/// colour of a mixture of the subject and the brighter side. It stays background: no pixel of it is drawn sharp.
async fn hardware_background_edge_crossing_a_dark_silhouette_stays_background() {
    let on_subject = |x: usize, y: usize| x + y < SIDE;
    let image = Array3::from_shape_fn((SIDE, SIDE, 4), |(y, x, channel)| {
        if channel == 3 {
            1.0
        } else if on_subject(x, y) {
            0.05
        } else if y < SIDE / 2 {
            0.15
        } else {
            0.6
        }
    });
    let coc = Array2::from_shape_fn((SIDE, SIDE), |(y, x)| {
        if on_subject(x, y) {
            0.0
        } else {
            BACKGROUND_COC
        }
    });
    let output = render(image, coc, Quality::Accurate).await;
    // The background is blurred, so along the silhouette pixels 4 px apart differ little.
    for y in SIDE / 2 - 8..SIDE / 2 + 8 {
        let edge = (0..SIDE).find(|&x| !on_subject(x, y)).unwrap();
        let step = (output[[y, edge, 0]] - output[[y, edge + 4, 0]]).abs();
        assert!(step < 0.1, "speck with a step of {step} at ({edge}, {y})");
    }
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// An edge pixel whose colour is only about a mixture counts as less of the subject than its colour shows. It must not
/// keep the light of that difference: it stayed as a bright dot where the background's blur is brighter than the
/// background right beside the silhouette.
async fn hardware_uncertain_edge_pixels_are_no_bright_dots() {
    /// First column of the background.
    const EDGE: usize = SIDE / 2;
    /// Columns of the background that are dark, narrower than its blur.
    const DARK_COLUMNS: usize = 10;
    /// Values of the subject, of the dark columns and of the background behind them.
    const VALUES: [f32; 3] = [0.8, 0.1, 0.9];
    /// Share of the subject in the edge pixels.
    const SHARE: f32 = 0.6;
    /// How far red and green of the edge pixels are off that mixture.
    const OFFSET: f32 = 0.16;
    let [subject, dark, bright] = VALUES;
    let image = Array3::from_shape_fn((SIDE, SIDE, 4), |(_, x, channel)| match (x, channel) {
        (_, 3) => 1.0,
        (EDGE, _) => {
            let mixture = subject * SHARE + dark * (1.0 - SHARE);
            mixture + OFFSET * [1.0, -1.0, 0.0][channel]
        }
        (..EDGE, _) => subject,
        _ if x < EDGE + DARK_COLUMNS => dark,
        _ => bright,
    });
    let coc = Array2::from_shape_fn(
        (SIDE, SIDE),
        |(_, x)| {
            if x < EDGE { 0.0 } else { BACKGROUND_COC }
        },
    );
    for quality in [Quality::Accurate, Quality::Unified] {
        let output = render(image.clone(), coc.clone(), quality).await;
        let row = SIDE / 2;
        let (edge, behind) = (output[[row, EDGE, 2]], output[[row, EDGE + 1, 2]]);
        let most = subject * SHARE + behind * (1.0 - SHARE);
        assert!(
            edge < most + 0.02,
            "{quality:?}: {edge} beside {behind}, at most {most} expected"
        );
    }
}
