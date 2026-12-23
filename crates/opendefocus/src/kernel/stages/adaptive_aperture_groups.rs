//! Mean and deviation of the aperture weights in square groups of pixels, which the exact gather uses to aggregate
//! integral tree nodes through an image aperture.
use glam::{UVec2, Vec4};

/// Group sizes with their own layers: squares of 2, 4, 8, 16 and 32 pixels. Matches `GROUP_LEVELS` in the gather shader.
pub const APERTURE_GROUP_LEVELS: u32 = 5;

/// Weights of a bilinear sample half a texel either side of a texel centre, along one axis.
const HALF_TEXEL_PAIR: [f32; 3] = [0.25, 0.5, 0.25];

/// One caller-prepared aperture mip level, row-major, in the same linear color
/// space as the texture used by the gather.
pub struct ApertureMip<'a> {
    /// Size of this mip in pixels, as (width, height).
    pub resolution: UVec2,
    /// Row-major RGBA texels of this mip.
    pub pixels: &'a [Vec4],
}

/// The group layers of one aperture mip, one entry per group size from the smallest on, each as large as the mip.
pub struct ApertureGroups {
    /// Mean weight of the group centred on each texel.
    pub means: Vec<Vec<Vec4>>,
    /// Standard deviation of the weights of that group, of its most varying channel.
    pub deviations: Vec<Vec<f32>>,
}

/// Builds the group layers of `mip`, whose texels are taken to be one pixel wide. Texels outside repeat the border.
#[must_use]
pub fn build_aperture_groups(mip: &ApertureMip<'_>) -> ApertureGroups {
    let mut groups = ApertureGroups {
        means: Vec::new(),
        deviations: Vec::new(),
    };
    let mut mean = mip.pixels.to_vec();
    let mut square: Vec<Vec4> = mean.iter().map(|value| *value * *value).collect();
    for level in 0..APERTURE_GROUP_LEVELS {
        mean = doubled_group(&mean, mip, level);
        square = doubled_group(&square, mip, level);
        groups.deviations.push(
            mean.iter()
                .zip(&square)
                .map(|(mean, square)| {
                    (*square - *mean * *mean)
                        .max(Vec4::ZERO)
                        .max_element()
                        .sqrt()
                })
                .collect(),
        );
        groups.means.push(mean.clone());
    }
    groups
}

/// Means over groups of twice the side of those in `values`, at the same texels. `level` is the number of doublings
/// `values` already had. The four groups that make up the new one lie half a texel either side of a texel centre for
/// single texels, and on texel centres after that.
fn doubled_group(values: &[Vec4], mip: &ApertureMip<'_>, level: u32) -> Vec<Vec4> {
    let (width, height) = (i64::from(mip.resolution.x), i64::from(mip.resolution.y));
    let at = |x: i64, y: i64| {
        let column = x.clamp(0, width - 1);
        let row = y.clamp(0, height - 1);
        values[(row * width + column) as usize]
    };
    let group = |x: i64, y: i64| {
        if level == 0 {
            let mut sum = Vec4::ZERO;
            for (dy, weight_y) in (-1..).zip(HALF_TEXEL_PAIR) {
                for (dx, weight_x) in (-1..).zip(HALF_TEXEL_PAIR) {
                    sum += at(x + dx, y + dy) * (weight_x * weight_y);
                }
            }
            return sum;
        }
        let offset = 1i64 << (level - 1);
        (at(x - offset, y - offset)
            + at(x + offset, y - offset)
            + at(x - offset, y + offset)
            + at(x + offset, y + offset))
            * 0.25
    };
    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| group(x, y))
        .collect()
}

#[cfg(test)]
/// Tests for the aperture group layers.
mod tests {
    use super::*;
    use glam::UVec2;

    /// Side of the test mip, large enough for the largest group to stay inside.
    const SIDE: u32 = 80;

    /// Group layers of a mip with `value` at each texel.
    fn groups_of(value: impl Fn(u32, u32) -> f32) -> ApertureGroups {
        let pixels: Vec<Vec4> = (0..SIDE * SIDE)
            .map(|index| Vec4::splat(value(index % SIDE, index / SIDE)))
            .collect();
        build_aperture_groups(&ApertureMip {
            resolution: UVec2::splat(SIDE),
            pixels: &pixels,
        })
    }

    #[test]
    /// Verifies that a slope keeps its mean and has the deviation of that many evenly spaced samples.
    fn slope_keeps_its_mean_and_has_the_deviation_of_its_samples() {
        let groups = groups_of(|x, _| x as f32);
        let centre = (40 * SIDE + 40) as usize;
        for level in 0..APERTURE_GROUP_LEVELS as usize {
            let side = 2f32.powi(level as i32 + 1);
            assert!((groups.means[level][centre].x - 40.0).abs() < 1e-3);
            // Samples one texel apart, plus the spread of the bilinear half-texel pair.
            let expected = ((side * side - 1.0) / 12.0 + 0.25).sqrt();
            let deviation = groups.deviations[level][centre];
            assert!(
                (deviation - expected).abs() < 1e-2 * expected,
                "side {side}: {deviation} instead of {expected}"
            );
        }
    }

    #[test]
    /// Verifies that the mean of a group is that of the bilinear samples of its pixels, also across an edge.
    fn group_mean_is_the_mean_of_its_bilinear_samples() {
        let value = |x: u32, y: u32| if x + 2 * y > 110 { 1.0 } else { 0.25 };
        let groups = groups_of(value);
        // A group with an even side has its pixels half a texel off the texel centres.
        let half_texel = |x: i64, y: i64| {
            [(0, 0), (1, 0), (0, 1), (1, 1)]
                .iter()
                .map(|(dx, dy)| value((x + dx) as u32, (y + dy) as u32))
                .sum::<f32>()
                / 4.0
        };
        for level in 0..APERTURE_GROUP_LEVELS as usize {
            let side = 2i64 << level;
            let samples = (0..side * side)
                .map(|index| {
                    let x = 40 - side / 2 + index % side;
                    let y = 38 - side / 2 + index / side;
                    half_texel(x, y)
                })
                .sum::<f32>();
            let expected = samples / (side * side) as f32;
            let mean = groups.means[level][(38 * SIDE + 40) as usize].x;
            assert!(
                (mean - expected).abs() < 1e-5,
                "side {side}: {mean} instead of {expected}"
            );
        }
    }
}
