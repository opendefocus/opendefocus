//! Tests of the onion rings: their number and spacing, their mean, and that they disappear where the image is too small.
#![cfg(feature = "renderer")]

use bokeh_creator::{FilterType, Noise, Renderer, Rings, Settings};
use ndarray::Array3;

/// Image side in pixels, enough for four pixels per ring at the rim.
const SIDE: usize = 512;
/// Rings of the tested shapes.
const COUNT: u32 = 8;
/// Brightness of the interior.
const INNER: f32 = 0.5;

/// Returns a flat bokeh without a rim, with onion rings of `intensity`.
fn settings(filter_type: FilterType, intensity: f32) -> Settings {
    Settings {
        filter_type: filter_type.into(),
        inner_color: INNER,
        ring_size: 0.0,
        outer_blur: 0.0,
        inner_blur: 0.0,
        noise: Noise {
            intensity: 0.0,
            ..Default::default()
        },
        rings: Rings {
            count: COUNT,
            intensity,
        },
        ..Default::default()
    }
}

/// Renders one channel of `settings` on `side` by `side` pixels.
fn render(settings: Settings, side: usize) -> Array3<f32> {
    let mut image = Array3::zeros((side, side, 1));
    Renderer::render_to_array_f32(settings, &mut image.view_mut());
    image
}

/// Returns the sum of `image`.
fn total(image: &Array3<f32>) -> f64 {
    image.iter().map(|&value| f64::from(value)).sum()
}

/// Counts the dark rings from the centre of `image` to its right edge.
fn dark_rings(image: &Array3<f32>) -> usize {
    let side = image.dim().0;
    let row: Vec<bool> = (side / 2..side)
        .map(|x| image[[side / 2, x, 0]])
        .take_while(|&value| value > 0.0)
        .map(|value| value < INNER)
        .collect();
    row.windows(2).filter(|pair| !pair[0] && pair[1]).count()
}

/// The disc and the blades show `count` rings, also when the shape is turned.
#[test]
fn every_shape_shows_the_number_of_rings() {
    for filter_type in [FilterType::Disc, FilterType::Blade] {
        for angle in [0.0, 25.0] {
            let settings = Settings {
                angle,
                ..settings(filter_type, 0.8)
            };
            assert_eq!(
                dark_rings(&render(settings, SIDE)),
                COUNT as usize,
                "{filter_type:?} at {angle} degrees"
            );
        }
    }
}

/// The rings redistribute the light: the total stays the same and no value is negative, also at intensities and colours
/// beyond the usual range.
#[test]
fn rings_keep_the_total_and_never_go_negative() {
    for filter_type in [FilterType::Disc, FilterType::Blade] {
        let plain = total(&render(settings(filter_type, 0.0), SIDE));
        for aspect_ratio in [0.5, 1.0, 2.0] {
            let shape = |intensity| Settings {
                aspect_ratio,
                ..settings(filter_type, intensity)
            };
            let change = total(&render(shape(1.0), SIDE)) / total(&render(shape(0.0), SIDE)) - 1.0;
            assert!(change.abs() < 0.005, "{filter_type:?}: {change}");
        }
        assert!(plain > 0.0);
        let extreme = Settings {
            ring_color: 10.0,
            inner_color: 10.0,
            inner_blur: 0.5,
            ..settings(filter_type, 5.0)
        };
        assert!(render(extreme, SIDE).iter().all(|&value| value >= 0.0));
    }
}

/// An image with too few pixels per ring shows the plain shape at the rim instead of a moire pattern.
#[test]
fn rings_fade_out_where_the_image_cannot_hold_them() {
    let side = 24;
    let many = |intensity| {
        let mut settings = settings(FilterType::Disc, intensity);
        settings.rings.count = 40;
        render(settings, side)
    };
    let (rings, plain) = (many(1.0), many(0.0));
    for ((y, x, channel), value) in rings.indexed_iter() {
        let offset = |position: usize| position as f32 - side as f32 / 2.0;
        // Two pixels per ring are left at this radius: radius / (2 * count * share) = 2.
        if offset(x).hypot(offset(y)) > (side as f32 / 2.0).powi(2) / 160.0 {
            assert_eq!(value.to_bits(), plain[[y, x, channel]].to_bits());
        }
    }
}
