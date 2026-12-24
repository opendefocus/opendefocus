//! Hardware tests of coma: the shape of an off-axis disc in both qualities, its light and centre, coma together with the
//! other lens effects, and that a disabled effect changes nothing.
use glam::Vec2;
use ndarray::{Array2, Array3, Axis, s};

use crate::{
    OpenDefocusRenderer, coma,
    datamodel::{Settings, UVector2, defocus::DefocusMode, render::FilterMode, render::Quality},
};

/// Frame size in pixels (rows, columns).
const FRAME: [usize; 2] = [240, 320];
/// Row and column of the light, near the corner of the top left.
const LIGHT: [usize; 2] = [52, 60];
/// Radius of the discs in pixels, above the radius at which coma has faded in.
const RADIUS: f32 = 32.0;
/// Peak value of the light.
const PEAK: f32 = 100.0;
/// Largest relative change of the light of a lone disc.
const ENERGY_TOLERANCE: f32 = 0.005;
/// Largest shift in pixels of the centre of a lone disc.
const CENTRE_TOLERANCE: f32 = 0.1;
/// Largest share of the light of a lone pixel that coma puts elsewhere than its map does. Unified's highlights keep the
/// block of their pixel, which misplaces 3 % of a plain disc too.
const SHAPE_TOLERANCE: f32 = 0.01;

/// Returns settings of a frame of [`FRAME`] at `quality` with coma of `amount`, or without it.
fn settings(quality: Quality, amount: Option<f32>) -> Settings {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: FRAME[1] as u32,
        y: FRAME[0] as u32,
    };
    settings.render.gui = false;
    settings.render.set_quality(quality);
    settings.render.set_farm_quality(quality);
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = RADIUS;
    if let Some(amount) = amount {
        settings.non_uniform.coma.enable = true;
        settings.non_uniform.coma.amount = amount;
    }
    settings
}

/// Renders a light of `side` pixels at [`LIGHT`] on black with a CoC of `coc` everywhere, and returns all channels.
async fn render_light(mut settings: Settings, side: usize, coc: f32) -> Array3<f32> {
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let mut image = Array3::<f32>::zeros((FRAME[0], FRAME[1], 4));
    let half = side / 2;
    image
        .slice_mut(s![
            LIGHT[0] - half..=LIGHT[0] + half,
            LIGHT[1] - half..=LIGHT[1] + half,
            ..
        ])
        .fill(PEAK / (side * side) as f32);
    let depth = Array2::from_elem((FRAME[0], FRAME[1]), coc);
    renderer
        .render(settings, image.view_mut(), Some(depth), None)
        .await
        .unwrap();
    image
}

/// Returns the light of `channel` in `image`, and its centre (row, column).
fn light_of(image: &Array3<f32>, channel: usize) -> (f32, [f32; 2]) {
    let (mut total, mut moment) = (0.0_f64, [0.0_f64; 2]);
    for ((y, x), &value) in image.index_axis(Axis(2), channel).indexed_iter() {
        total += f64::from(value);
        moment[0] += y as f64 * f64::from(value);
        moment[1] += x as f64 * f64::from(value);
    }
    (total as f32, moment.map(|value| (value / total) as f32))
}

/// Returns the share of the light by which `channel` of the two images differs.
fn difference(a: &Array3<f32>, b: &Array3<f32>, channel: usize) -> f32 {
    let (a, b) = (
        a.index_axis(Axis(2), channel),
        b.index_axis(Axis(2), channel),
    );
    0.5 * (&a - &b).mapv(f32::abs).sum() / b.sum()
}

