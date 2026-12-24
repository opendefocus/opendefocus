//! Hardware tests for the discs of highlights: their energy, shape and place, and what hides them.
use super::tests::{SIZE, frame, total};
use super::*;
use crate::datamodel::{
    IVector4, Settings, UVector2, Vector2, defocus::DefocusMode, render::RenderSpecs,
    settings_to_convolve_settings,
};
use glam::UVec2;
use ndarray::s;

/// Side of the bokeh whose texel the inverse-foreground shift is.
const BOKEH_SIZE: u32 = 64;
/// Radius of the highlights whose place in the frame matters.
const RADIUS: f32 = 12.0;

/// Returns the lens uniform of a frame of `size` (rows, columns), after `enable` switched effects on.
fn lens(size: [usize; 2], enable: fn(&mut Settings)) -> ConvolveSettings {
    let [height, width] = size.map(|side| side as u32);
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: width,
        y: height,
    };
    settings.render.center = Vector2 {
        x: width as f32 * 0.5,
        y: height as f32 * 0.5,
    };
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.non_uniform.inverse_foreground = false;
    enable(&mut settings);
    let full = IVector4 {
        x: 0,
        y: 0,
        z: width as i32,
        w: height as i32,
    };
    let specs = RenderSpecs {
        full_region: full,
        render_region: full,
    };
    settings_to_convolve_settings(&settings, &specs, UVec2::splat(BOKEH_SIZE), 0)
}

/// Returns `highlights` drawn over black through the lens that `enable` sets up, in a frame of `coc` whose front layer
/// lets the share `transmittance` through.
async fn draw_behind(
    transmittance: &Array2<f32>,
    coc: &Array2<f32>,
    enable: fn(&mut Settings),
    highlights: &[Highlight],
) -> Array3<f32> {
    let runner = WgpuRunner::new().await.unwrap();
    let (rows, columns) = coc.dim();
    let canvas = Canvas {
        coc,
        origin: [0, 0],
        unit: 1.0,
        lens: &lens([rows, columns], enable),
        aperture: None,
    };
    let mut render = Array3::zeros((rows, columns, 4));
    splat(
        &runner,
        &mut render.view_mut(),
        &transmittance.view(),
        &canvas,
        highlights,
    )
    .await
    .unwrap();
    render
}

/// Returns `highlights` drawn over black in a frame of `coc` without a front layer, through the lens that `enable` sets
/// up.
async fn draw_through(
    enable: fn(&mut Settings),
    coc: &Array2<f32>,
    highlights: &[Highlight],
) -> Array3<f32> {
    draw_behind(&Array2::ones(coc.dim()), coc, enable, highlights).await
}

/// Returns `highlights` drawn over black in a frame of `coc` without a front layer or lens effects.
async fn draw(coc: &Array2<f32>, highlights: &[Highlight]) -> Array3<f32> {
    draw_through(|_| {}, coc, highlights).await
}

/// Returns the highlight of a white light at row `y` and column `x` whose signed blur is `coc`.
fn light(y: usize, x: usize, coc: f32) -> Highlight {
    Highlight {
        y,
        x,
        radius: coc.abs(),
        coc,
        rgba: [40.0, 40.0, 40.0, 0.0],
        ..Highlight::default()
    }
}

