//! Hardware tests of the halo kernel of the scatter pass: normalisation, reach, smoothness, shift invariance and
//! constant frames.
use crate::post::{Scatter, ScatterPass};
use crate::runners::WgpuRunner;
use ndarray::{Array3, s};

/// Frame width that sizes are measured against.
const WIDTH: u32 = 1000;
/// Largest share of the peak that the kernel may have at its reach.
const REACH_TOLERANCE: f32 = 1.0e-4;
/// Largest deviation of the kernel's sum from 1.
const SUM_TOLERANCE: f64 = 1.0e-3;

/// Scatters a unit impulse at `(x, y)` of a `side` square frame with `pass` at full amount, which leaves the halo
/// kernel in the red channel.
async fn impulse_response(
    runner: &WgpuRunner,
    pass: ScatterPass,
    side: usize,
    (x, y): (usize, usize),
) -> Array3<f32> {
    let mut image = Array3::<f32>::zeros((side, side, 4));
    image[[y, x, 0]] = 1.0;
    runner
        .post_process(&mut image.view_mut(), None, &[pass])
        .await
        .unwrap();
    image
}

/// Builds a pass with the full-width coarsest level and `levels` levels.
fn full_pass(levels: u32) -> ScatterPass {
    let size = (1 << levels) as f32 / WIDTH as f32;
    let pass = ScatterPass::new(Scatter::All, 1.0, size, WIDTH);
    assert_eq!((pass.levels, pass.top_share), (levels, 1.0));
    pass
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// The halo kernel adds up to 1, is below 1e-4 of its peak at its reach, falls off smoothly from its peak, and has a
/// similar peak wherever the impulse falls on the pyramid grid.
async fn hardware_halo_is_normalised_and_negligible_beyond_its_reach() {
    let runner = WgpuRunner::new_adaptive().await.unwrap();
    for levels in 2..=7 {
        let pass = full_pass(levels);
        let reach = pass.reach() as usize;
        let side = 2 * reach + 64;
        let centre = side / 2;
        let kernel = impulse_response(&runner, pass, side, (centre, centre)).await;
        let red = kernel.slice(s![.., .., 0]);
        let sum: f64 = red.iter().map(|value| f64::from(*value)).sum();
        let peak = red.fold(0.0f32, |peak, value| peak.max(*value));
        let mut outside = 0.0f32;
        for (index, value) in red.indexed_iter() {
            let (y, x): (usize, usize) = index;
            if x.abs_diff(centre).max(y.abs_diff(centre)) >= reach {
                outside = outside.max(*value);
            }
        }
        assert!(
            (sum - 1.0).abs() < SUM_TOLERANCE,
            "levels {levels}: sum {sum}"
        );
        assert!(
            outside / peak < REACH_TOLERANCE,
            "levels {levels}: edge {}",
            outside / peak
        );
        let row: Vec<f32> = (centre..side).map(|x| red[[centre, x]]).collect();
        assert!(
            row.windows(2)
                .all(|pair| pair[1] <= pair[0] + peak * 1.0e-3),
            "levels {levels}: the kernel is not monotone along x"
        );
        let mut peaks = Vec::new();
        for offset in 1..4 {
            let shifted =
                impulse_response(&runner, pass, side, (centre + offset, centre + offset)).await;
            peaks.push(
                shifted
                    .slice(s![.., .., 0])
                    .fold(0.0f32, |peak, value| peak.max(*value)),
            );
        }
        let (low, high) = peaks.iter().fold((peak, peak), |(low, high), value| {
            (low.min(*value), high.max(*value))
        });
        assert!(
            high / low < 1.5,
            "levels {levels}: peak varies {low}..{high} with the shift"
        );
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A constant frame stays constant at odd sizes, because texels beyond the frame drop out; bloom leaves light below
/// its knee exactly as it was.
async fn hardware_constant_frames_are_unchanged() {
    let runner = WgpuRunner::new_adaptive().await.unwrap();
    for (width, height) in [(37usize, 23usize), (64, 64), (5, 300)] {
        for (scatter, value) in [
            (Scatter::All, 3.0f32),
            (Scatter::Highlights { threshold: 1.0 }, 2.0),
        ] {
            let pass = ScatterPass::new(scatter, 0.5, 0.3, 100);
            let mut image = Array3::from_elem((height, width, 4), value);
            runner
                .post_process(&mut image.view_mut(), None, &[pass])
                .await
                .unwrap();
            let worst = image
                .slice(s![.., .., ..3])
                .iter()
                .fold(0.0f32, |worst, pixel| worst.max((pixel - value).abs()));
            assert!(worst < 1.0e-4, "{width}x{height} {scatter:?}: {worst}");
        }
        let pass = ScatterPass::new(Scatter::Highlights { threshold: 1.0 }, 0.5, 0.3, 100);
        let mut dim = Array3::from_elem((height, width, 4), 0.3f32);
        runner
            .post_process(&mut dim.view_mut(), None, &[pass])
            .await
            .unwrap();
        assert!(dim.iter().all(|value| value.to_bits() == 0.3f32.to_bits()));
    }
}
