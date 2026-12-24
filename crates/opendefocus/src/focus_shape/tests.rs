//! Tests of the CoC offset of field curvature and focus tilt over the frame, in regions and proxies, and of the largest
//! radius.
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

/// The same with a tilt of `tilt` at `angle` degrees on top of the curvature of `amount`.
fn tilted(proxy: f32, amount: f32, centre: [f32; 2], tilt: f32, angle: f32) -> Settings {
    let mut settings = settings(proxy, amount, centre);
    settings.non_uniform.focus_tilt.enable = true;
    settings.non_uniform.focus_tilt.amount = tilt;
    settings.non_uniform.focus_tilt.angle = angle;
    settings
}

/// Returns a CoC of 3 over the region from `origin` (x, y) with `size` (width, height), bent as `settings` ask.
fn bent(settings: &Settings, origin: [i32; 2], size: [usize; 2]) -> Array2<f32> {
    let mut coc = Array2::from_elem((size[1], size[0]), 3.0);
    if let Some(curvature) = FocusShape::new(settings) {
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
    let settings = tilted(1.0, 20.0, [0.4, 0.5], 15.0, 30.0);
    let full = bent(&settings, [0, 0], [1920, 1080]);
    let region = bent(&settings, [1500, 700], [300, 200]);
    assert_eq!(region, full.slice(ndarray::s![700..900, 1500..1800]));
    let proxy = bent(
        &tilted(0.5, 20.0, [0.4, 0.5], 15.0, 30.0),
        [0, 0],
        [960, 540],
    );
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
    let tilts = [(0.0, 0.0), (15.0, 30.0), (-40.0, 200.0)];
    for (amount, (tilt, angle)) in [-30.0, 0.0, 5.0, 18.0, 30.0]
        .into_iter()
        .flat_map(|amount| tilts.map(|tilt| (amount, tilt)))
        .filter(|&(amount, (tilt, _))| amount != 0.0 || tilt != 0.0)
    {
        for centre in [[0.5, 0.5], [0.0, 1.0]] {
            let mut settings = tilted(1.0, amount, centre, tilt, angle);
            let mut coc = Array2::from_elem((1080, 1920), settings.defocus.get_size());
            FocusShape::new(&settings).unwrap().apply(&mut coc, [0, 0]);
            let largest = coc
                .iter()
                .fold(0.0_f32, |most, value| most.max(value.abs()));
            let radius = largest_radius(&settings);
            assert!(
                radius >= largest && radius < largest + 0.1,
                "{amount} {tilt} {angle} {centre:?}: {radius} for {largest}"
            );
            settings.defocus.set_defocus_mode(DefocusMode::Depth);
            assert_eq!(largest_radius(&settings), settings.defocus.get_max_size());
        }
    }
}

/// Focus tilt takes CoC in proportion to the distance along its angle, counterclockwise from the right, and adds to
/// field curvature. The amount is reached half a frame diagonal from the lens centre.
#[test]
fn tilt_grows_along_its_angle() {
    let half = 1920.0f32.hypot(1080.0) * 0.5;
    for (angle, direction) in [
        (0.0, [1.0, 0.0]),
        (90.0, [0.0, -1.0]),
        (-90.0, [0.0, 1.0]),
        (30.0, [0.75f32.sqrt(), -0.5]),
    ] {
        for curvature in [0.0, 12.0] {
            let settings = tilted(1.0, curvature, [0.25, 0.6], 20.0, angle);
            let coc = bent(&settings, [0, 0], [1920, 1080]);
            for (x, y) in [(0, 0), (1919, 0), (0, 1079), (480, 648), (1919, 1079)] {
                let across = (x as f32 + 0.5 - 480.0) / half;
                let down = (y as f32 + 0.5 - 648.0) / half;
                let along = across * direction[0] + down * direction[1];
                let expected = 3.0 - 20.0 * along - curvature * (across * across + down * down);
                let value = coc[[y, x]];
                assert!(
                    (value - expected).abs() < 1.0e-4,
                    "{angle} {curvature} at {x}, {y}: {value} for {expected}"
                );
            }
        }
    }
}

/// A floor whose depth falls evenly towards the horizon gets no blur anywhere from the tilt that matches it: across a
/// plane, the CoC changes evenly over the frame.
#[test]
fn a_matching_tilt_keeps_a_floor_sharp() {
    let mut settings = tilted(1.0, 0.0, [0.5, 0.5], 0.0, -90.0);
    settings.defocus.circle_of_confusion.size = 30.0;
    settings.defocus.circle_of_confusion.max_size = 1000.0;
    settings.defocus.circle_of_confusion.focal_plane = 4.0;
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings
        .defocus
        .circle_of_confusion
        .set_math(crate::datamodel::circle_of_confusion::Math::Real);
    // Focus at the lens centre: one over the depth is 1/4 there and rises to the bottom.
    let floor = Array2::from_shape_fn((1080, 1920), |(y, _)| {
        1.0 / (0.25 + 0.2 * (y as f32 + 0.5 - 540.0) / 1080.0)
    });
    let blurred = crate::adaptive_coc_from_owned_depth(floor, &settings, 1000.0);
    let largest = |coc: &Array2<f32>| {
        coc.iter()
            .fold(0.0_f32, |most, value| most.max(value.abs()))
    };
    assert!(largest(&blurred) > 5.0);
    let slope = (blurred[[1079, 0]] - blurred[[0, 0]]) / 1079.0;
    settings.non_uniform.focus_tilt.amount = slope * 1920.0f32.hypot(1080.0) * 0.5;
    let mut sharp = blurred;
    FocusShape::new(&settings)
        .unwrap()
        .apply(&mut sharp, [0, 0]);
    assert!(largest(&sharp) < 0.01, "{}", largest(&sharp));
}

/// Off, or with no amount, nothing is planned and the radius is the size.
#[test]
fn disabled_shapes_change_nothing() {
    let mut off = settings(1.0, 20.0, [0.5, 0.5]);
    off.non_uniform.field_curvature.enable = false;
    let mut flat = tilted(1.0, 0.0, [0.5, 0.5], 20.0, 0.0);
    flat.non_uniform.focus_tilt.enable = false;
    for settings in [
        off,
        flat,
        settings(1.0, 0.0, [0.5, 0.5]),
        tilted(1.0, 0.0, [0.5, 0.5], 0.0, 30.0),
    ] {
        assert!(FocusShape::new(&settings).is_none());
        assert_eq!(largest_radius(&settings), settings.defocus.get_size());
    }
}
