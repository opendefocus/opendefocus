//! Hardware tests that the lens draws a light from the other side in front of focus: the effects that cut a disc, and the
//! shape of the bokeh.
use ndarray::{Array2, Array3, s};

use crate::{
    OpenDefocusRenderer,
    datamodel::{
        Settings, UVector2,
        bokeh_creator::FilterType,
        defocus::DefocusMode,
        render::{FilterMode, Quality},
    },
};

/// Width of the frame in pixels.
const WIDTH: usize = 480;
/// Height of the frame in pixels.
const HEIGHT: usize = 270;
/// Column and row of the light, near the left edge at half height.
const LIGHT: (usize, usize) = (53, 135);
/// Blur radius in pixels.
const RADIUS: f32 = 30.0;
/// Largest difference between the shifts of the two discs, as a share of the shift. Barndoors cut by where a pixel lies
/// in the frame, which differs a little between the two sides of the light.
const TOLERANCE: f32 = 0.12;

/// Largest share of the light that may lie elsewhere than in the turned bokeh. An unturned triangle has a sixth of its light
/// elsewhere. The 2D mode reads the bokeh without its smaller versions, which draws its edge a little sharper.
const SHAPE_TOLERANCE: f32 = 0.04;

/// Renders the light as `settings` draw it at the depth `coc`, or everywhere with that blur for the 2D mode.
async fn render(mut settings: Settings, coc: f32, quality: Quality) -> Array3<f32> {
    settings.render.resolution = UVector2 {
        x: WIDTH as u32,
        y: HEIGHT as u32,
    };
    settings.render.set_quality(quality);
    settings.render.set_farm_quality(quality);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = RADIUS;
    settings.defocus.circle_of_confusion.size = RADIUS;
    let mut image = Array3::zeros((HEIGHT, WIDTH, 4));
    image
        .slice_mut(s![LIGHT.1, LIGHT.0, ..])
        .assign(&ndarray::arr1(&[1000.0, 1000.0, 1000.0, 1.0]));
    let depth = (settings.defocus.defocus_mode() == DefocusMode::Depth)
        .then(|| Array2::from_elem((HEIGHT, WIDTH), coc));
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    renderer
        .render(settings, image.view_mut(), depth, None)
        .await
        .unwrap();
    image
}

/// Returns how far the light moves to the right, in pixels, when a frame at the depth `coc` is rendered.
async fn shift(mut settings: Settings, coc: f32, quality: Quality) -> f32 {
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    let image = render(settings, coc, quality).await;
    let (mut sum, mut moment) = (0.0, 0.0);
    for ((_, x), &value) in image.slice(s![.., .., 0]).indexed_iter() {
        sum += value;
        moment += value * x as f32;
    }
    moment / sum - LIGHT.0 as f32
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// Light rays cross in the focus, so the same edge of the lens cuts a disc in front of focus from the other side. With
/// Inverse Foreground off, of all effects or of the one, both discs are cut from the same side.
async fn hardware_cuts_are_mirrored_in_front_of_focus() {
    let mut catseye = Settings::default();
    catseye.non_uniform.catseye.enable = true;
    catseye.non_uniform.catseye.amount = 0.8;
    let mut barndoors = Settings::default();
    barndoors.non_uniform.barndoors.enable = true;
    barndoors.non_uniform.barndoors.amount = 1.0;
    barndoors.non_uniform.barndoors.left = 30.0;
    for (name, settings) in [("catseye", catseye), ("barndoors", barndoors)] {
        for quality in [Quality::Accurate, Quality::Unified] {
            let behind = shift(settings.clone(), -RADIUS, quality).await;
            assert!(behind.abs() > 3.0, "{name} {quality:?}: {behind}");
            let front = shift(settings.clone(), RADIUS, quality).await;
            assert!(
                (behind + front).abs() < TOLERANCE * behind.abs(),
                "{name} {quality:?}: {behind} and {front}"
            );
            let mut all_off = settings.clone();
            all_off.non_uniform.inverse_foreground = false;
            let mut own_off = settings.clone();
            own_off.non_uniform.catseye.inverse_foreground = false;
            own_off.non_uniform.barndoors.inverse_foreground = false;
            for off in [all_off, own_off] {
                let front = shift(off, RADIUS, quality).await;
                assert!(
                    (behind - front).abs() < TOLERANCE * behind.abs(),
                    "{name} {quality:?}, not mirrored: {behind} and {front}"
                );
            }
        }
    }
}

/// Returns the pixels around the light in `image`, turned by half a turn around it if `turned`.
fn bokeh(image: &Array3<f32>, turned: bool) -> Array2<f32> {
    let reach = RADIUS as usize + 4;
    let part = image.slice(s![
        LIGHT.1 - reach..=LIGHT.1 + reach,
        LIGHT.0 - reach..=LIGHT.0 + reach,
        0
    ]);
    if turned {
        part.slice(s![..;-1, ..;-1]).to_owned()
    } else {
        part.to_owned()
    }
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// A triangular bokeh is turned by half a turn in front of the focus. It is not with Inverse Foreground off, and not in
/// the 2D mode, which has no focus.
async fn hardware_the_bokeh_shape_is_turned_in_front_of_focus() {
    let mut settings = Settings::default();
    settings.render.filter.mode = FilterMode::BokehCreator.into();
    settings.bokeh.filter_type = FilterType::Blade.into();
    settings.bokeh.blades = 3;
    settings.bokeh.curvature = 0.0;
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    let mut kept = settings.clone();
    kept.non_uniform.inverse_foreground = false;
    let mut flat = settings.clone();
    flat.defocus.set_defocus_mode(DefocusMode::Twod);
    for quality in [Quality::Accurate, Quality::Unified] {
        let behind = render(settings.clone(), -RADIUS, quality).await;
        let upright = bokeh(&behind, false);
        let misplaced =
            |other: Array2<f32>| 0.5 * (other - &upright).mapv(f32::abs).sum() / upright.sum();
        assert!(misplaced(bokeh(&behind, true)) > 0.12, "{quality:?}");
        for (name, settings, turned) in [
            ("front", &settings, true),
            ("not inverted", &kept, false),
            ("2D", &flat, false),
        ] {
            let front = render(settings.clone(), RADIUS, quality).await;
            let share = misplaced(bokeh(&front, turned));
            assert!(share < SHAPE_TOLERANCE, "{name} {quality:?}: {share}");
        }
    }
}
