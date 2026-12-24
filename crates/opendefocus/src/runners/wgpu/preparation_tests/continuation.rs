//! Hardware tests for the background continuation behind a defocused foreground.
use ndarray::{Array2, Array3};

use crate::runners::adaptive::CocPolarity;

use super::super::WgpuRunner;

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Hardware check that the continuation behind a thin blurred foreground blends the surfaces on both sides.
async fn hardware_continuation_blends_both_sides_of_a_thin_foreground() {
    let runner = WgpuRunner::new_adaptive()
        .await
        .expect("hardware GPU required");
    let (width, height) = (64usize, 32usize);
    let slat = 28..36;
    // A defocused slat in front of a focused surface that is red on its left and blue on its right.
    let coc = Array2::from_shape_fn(
        (height, width),
        |(_, x)| {
            if slat.contains(&x) { 16.0 } else { 0.0 }
        },
    );
    let source = Array3::from_shape_fn((height, width, 4), |(_, x, channel)| {
        if x < slat.start {
            [1.0, 0.0, 0.0, 1.0][channel]
        } else {
            [0.0, 0.0, 1.0, 1.0][channel]
        }
    });
    let prepared = runner
        .prepare_adaptive_layers(&source, &coc, 16.0, CocPolarity::PositiveForeground)
        .await
        .unwrap();
    let row = height / 2;
    let mut previous_red = f32::INFINITY;
    for x in slat {
        let pixel = prepared.pixels[row * width + x];
        let [red, _, blue, alpha] = pixel.far_rgba;
        assert!(pixel.far_valid > 0.999, "column {x}");
        assert!(
            (red + blue - 1.0).abs() < 1e-4 && (alpha - 1.0).abs() < 1e-4,
            "column {x}"
        );
        assert!(
            red < previous_red,
            "column {x}: the blend must move from left to right"
        );
        previous_red = red;
    }
    let centre = prepared.pixels[row * width + 32].far_rgba;
    assert!(
        centre[0] > 0.25 && centre[2] > 0.25,
        "the slat centre copies one side: {centre:?}"
    );
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Hardware check that a blurred surface does not continue behind itself where a thin strip in focus lies between it and
/// a far background: the three `CoC` values lie on a line, but in two jumps.
async fn hardware_thin_strip_beside_a_blurred_foreground_is_no_slope() {
    let runner = WgpuRunner::new_adaptive()
        .await
        .expect("hardware GPU required");
    let (width, height) = (96usize, 32usize);
    let foreground = 48usize;
    for strip in 1..=5 {
        let surface =
            |x: usize| usize::from(x >= foreground) + usize::from(x >= foreground + strip);
        let coc = Array2::from_shape_fn((height, width), |(_, x)| [32.0, 2.0, -28.0][surface(x)]);
        let source = Array3::from_shape_fn((height, width, 4), |(_, x, channel)| {
            f32::from(channel == surface(x) || channel == 3)
        });
        let prepared = runner
            .prepare_adaptive_layers(&source, &coc, 32.0, CocPolarity::PositiveForeground)
            .await
            .unwrap();
        for x in foreground - 24..foreground {
            let pixel = prepared.pixels[height / 2 * width + x];
            assert!(pixel.far_valid > 0.999, "strip of {strip}, column {x}");
            assert!(
                pixel.far_rgba[0] < 1e-3,
                "strip of {strip}, column {x}: {:?}",
                pixel.far_rgba
            );
        }
    }
}

/// Size of the frames with lights beside a blurred foreground, as (width, height).
const LIGHT_FRAME: (usize, usize) = (128, 64);
/// Columns of the blurred foreground in those frames.
const LIGHT_FOREGROUND: std::ops::Range<usize> = 0..60;
/// Colour of the background around the lights.
const LIGHT_BACKGROUND: f32 = 0.1;
/// Colour of the lights.
const LIGHT_LEVEL: f32 = 50.0;
/// Side of the lights in pixels.
const LIGHT_SIDE: usize = 3;

/// Light above the background that is continued behind a blurred foreground, relative to the light of one lamp. The
/// lamps have their first pixels at `lamps`, the background has the CoC `background`, and columns from `second` on are
/// foreground too.
async fn continued_light(lamps: &[(usize, usize)], background: f32, second: usize) -> f32 {
    let runner = WgpuRunner::new_adaptive()
        .await
        .expect("hardware GPU required");
    let (width, height) = LIGHT_FRAME;
    let hidden = |x: usize| LIGHT_FOREGROUND.contains(&x) || x >= second;
    let coc = Array2::from_shape_fn(
        (height, width),
        |(_, x)| {
            if hidden(x) { 32.0 } else { background }
        },
    );
    let source = Array3::from_shape_fn((height, width, 4), |(y, x, channel)| {
        let lit = lamps.iter().any(|&(left, top)| {
            (left..left + LIGHT_SIDE).contains(&x) && (top..top + LIGHT_SIDE).contains(&y)
        });
        match channel {
            3 => 1.0,
            _ if hidden(x) => 0.0,
            _ if lit => LIGHT_LEVEL,
            _ => LIGHT_BACKGROUND,
        }
    });
    let prepared = runner
        .prepare_adaptive_layers(&source, &coc, 32.0, CocPolarity::PositiveForeground)
        .await
        .unwrap();
    let continued: f32 = prepared
        .pixels
        .iter()
        .enumerate()
        .filter(|(index, _)| hidden(index % width))
        .map(|(_, pixel)| (pixel.far_rgba[0] - LIGHT_BACKGROUND).max(0.0))
        .sum();
    continued / (LIGHT_LEVEL * (LIGHT_SIDE * LIGHT_SIDE) as f32)
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A small light beside a blurred foreground continues no farther than its own size, where it drew a glowing fan.
async fn hardware_small_lights_do_not_fan_out_behind_the_foreground() {
    let edge = LIGHT_FOREGROUND.end;
    for background in [0.0, -4.0] {
        for (name, lamps, second) in [
            ("one light", vec![(edge + 1, 30)], usize::MAX),
            (
                "a second light",
                vec![(edge + 1, 30), (edge + 1, 44)],
                usize::MAX,
            ),
            ("in a gap", vec![(edge + 2, 30)], edge + 8),
        ] {
            let continued = continued_light(&lamps, background, second).await / lamps.len() as f32;
            assert!(
                continued < 1.0,
                "{name} at CoC {background}: {continued} times the light continues"
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A background of one bright colour continues with that colour behind the whole foreground within reach.
async fn hardware_a_bright_background_continues_unchanged() {
    let runner = WgpuRunner::new_adaptive()
        .await
        .expect("hardware GPU required");
    let (width, height) = LIGHT_FRAME;
    let coc = Array2::from_shape_fn((height, width), |(_, x)| {
        if LIGHT_FOREGROUND.contains(&x) {
            32.0
        } else {
            -4.0
        }
    });
    let source = Array3::from_shape_fn((height, width, 4), |(_, x, channel)| {
        if channel == 3 || LIGHT_FOREGROUND.contains(&x) {
            1.0
        } else {
            LIGHT_LEVEL
        }
    });
    let prepared = runner
        .prepare_adaptive_layers(&source, &coc, 32.0, CocPolarity::PositiveForeground)
        .await
        .unwrap();
    for x in LIGHT_FOREGROUND.end - 20..LIGHT_FOREGROUND.end {
        let color = prepared.pixels[height / 2 * width + x].far_rgba[0];
        assert!(
            (color / LIGHT_LEVEL - 1.0).abs() < 1e-3,
            "column {x}: {color}"
        );
    }
}