/// Returns the centre (row, column) of the colour drawn into `render`.
fn centroid(render: &Array3<f32>) -> [f32; 2] {
    let (mut sum, mut row, mut column) = (0.0, 0.0, 0.0);
    for ((y, x), value) in render.slice(s![.., .., 0]).indexed_iter() {
        sum += value;
        row += y as f32 * value;
        column += x as f32 * value;
    }
    [row / sum, column / sum]
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A bright pixel is moved entirely onto a disc and the energy is kept.
async fn hardware_a_highlight_becomes_a_disc_with_the_same_energy() {
    let (mut rgba, coc) = frame(6.0, 40.0);
    let before = total(&rgba);
    let highlights = extract(&mut rgba, &coc, 32.0);
    assert_eq!(highlights.len(), 1);
    assert_eq!(
        (highlights[0].rgba[ALPHA], rgba[[20, 20, ALPHA]]),
        (0.0, 40.0)
    );
    assert!(total(&rgba).abs() < 1e-3);
    let render = draw(&coc, &highlights).await;
    assert!((total(&render) - before).abs() < 1e-2);
    assert!(render[[20, 20, 0]] > 0.0 && render[[20, 26, 0]] > 0.0);
    assert_eq!(render[[20, 30, 0]], 0.0);
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// At a pixel aspect of two the disc is squeezed to half its width, and the energy is kept.
async fn hardware_pixel_aspect_squeezes_the_disc() {
    let coc = Array2::from_elem((SIZE, SIZE), 8.0);
    let squeezed: fn(&mut Settings) =
        |settings| settings.defocus.circle_of_confusion.pixel_aspect = 2.0;
    let render = draw_through(squeezed, &coc, &[light(20, 20, 8.0)]).await;
    assert!((total(&render) - 120.0).abs() < 1e-2);
    assert!(render[[28, 20, 0]] > 0.0 && render[[20, 24, 0]] > 0.0);
    assert!(render[[20, 26, 0]] == 0.0 && render[[20, 14, 0]] == 0.0);
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A disc across the frame edge is as bright beside the edge as in its middle.
async fn hardware_a_disc_across_the_frame_edge_is_uniform() {
    let coc = Array2::from_elem((SIZE, SIZE), RADIUS);
    let render = draw(&coc, &[light(20, 30, RADIUS)]).await;
    let (edge, middle) = (render[[20, 39, 0]], render[[20, 30, 0]]);
    assert!(
        (edge / middle - 1.0).abs() < 1e-5,
        "{edge} against {middle}"
    );
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A disc keeps its light through every lens effect, wherever it lies and on both sides of the focus, and no effect
/// draws beyond the reach that is planned for it: at twice the reach no other pixel is lit.
async fn hardware_lens_effects_stay_within_the_planned_reach() {
    let effects: [(&str, fn(&mut Settings)); 8] = [
        ("astigmatism", |settings| {
            settings.non_uniform.astigmatism.enable = true;
        }),
        ("negative astigmatism, axial", |settings| {
            settings.non_uniform.astigmatism.enable = true;
            settings.non_uniform.astigmatism.amount = -1.0;
            settings.non_uniform.inverse_foreground = true;
            settings.non_uniform.axial_aberration.enable = true;
        }),
        ("catseye, wide pixels", |settings| {
            settings.non_uniform.catseye.enable = true;
            settings.defocus.circle_of_confusion.pixel_aspect = 2.0;
        }),
        ("astigmatism, tall pixels", |settings| {
            settings.non_uniform.astigmatism.enable = true;
            settings.defocus.circle_of_confusion.pixel_aspect = 0.5;
        }),
        ("spherical aberration", |settings| {
            settings.non_uniform.spherical_aberration.enable = true;
        }),
        ("coma", |settings| {
            settings.non_uniform.coma.enable = true;
            settings.non_uniform.coma.amount = 1.0;
        }),
        ("shimmer", |settings| {
            settings.non_uniform.shimmer.enable = true;
        }),
        ("barndoors", |settings| {
            settings.non_uniform.barndoors.enable = true;
        }),
    ];
    let size = [200, 400];
    let runner = WgpuRunner::new().await.unwrap();
    for (name, enable) in effects {
        let lens = lens(size, enable);
        let mut changed = 0.0_f32;
        for (y, x) in [(100, 200), (24, 360), (170, 40)] {
            for coc in [-RADIUS, RADIUS] {
                let depth = Array2::from_elem(size, coc);
                let highlight = light(y, x, coc);
                let canvas = Canvas {
                    coc: &depth,
                    origin: [0, 0],
                    unit: 1.0,
                    lens: &lens,
                    aperture: None,
                };
                let scene = DiscScene {
                    coc: &depth,
                    origin: [0, 0],
                    unit: 1.0,
                    lens: &lens,
                    aperture: None,
                    near_map: None,
                };
                let planned = disc(&highlight, &canvas, None);
                let mut renders = Vec::new();
                for reach in [planned.reach, 2.0 * planned.reach] {
                    let mut render = Array3::zeros((size[0], size[1], 4));
                    let (mut target, open) = (render.view_mut(), Array2::ones(size));
                    runner
                        .draw_discs(
                            &mut target,
                            &open.view(),
                            &scene,
                            &[Disc { reach, ..planned }],
                        )
                        .await
                        .unwrap();
                    renders.push(render);
                }
                let light = total(&renders[0]);
                assert!(
                    (light - 120.0).abs() < 0.05,
                    "{name} {y} {x} {coc}: {light}"
                );
                let outside = renders[0].iter().zip(&renders[1]);
                let missed = outside.filter(|(near, far)| **near == 0.0 && **far > 0.0);
                assert_eq!(missed.count(), 0, "{name} {y} {x} {coc}");
                let plain = draw(&depth, &[highlight]).await;
                let effect = (&renders[0] - &plain).mapv(f32::abs);
                changed = effect.fold(changed, |largest, &value| largest.max(value));
            }
        }
        assert!(changed > 0.01, "{name} changes no disc: {changed}");
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A foreground highlight is seen whole over a nearer, more blurred foreground surface, as in the front gather.
async fn hardware_a_foreground_highlight_is_never_hidden() {
    let mut coc = Array2::from_elem((SIZE, SIZE), 6.0);
    let highlights = [light(20, 20, 6.0)];
    let open = draw(&coc, &highlights).await;
    coc.slice_mut(s![22.., ..]).fill(10.0);
    let covered = draw(&coc, &highlights).await;
    assert!((total(&covered) - total(&open)).abs() < 1e-4);
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A background highlight is hidden behind a far surface with a much smaller CoC, away from its silhouette, but
/// not behind a far surface that is about as blurred as itself.
async fn hardware_a_less_blurred_far_surface_hides_a_background_highlight() {
    let left = |image: &Array3<f32>| image.slice(s![.., 8..16, 0]).sum();
    let highlights = [light(20, 20, -RADIUS)];
    let mut coc = Array2::from_elem((SIZE, SIZE), -RADIUS);
    assert!(left(&draw(&coc, &highlights).await) > 0.0);
    for (surface, hidden) in [(-2.0, true), (-10.0, false)] {
        coc.slice_mut(s![.., ..20]).fill(surface);
        let render = draw(&coc, &highlights).await;
        assert_eq!(left(&render) < 1e-3, hidden, "surface CoC {surface}");
    }
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// A blurred strip between the focus and a light throws its sharp shadow into the disc where the rays to the light cross
/// the strip, not where the sharp source shows it, and a stem in front of the strip lets no light through it.
async fn hardware_a_surface_in_between_hides_the_rays_that_cross_it() {
    let (light_at, row) = (100, 60);
    let highlight = light(row, light_at, -60.0);
    let strip = |columns: std::ops::Range<usize>, stem: std::ops::Range<usize>| {
        Array2::from_shape_fn((120, 200), move |(_, x)| {
            if stem.contains(&x) {
                -8.0
            } else if columns.contains(&x) {
                -20.0
            } else {
                -60.0
            }
        })
    };
    let empty = draw(&strip(0..0, 0..0), std::slice::from_ref(&highlight)).await[[row, 80, 0]];
    let narrow = draw(&strip(60..68, 0..0), std::slice::from_ref(&highlight)).await;
    // A ray from column `x` is at `x + (100 - x) / 3` where it crosses the strip.
    for (x, seen) in [(44, 0.0), (48, 0.0), (56, 1.0), (60, 1.0), (64, 1.0)] {
        let pixel = narrow[[row, x, 0]] / empty;
        assert!((pixel - seen).abs() < 0.01, "column {x}: {pixel}");
    }
    let behind_stem = draw(&strip(50..80, 62..65), &[highlight]).await;
    for x in 43..48 {
        assert_eq!(behind_stem[[row, x, 0]], 0.0, "column {x}");
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A sharp or foreground surface hides a background highlight, while another blurred background surface does not.
async fn hardware_only_sharp_or_foreground_surfaces_hide_a_highlight() {
    let sum = |render: &Array3<f32>, columns: std::ops::Range<usize>| {
        render.slice(s![20, columns, 0]).sum()
    };
    let highlights = [light(20, 20, -6.0)];
    let mut coc = Array2::from_elem((SIZE, SIZE), -6.0);
    let open = draw(&coc, &highlights).await;
    coc.slice_mut(s![.., 22..]).fill(0.0);
    let sharp = draw(&coc, &highlights).await;
    assert!(sum(&sharp, 23..40) < 1e-3 && sum(&sharp, 14..22) > 0.0);
    coc.slice_mut(s![.., 22..]).fill(-10.0);
    let blurred = draw(&coc, &highlights).await;
    assert!((sum(&blurred, 14..27) - sum(&open, 14..27)).abs() < 1e-4);
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Two stripes of a frame, each drawn from its own origin, show exactly the disc that the whole frame shows.
async fn hardware_stripes_draw_the_same_disc_as_the_frame() {
    let coc = Array2::from_elem((SIZE, SIZE), -6.0);
    let highlights = [light(20, 20, -6.0)];
    let whole = draw(&coc, &highlights).await;
    let runner = WgpuRunner::new().await.unwrap();
    let lens = lens([SIZE, SIZE], |_| {});
    let mut stripes = Array3::zeros((SIZE, SIZE, 4));
    for rows in [0..17, 17..SIZE] {
        let canvas = Canvas {
            coc: &coc,
            origin: [rows.start, 0],
            unit: 1.0,
            lens: &lens,
            aperture: None,
        };
        let transmittance = Array2::ones((rows.len(), SIZE));
        let mut stripe = stripes.slice_mut(s![rows, .., ..]);
        splat(
            &runner,
            &mut stripe,
            &transmittance.view(),
            &canvas,
            &highlights,
        )
        .await
        .unwrap();
    }
    assert!(
        whole
            .iter()
            .zip(&stripes)
            .all(|(a, b)| (a - b).abs() < 1e-6),
        "a stripe drew a different disc"
    );
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A background highlight behind a blurred foreground is dimmed by the front transmittance, not cut along its
/// silhouette. With eclipsed bokeh the foreground cuts its rays instead, and a light behind the middle of the foreground
/// is gone.
async fn hardware_a_blurred_foreground_dims_or_eclipses_a_background_highlight() {
    let highlights = [light(20, 20, -6.0)];
    let mut coc = Array2::from_elem((SIZE, SIZE), -6.0);
    let open = draw(&coc, &highlights).await;
    let mut transmittance = Array2::ones((SIZE, SIZE));
    coc.slice_mut(s![.., 22..]).fill(10.0);
    transmittance.slice_mut(s![.., 22..]).fill(0.25);
    let sum = |image: &Array3<f32>| image.slice(s![20, 23..27, 0]).sum();
    let dimmed = draw_behind(&transmittance, &coc, |_| {}, &highlights).await;
    assert!(sum(&open) > 0.0);
    assert!((sum(&dimmed) - 0.25 * sum(&open)).abs() < 1e-4 * sum(&open));
    let eclipsed: fn(&mut Settings) = |settings| settings.non_uniform.eclipsed_bokeh = true;
    let cut = draw_behind(&transmittance, &coc, eclipsed, &highlights).await;
    assert!(total(&cut) > 0.0 && total(&cut) < 0.9 * total(&open));
    coc.fill(10.0);
    let gone = draw_behind(&transmittance, &coc, eclipsed, &highlights).await;
    assert!(total(&gone) < 1e-3 * total(&open), "{}", total(&gone));
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A plain foreground disc moves by the inverse-foreground shift times its radius, as Accurate's gather draws it;
/// a background disc stays centred.
async fn hardware_a_foreground_disc_takes_the_inverse_foreground_shift() {
    let shifted: fn(&mut Settings) = |settings| settings.non_uniform.inverse_foreground = true;
    let shift = crate::runners::disc_shift(Some(&lens([SIZE, SIZE], shifted)));
    assert!(shift.length() > 0.0);
    for coc in [8.0, -8.0] {
        let depth = Array2::from_elem((SIZE, SIZE), coc);
        let render = draw_through(shifted, &depth, &[light(20, 20, coc)]).await;
        let [row, column] = centroid(&render);
        let expected = Vec2::splat(20.0) + if coc > 0.0 { shift * coc } else { Vec2::ZERO };
        assert!(
            (row - expected.y).abs() < 0.02 && (column - expected.x).abs() < 0.02,
            "{coc}: ({row}, {column}) against {expected}"
        );
    }
}
