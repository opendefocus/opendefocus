//! The colours of the rainbow, as the red and the blue that every wavelength adds to white light.

/// Wavelengths that stand for all light.
pub(super) const WAVELENGTHS: usize = 15;
/// First and last of them in nanometres, a deep red and a violet.
const RANGE: [f32; 2] = [640.0, 430.0];
/// Share of red, green and blue in the brightness of light (Rec. 709), `SHIMMER_LUMA` of the shader.
pub(super) const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
/// The green that goes with a red and with a blue tint of one, so that a tint changes no brightness.
pub(super) const GREEN_TINT: [f32; 2] = [-LUMA[0] / LUMA[1], -LUMA[2] / LUMA[1]];

/// Returns the red and the blue that each wavelength, from red to violet, adds to its share of the brightness. All of them
/// together are white, without a tint.
pub(super) fn tints() -> [[f32; 2]; WAVELENGTHS] {
    let colors: [[f32; 3]; WAVELENGTHS] = std::array::from_fn(|index| {
        let share = index as f32 / (WAVELENGTHS - 1) as f32;
        color(RANGE[0] + (RANGE[1] - RANGE[0]) * share)
    });
    let sums: [f32; 3] =
        std::array::from_fn(|channel| colors.iter().map(|color| color[channel]).sum());
    colors.map(|color| {
        let [red, green, blue] = std::array::from_fn(|channel| color[channel] / sums[channel]);
        let light = red * LUMA[0] + green * LUMA[1] + blue * LUMA[2];
        [red - light, blue - light]
    })
}

/// Returns light of `wavelength` nanometres in linear Rec. 709, without the colours that it cannot show.
fn color(wavelength: f32) -> [f32; 3] {
    // Wyman, Sloan and Shirley 2013, "Simple Analytic Approximations to the CIE XYZ Color Matching Functions".
    let lobe = |height: f32, peak: f32, below: f32, above: f32| {
        let width = if wavelength < peak { below } else { above };
        height * (-0.5 * ((wavelength - peak) / width).powi(2)).exp()
    };
    let x = lobe(1.056, 599.8, 37.9, 31.0) + lobe(0.362, 442.0, 16.0, 26.7)
        - lobe(0.065, 501.1, 20.4, 26.2);
    let y = lobe(0.821, 568.8, 46.9, 40.5) + lobe(0.286, 530.9, 16.3, 31.1);
    let z = lobe(1.217, 437.0, 11.8, 36.0) + lobe(0.681, 459.0, 26.0, 13.8);
    [
        3.2406 * x - 1.5372 * y - 0.4986 * z,
        -0.9689 * x + 1.8758 * y + 0.0415 * z,
        0.0557 * x - 0.204 * y + 1.057 * z,
    ]
    .map(|value| value.max(0.0))
}

#[cfg(test)]
/// Tests for the spectrum.
mod tests {
    use super::*;

    /// The colours run from red over green to blue, and together they are white.
    #[test]
    fn the_spectrum_is_in_order_and_white() {
        let tints = tints();
        let green = |tint: &[f32; 2]| tint[0] * GREEN_TINT[0] + tint[1] * GREEN_TINT[1];
        let strongest = |tint: &[f32; 2]| {
            let [red, blue] = *tint;
            if green(tint) > red.max(blue) {
                1
            } else if red > blue {
                0
            } else {
                2
            }
        };
        let order: Vec<i32> = tints.iter().map(strongest).collect();
        assert!(order.is_sorted() && order.contains(&1), "{order:?}");
        assert_eq!((order[0], order[WAVELENGTHS - 1]), (0, 2));
        for part in 0..2 {
            let sum: f32 = tints.iter().map(|tint| tint[part]).sum();
            assert!(sum.abs() < 1.0e-6, "{sum}");
        }
    }
}
