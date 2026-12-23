//! Tests of the CoC offset over the frame, in regions and proxies, and of the largest radius.
use super::*;
use crate::datamodel::{UVector2, Vector2};

/// Settings of a 1920x1080 frame, `proxy` times the full size, with curvature of `amount` and the lens centre at the
/// share `centre` (x, y) of the frame.
fn settings(proxy: f32, amount: f32, centre: [f32; 2]) -> Settings {
    let mut settings = Settings::default();
    let (width, height) = (1920.0 * proxy, 1080.0 * proxy);
    settings.render.resolution = UVector2 {
        x: width as u32,
        y: height as u32,
    };
    settings.render.center = Vector2 {
        x: width * centre[0],
        y: height * centre[1],
    };
    settings.defocus.proxy_scale = Some(proxy);
    settings.defocus.circle_of_confusion.size = 12.0;
    settings.non_uniform.field_curvature.enable = true;
    settings.non_uniform.field_curvature.amount = amount;
    settings
}

/// Returns a CoC of 3 over the region from `origin` (x, y) with `size` (width, height), bent as `settings` ask.
fn bent(settings: &Settings, origin: [i32; 2], size: [usize; 2]) -> Array2<f32> {
    let mut coc = Array2::from_elem((size[1], size[0]), 3.0);
    if let Some(curvature) = FieldCurvature::new(settings) {
        curvature.apply(&mut coc, origin);
    }
    coc
}

/// The CoC loses the amount times the squared field height: nothing at the lens centre and all of it at the corners of
/// a centred lens, for both signs and an off-centre lens.
#[test]
fn coc_follows_the_square_of_the_field_height() {
    for amount in [20.0, -20.0] {
        for centre in [[0.5, 0.5], [0.25, 0.6]] {
            let coc = bent(&settings(1.0, amount, centre), [0, 0], [1920, 1080]);
            for (x, y) in [
                (0, 0),
                (1919, 0),
                (0, 1079),
                (960, 0),
                (480, 648),
                (1919, 540),
            ] {
                let across = x as f32 + 0.5 - 1920.0 * centre[0];
                let down = y as f32 + 0.5 - 1080.0 * centre[1];
                let height = across.hypot(down) / (1920.0f32.hypot(1080.0) * 0.5);
                let expected = 3.0 - amount * height * height;
                let value = coc[[y, x]];
                assert!(
                    (value - expected).abs() < 1.0e-4,
                    "{amount} {centre:?} at {x}, {y}: {value} for {expected}"
                );
            }
        }
    }
    let corner = bent(&settings(1.0, 20.0, [0.5, 0.5]), [0, 0], [1, 1])[[0, 0]];
    assert!((corner + 17.0).abs() < 0.05, "{corner}");
}

/// A region gets exactly the CoC that the full frame has there, and a proxy the scaled one.
#[test]
fn regions_and_proxies_match_the_full_frame() {
    let full = bent(&settings(1.0, 20.0, [0.4, 0.5]), [0, 0], [1920, 1080]);
    let region = bent(&settings(1.0, 20.0, [0.4, 0.5]), [1500, 700], [300, 200]);
    assert_eq!(region, full.slice(ndarray::s![700..900, 1500..1800]));
    let proxy = bent(&settings(0.5, 20.0, [0.4, 0.5]), [0, 0], [960, 540]);
    for ((y, x), value) in proxy.indexed_iter() {
        // The proxy pixel covers four full-size ones; its CoC of 3 is not scaled here.
        let block = full.slice(ndarray::s![2 * y..2 * y + 2, 2 * x..2 * x + 2]);
        let expected = 3.0 + (block.mean().unwrap() - 3.0) * 0.5;
        assert!((value - expected).abs() < 1.0e-3, "{value} for {expected}");
    }
}

/// The largest radius covers the CoC of every pixel in 2D mode, for both signs, a crossing of the focus and an
/// off-centre lens, and stays the maximum size in Depth mode.
#[test]
fn largest_radius_covers_the_frame_in_2d() {
    for amount in [-30.0, 5.0, 18.0, 30.0] {
        for centre in [[0.5, 0.5], [0.0, 1.0]] {
            let mut settings = settings(1.0, amount, centre);
            let mut coc = Array2::from_elem((1080, 1920), settings.defocus.get_size());
            FieldCurvature::new(&settings)
                .unwrap()
                .apply(&mut coc, [0, 0]);
            let largest = coc
                .iter()
                .fold(0.0_f32, |most, value| most.max(value.abs()));
            let radius = largest_radius(&settings);
            assert!(
                radius >= largest && radius < largest + 0.1,
                "{amount} {centre:?}: {radius} for {largest}"
            );
            settings.defocus.set_defocus_mode(DefocusMode::Depth);
            assert_eq!(largest_radius(&settings), settings.defocus.get_max_size());
        }
    }
}

/// Off, or with no amount, nothing is planned and the radius is the size.
#[test]
fn disabled_curvature_changes_nothing() {
    let mut off = settings(1.0, 20.0, [0.5, 0.5]);
    off.non_uniform.field_curvature.enable = false;
    for settings in [off, settings(1.0, 0.0, [0.5, 0.5])] {
        assert!(FieldCurvature::new(&settings).is_none());
        assert_eq!(largest_radius(&settings), settings.defocus.get_size());
    }
}
