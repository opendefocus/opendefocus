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
