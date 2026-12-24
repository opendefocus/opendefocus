//! Hardware tests that a sharp, bright subject over a strongly blurred background keeps an antialiased silhouette and
//! does not glow, also when the depth misses the edge of the colour.
use ndarray::{Array2, Array3};

use crate::{
    OpenDefocusRenderer,
    datamodel::{
        Settings,
        defocus::DefocusMode,
        render::{FilterMode, Quality},
    },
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
async fn render(image: Array3<f32>, coc: Array2<f32>, quality: Quality) -> Array3<f32> {
    render_with(Settings::default(), image, coc, quality).await
}

/// Renders `image` with `coc` as direct `CoC` input and the lens of `settings`.
async fn render_with(
    mut settings: Settings,
    mut image: Array3<f32>,
    coc: Array2<f32>,
    quality: Quality,
) -> Array3<f32> {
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

/// Largest change along a dark surface from a bump of half a pixel in the `CoC` of one pixel. The pixel beside the bump
/// took the colour of the bright background.
const MAX_BUMP_CHANGE: f32 = 0.05;

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A small bump in the depth of a dark surface, a few pixels from its silhouette against a bright background, is not
/// taken for the silhouette itself.
async fn hardware_bump_beside_a_silhouette_leaves_no_bright_dots() {
    let (bump, silhouette) = (40, 43);
    let plate = Array3::from_shape_fn((SIDE, SIDE, 4), |(_, x, channel)| match (x, channel) {
        (_, 3) => 1.0,
        (x, _) if x >= silhouette => 2.0,
        (x, 1..) if x > bump => 0.0,
        _ => 0.01,
    });
    let row = SIDE / 2;
    let coc = Array2::from_shape_fn((SIDE, SIDE), |(y, x)| match x {
        x if x >= silhouette => BACKGROUND_COC,
        x if (y, x) == (row, bump - 1) => -4.0,
        _ => -4.5,
    });
    for quality in [Quality::Accurate, Quality::Unified] {
        let output = render(plate.clone(), coc.clone(), quality).await;
        for x in 0..silhouette {
            let [here, even] = [row, row / 2].map(|y| output[[y, x, 0]]);
            assert!(
                (here - even).abs() < MAX_BUMP_CHANGE,
                "{quality:?} column {x}: {here} against {even}"
            );
        }
    }
}

/// Largest step between neighbouring pixels where a blurred subject meets a less blurred surface behind it. The blur
/// itself steps by up to 0.11; the subject's blur ended in a step of 0.22 to 0.44 at the silhouette.
const MAX_BLURRED_STEP: f32 = 0.12;

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// A surface in front of the focus continues behind a more blurred subject, so the subject's blur has no hard edge.
async fn hardware_blurred_silhouette_over_a_near_surface_has_no_hard_edge() {
    for quality in [Quality::Accurate, Quality::Unified] {
        for behind in [3.0f32, 6.0] {
            let coc = Array2::from_shape_fn((SIDE, SIDE), |(y, x)| {
                if coverage(x, y) >= 0.5 {
                    -BACKGROUND_COC
                } else {
                    behind
                }
            });
            let output = render(plate(), coc, quality).await;
            let red = output.slice(ndarray::s![.., .., 0]);
            let step = red
                .windows((2, 2))
                .into_iter()
                .map(|w| {
                    (w[[0, 0]] - w[[0, 1]])
                        .abs()
                        .max((w[[0, 0]] - w[[1, 0]]).abs())
                })
                .fold(0.0f32, f32::max);
            assert!(
                step < MAX_BLURRED_STEP,
                "{quality:?}, surface at {behind}: step of {step}"
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// With axial aberration the blur of a slightly blurred surface can reach the pixel beside a silhouette in some
/// channels only. The others show what lies there instead of black, so a uniform image stays uniform.
async fn hardware_axial_channel_without_local_light_is_not_dark() {
    for step in 0..12 {
        let behind = 0.9 + 0.05 * step as f32;
        let coc = Array2::from_shape_fn((SIDE, SIDE), |(y, x)| {
            if coverage(x, y) >= 0.5 {
                -BACKGROUND_COC
            } else {
                behind
            }
        });
        let mut settings = Settings::default();
        settings.render.filter.set_mode(FilterMode::BokehCreator);
        settings.non_uniform.axial_aberration.enable = true;
        settings.non_uniform.axial_aberration.amount = 0.2;
        let image = Array3::from_elem((SIDE, SIDE, 4), 1.0);
        let output = render_with(settings, image, coc, Quality::Accurate).await;
        let darkest = output.iter().copied().fold(f32::MAX, f32::min);
        assert!(darkest > 0.98, "surface at {behind}: {darkest}");
    }
}

/// Largest difference between a pixel and the median of its neighbourhood, relative to that median. Pixels that stayed
/// in front while those around them moved behind the stem, or took the stem for a slope through the focus, differed by 0.36 to 0.87.
const MAX_ODD_PIXEL: f32 = 0.05;

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// Where a curved stem in front of the focus crosses the edge between two less blurred surfaces, all three of a
/// different depth, no single pixels differ from those around them.
async fn hardware_three_near_surfaces_leave_no_odd_pixels() {
    const STEM: f32 = -BACKGROUND_COC;
    for (left, right) in [(14.5f32, 10.0f32), (11.0, 7.0)] {
        let surface = |x: usize, y: usize| {
            let (x, y) = (x as f32, y as f32);
            let stem = 76.0 - 0.6 * y - (y / 40.0).powi(2);
            if (x - stem).abs() <= 2.0 {
                (STEM, 0.02)
            } else if y - 0.5 * x > 20.0 {
                (left + 0.01 * y, 0.1)
            } else {
                (right + 0.02 * y, 0.4)
            }
        };
        let coc = Array2::from_shape_fn((SIDE, SIDE), |(y, x)| surface(x, y).0);
        let image = Array3::from_shape_fn((SIDE, SIDE, 4), |(y, x, channel)| {
            if channel == 3 { 1.0 } else { surface(x, y).1 }
        });
        for quality in [Quality::Accurate, Quality::Unified] {
            let output = render(image.clone(), coc.clone(), quality).await;
            let odd = output
                .slice(ndarray::s![.., .., 0])
                .windows((3, 3))
                .into_iter()
                .map(|window| {
                    let mut values: Vec<f32> = window.iter().copied().collect();
                    values.sort_by(f32::total_cmp);
                    (window[[1, 1]] - values[4]).abs() / values[4]
                })
                .fold(0.0f32, f32::max);
            assert!(
                odd < MAX_ODD_PIXEL,
                "{quality:?}, surfaces at {left} and {right}: {odd}"
            );
        }
    }
}

/// Share of pixel `(x, y)` that `inside` holds for, from 16 by 16 samples.
fn sampled_share(x: usize, y: usize, inside: impl Fn(f32, f32) -> bool) -> f32 {
    const SAMPLES: usize = 16;
    let at = |pixel: usize, sample: usize| pixel as f32 + (sample as f32 + 0.5) / SAMPLES as f32;
    let hits = (0..SAMPLES * SAMPLES)
        .filter(|sample| inside(at(x, sample % SAMPLES), at(y, sample / SAMPLES)))
        .count();
    hits as f32 / (SAMPLES * SAMPLES) as f32
}

/// Renders a black subject before a background with one light and returns how much of the disc of that light it hides per
/// pixel. `share` is the part of a pixel that the subject covers. Its colour is antialiased or, like its depth, `jagged`.
async fn hidden_share(
    share: impl Fn(usize, usize) -> f32,
    jagged: bool,
    quality: Quality,
) -> Array2<f32> {
    const LIGHT: (usize, usize) = (78, 64);
    let frame = (SIDE, SIDE);
    let subject = Array2::from_shape_fn(frame, |(y, x)| share(x, y));
    let depth = subject.mapv(|share| f32::from(share >= 0.5));
    let light = |x: usize, y: usize| x.abs_diff(LIGHT.0) <= 1 && y.abs_diff(LIGHT.1) <= 1;
    let picture = |covered: &Array2<f32>| {
        Array3::from_shape_fn((SIDE, SIDE, 4), |(y, x, channel)| match channel {
            3 => 1.0,
            _ if light(x, y) => 50.0,
            _ => 0.02 * (1.0 - covered[[y, x]]),
        })
    };
    let coc = depth.mapv(|subject| BACKGROUND_COC * (1.0 - subject));
    let front = render(
        picture(if jagged { &depth } else { &subject }),
        coc,
        quality,
    )
    .await;
    let open = Array2::from_elem(frame, BACKGROUND_COC);
    let behind = render(picture(&Array2::zeros(frame)), open, quality).await;
    Array2::from_shape_fn(frame, |(y, x)| 1.0 - front[[y, x, 0]] / behind[[y, x, 0]])
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// The slanted edge of a sharp subject covers the disc of a light behind it by the share of each pixel that it covers, also
/// where neither the depth nor the colour is antialiased. Its corners stay square.
async fn hardware_a_slanted_silhouette_shows_no_stair_steps_before_a_light() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let share = |x, y| sampled_share(x, y, |x, y| x < 41.3 + 0.4 * y);
        for jagged in [false, true] {
            let hidden = hidden_share(share, jagged, quality).await;
            for y in 58..71 {
                for x in 60..75 {
                    let (hidden, share) = (hidden[[y, x]], share(x, y));
                    assert!(
                        (hidden - share).abs() < 0.3,
                        "{quality:?}, jagged {jagged}: {hidden} for {share} at ({x}, {y})"
                    );
                }
            }
        }
        let corner = |x: usize, y: usize| f32::from(x < 70 && y < 64);
        let hidden = hidden_share(corner, true, quality).await;
        for (y, x) in (58..71).flat_map(|y| (66..75).map(move |x| (y, x))) {
            let (hidden, share) = (hidden[[y, x]], corner(x, y));
            assert!(
                (hidden - share).abs() < 0.02,
                "{quality:?}, corner: {hidden} for {share} at ({x}, {y})"
            );
        }
    }
}