/// Returns the disc of a pixel at [`LIGHT`] with coma of `amount`, as the map of the rays draws it, in all channels.
fn expected_disc(amount: f32) -> Array3<f32> {
    let centre = Vec2::new(FRAME[1] as f32, FRAME[0] as f32) * 0.5;
    let light = Vec2::new(LIGHT[1] as f32, LIGHT[0] as f32);
    let vector = coma::vector(amount, light - centre, centre.length());
    let mut disc = Array3::from_shape_fn((FRAME[0], FRAME[1], 4), |(y, x, _)| {
        let offset = light - Vec2::new(x as f32, y as f32);
        let (pupil, brightness) = coma::warp(offset / RADIUS, vector);
        brightness * (RADIUS - pupil.length() * RADIUS + 0.5).clamp(0.0, 1.0)
    });
    let total = disc.index_axis(Axis(2), 0).sum();
    disc *= PEAK / total;
    disc
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Both qualities draw the disc that the map of the rays gives, in front of the focus and behind it, for both signs.
async fn hardware_coma_draws_the_disc_of_its_rays() {
    for quality in [Quality::Accurate, Quality::Unified] {
        for coc in [-RADIUS, RADIUS] {
            let mut plain = 0.0;
            for amount in [0.0, 1.0, -0.6] {
                let mut lens = settings(quality, Some(amount));
                // The shift of an inverted foreground disc is part of the lens, not of coma.
                lens.non_uniform.inverse_foreground = false;
                let disc = render_light(lens, 1, coc).await;
                let error = difference(&disc, &expected_disc(amount), 0);
                if amount == 0.0 {
                    plain = error;
                }
                assert!(
                    error < plain + SHAPE_TOLERANCE,
                    "{quality:?} coc {coc} amount {amount}: {error} of the light is misplaced, {plain} without coma"
                );
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A disc keeps its light and its centre, for a pixel, which Unified scatters, and for a block, which it samples.
async fn hardware_coma_keeps_the_light_and_the_centre() {
    for quality in [Quality::Accurate, Quality::Unified] {
        for side in [1, 9] {
            for coc in [-RADIUS, RADIUS] {
                let plain = render_light(settings(quality, None), side, coc).await;
                let (light, centre) = light_of(&plain, 3);
                for amount in [1.0, -1.0] {
                    let disc = render_light(settings(quality, Some(amount)), side, coc).await;
                    let (after, moved) = light_of(&disc, 3);
                    let shift = (moved[0] - centre[0]).hypot(moved[1] - centre[1]);
                    let name = format!("{quality:?} side {side} coc {coc} amount {amount}");
                    assert!(
                        (after / light - 1.0).abs() < ENERGY_TOLERANCE,
                        "{name}: {after}"
                    );
                    assert!(shift < CENTRE_TOLERANCE, "{name}: moved by {shift}");
                }
            }
        }
    }
}

/// One lens effect or aperture that coma is combined with.
type Effect = (&'static str, fn(&mut Settings));

/// The other lens effects and an aperture image.
const EFFECTS: [Effect; 6] = [
    ("catseye", |settings| {
        settings.non_uniform.catseye.enable = true;
    }),
    ("barndoors", |settings| {
        settings.non_uniform.barndoors.enable = true;
        settings.non_uniform.barndoors.amount = 1.0;
    }),
    ("astigmatism", |settings| {
        settings.non_uniform.astigmatism.enable = true;
    }),
    ("axial aberration", |settings| {
        settings.non_uniform.axial_aberration.enable = true;
        settings.non_uniform.axial_aberration.amount = 1.0;
    }),
    ("spherical aberration", |settings| {
        settings.non_uniform.spherical_aberration.enable = true;
        settings.non_uniform.spherical_aberration.amount = 1.0;
    }),
    ("aperture image", |settings| {
        settings.render.filter.mode = FilterMode::BokehCreator as i32;
    }),
];

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// The gather of Accurate and the scatter of Unified, which each have the maths of every effect, draw the same disc for
/// coma with each other effect, and no colour of it differs more than without coma.
async fn hardware_coma_agrees_between_qualities_with_other_effects() {
    for (name, enable) in EFFECTS {
        for coc in [-RADIUS, RADIUS] {
            let mut errors = [[0.0; 3]; 2];
            for (errors, amount) in errors.iter_mut().zip([None, Some(1.0)]) {
                let mut discs = Vec::new();
                for quality in [Quality::Accurate, Quality::Unified] {
                    let mut lens = settings(quality, amount);
                    enable(&mut lens);
                    discs.push(render_light(lens, 1, coc).await);
                }
                *errors = std::array::from_fn(|channel| difference(&discs[1], &discs[0], channel));
            }
            let [plain, coma] = errors;
            for (plain, coma) in plain.into_iter().zip(coma) {
                assert!(
                    coma < plain + SHAPE_TOLERANCE,
                    "{name} coc {coc}: {coma} of the light differs, {plain} without coma"
                );
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// An enabled effect without amount renders exactly as the lens without it.
async fn hardware_coma_without_amount_changes_nothing() {
    for quality in [Quality::Accurate, Quality::Unified] {
        for coc in [-RADIUS, RADIUS] {
            let plain = render_light(settings(quality, None), 3, coc).await;
            let zero = render_light(settings(quality, Some(0.0)), 3, coc).await;
            assert_eq!(plain, zero, "{quality:?} coc {coc}");
        }
    }
}
