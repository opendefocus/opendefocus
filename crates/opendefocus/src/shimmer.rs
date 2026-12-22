//! Shimmer: the pattern that gives every defocused disc its own soft, tinted bands, in the form the gather shader and the
//! highlight scatter share. The shader's `shimmer_weight` repeats the maths of [`weight`].
mod glass;

use crate::convolve_settings::{ConvolveSettings, pixel_aspect_scale};
use crate::spherical;
pub(crate) use glass::{TILE_SIZE, Texel};
use std::sync::LazyLock;

/// How far the pattern is read from the source per pixel of the disc: at 1 it would stand still on the screen while a
/// light moves through it; at 2 it follows the light at half its speed.
const SHIMMER_MAGNIFICATION: f32 = 2.0;
/// Radius in texels of the discs that the first layer of the pattern is for; every further layer doubles it.
const FIRST_RADIUS: f32 = 16.0;
/// Layers of the pattern. Patches wider than a disc would change its brightness as a whole, and with it the total
/// light, so each layer is evened out over the surroundings of its own size of disc.
pub(crate) const LAYERS: usize = 5;
/// What the tint adds to red, green, blue and alpha.
const TINT: [f32; 4] = [1.0, 0.0, -1.0, 0.0];
/// Odd multipliers that turn a seed into the texel (x, y) at which the pattern starts.
const SEED_STEPS: [u32; 2] = [0x9e37_79b1, 0x85eb_ca77];

/// The pattern as mip levels, from `TILE_SIZE` texels per side down to one, that each hold their `LAYERS` layers one
/// after the other. Each texel is the mean of the four below it, so every level of every layer keeps the means. Built
/// once, on first use.
pub(crate) static PATTERN: LazyLock<Vec<Vec<Texel>>> = LazyLock::new(|| {
    let radii: [f32; LAYERS] = std::array::from_fn(|layer| FIRST_RADIUS * (1 << layer) as f32);
    let mut levels = vec![glass::tiles(radii).concat()];
    let mut side = TILE_SIZE;
    while side > 1 {
        let finer = &levels[levels.len() - 1];
        let half = side / 2;
        let level = (0..LAYERS * half * half)
            .map(|index| {
                let corner = 2 * (index / half) * side + 2 * (index % half);
                let below = [corner, corner + 1, corner + side, corner + side + 1];
                [0, 1].map(|part| 0.25 * below.map(|texel| finer[texel][part]).iter().sum::<f32>())
            })
            .collect();
        levels.push(level);
        side = half;
    }
    levels
});

/// Returns the layer `layer` of the pattern at `point` (x, y) in texels of level `level`, between the four nearest
/// texels.
fn bilinear(layer: usize, level: usize, point: [f32; 2]) -> Texel {
    let side = TILE_SIZE >> level;
    let base = point.map(|value| (value - 0.5).floor());
    let part = [point[0] - 0.5 - base[0], point[1] - 0.5 - base[1]];
    let [x, y] = base.map(|value| (value as i32).rem_euclid(side as i32) as usize);
    let texels = &PATTERN[level][layer * side * side..][..side * side];
    let row = |y: usize| {
        let row = &texels[(y % side) * side..][..side];
        mixed(row[x], row[(x + 1) % side], part[0])
    };
    mixed(row(y), row(y + 1), part[1])
}

/// Returns the texel at the share `part` of the way from `a` to `b`.
fn mixed(a: Texel, b: Texel, part: f32) -> Texel {
    [0, 1].map(|index| a[index] * (1.0 - part) + b[index] * part)
}

/// Returns `at` between the two whole numbers around `position`, held in `0..=last`.
fn between(position: f32, last: usize, at: impl Fn(usize) -> Texel) -> Texel {
    let position = position.clamp(0.0, last as f32);
    let lower = position as usize;
    let part = position - lower as f32;
    if part <= 0.0 {
        return at(lower);
    }
    mixed(at(lower), at(lower + 1), part)
}

/// Returns the pattern for a disc of `radius` texels at `point` (x, y) in texels of the finest level, filtered at the
/// mip `lod`, as the repeating trilinear sampler of the shader does.
fn pattern(radius: f32, point: [f32; 2], lod: f32) -> Texel {
    between((radius / FIRST_RADIUS).log2(), LAYERS - 1, |layer| {
        between(lod, PATTERN.len() - 1, |level| {
            bilinear(layer, level, point.map(|value| value / (1 << level) as f32))
        })
    })
}

/// Returns the direction of the bands in the round lens space (x, y), as long as the texels of the pattern per pixel
/// of that space, for a pattern that repeats after `scale` times the frame width `frame_width` in pixels and bands
/// turned counterclockwise by `angle` degrees. `aspect` maps pixel offsets into the lens space.
#[must_use]
pub fn axis(scale: f32, angle: f32, frame_width: f32, aspect: [f32; 2]) -> [f32; 2] {
    let texels = TILE_SIZE as f32 / (scale * frame_width * aspect[0]);
    let (sine, cosine) = angle.to_radians().sin_cos();
    [texels * cosine, -texels * sine]
}

/// Returns the RGBA weights of a source at the offset `distance` (x, y) from the pixel at the frame position `real` (x, y),
/// for a disc of signed CoC `coc`.
#[must_use]
pub fn weight(lens: &ConvolveSettings, real: [f32; 2], distance: [f32; 2], coc: f32) -> [f32; 4] {
    let strength = lens.shimmer_amount * spherical::fade(coc, lens.full_size_scale);
    if strength <= 0.0 {
        return [1.0; 4];
    }
    let axis = lens.shimmer_axis;
    let aspect = pixel_aspect_scale(lens.pixel_aspect);
    let reach = SHIMMER_MAGNIFICATION - 1.0;
    let [x, y] = [0, 1].map(|index| (real[index] + 0.5 - reach * distance[index]) * aspect[index]);
    let start = SEED_STEPS.map(|step| (lens.shimmer_seed.wrapping_mul(step) >> 22) as f32);
    let point = [
        x * axis.x + y * axis.y + start[0],
        y * axis.x - x * axis.y + start[1],
    ];
    // The pattern moves by the magnification per pixel of the disc and by `reach` per pixel of the source. The squared
    // sides of these two boxes add up; a trilinear level widens as much as a box of the side `sqrt(3) * 2^lod`.
    let side2 = (SHIMMER_MAGNIFICATION * SHIMMER_MAGNIFICATION + reach * reach)
        * axis.length_squared()
        * aspect[0]
        * aspect[1];
    let radius = coc.abs() * axis.length();
    let [light, tint] = pattern(radius, point, 0.5 * (side2 / 3.0).log2());
    TINT.map(|share| 1.0 + strength * (light - 1.0 + lens.shimmer_color * tint * share))
}

#[cfg(test)]
/// Tests for the shimmer pattern.
mod tests {
    use super::*;

    /// Returns the mean and standard deviation of one `part` of `texels`.
    fn statistics(texels: &[Texel], part: usize) -> (f64, f64) {
        let count = texels.len() as f64;
        let values = || texels.iter().map(|texel| f64::from(texel[part]));
        let mean = values().sum::<f64>() / count;
        let square = values().map(|value| (value - mean).powi(2)).sum::<f64>();
        (mean, (square / count).sqrt())
    }

    #[test]
    /// Every layer keeps its means at every level, weighs no colour below zero, varies inside its size of disc, small
    /// ones in brightness only, and is even beyond it.
    fn the_pattern_keeps_its_means_and_varies() {
        assert_eq!(PATTERN.len(), 11);
        for (level, texels) in PATTERN.iter().enumerate() {
            for (layer, texels) in texels.chunks_exact(texels.len() / LAYERS).enumerate() {
                let (light, light_deviation) = statistics(texels, 0);
                let (tint, tint_deviation) = statistics(texels, 1);
                let name =
                    format!("level {level} layer {layer}: {light_deviation} {tint_deviation}");
                assert!((light - 1.0).abs() < 1.0e-4, "{name}: mean {light}");
                assert!(tint.abs() < 1.0e-4, "{name}: mean tint {tint}");
                let lowest = texels.iter().map(|[light, tint]| light - tint.abs());
                assert!(lowest.fold(1.0f32, f32::min) > 0.0, "{name}");
                assert!(texels.iter().all(|texel| texel[0] < 5.0), "{name}");
                let varied = light_deviation > 0.02 && (layer < 2 || tint_deviation > 0.05);
                assert!(level > 0 || varied, "{name}");
                let even = light_deviation < 0.05 && tint_deviation < 0.05;
                assert!(level < layer + 6 || even, "{name}");
            }
        }
    }

    #[test]
    /// The pattern repeats without a seam, runs through its texels and is even at the coarsest level.
    fn the_pattern_repeats_and_interpolates() {
        let side = TILE_SIZE as f32;
        let near =
            |a: Texel, b: Texel, limit: f32| (0..2).all(|part| (a[part] - b[part]).abs() < limit);
        for step in 0..400 {
            let point = [step as f32 * 0.61, step as f32 * 0.37 - 70.0];
            for lod in [0.0, 1.3, 6.5] {
                let value = pattern(45.0, point, lod);
                let repeated = pattern(45.0, [point[0] - side, point[1] + 2.0 * side], lod);
                assert!(near(value, repeated, 1.0e-2), "{point:?} {lod}");
            }
            let edge = pattern(45.0, [step as f32 * 0.01 - 2.0, 9.0], 0.0);
            let next = pattern(45.0, [step as f32 * 0.01 - 1.99, 9.0], 0.0);
            assert!(near(edge, next, 0.05), "seam at {step}");
        }
        let texel = 7 * TILE_SIZE + 3;
        assert_eq!(pattern(1.0, [3.5, 7.5], 0.0), PATTERN[0][texel]);
        assert_eq!(
            pattern(2.0 * FIRST_RADIUS, [3.5, 7.5], 0.0),
            PATTERN[0][TILE_SIZE * TILE_SIZE + texel]
        );
        assert!(near(pattern(45.0, [3.0, 7.0], 20.0), [1.0, 0.0], 1.0e-4));
    }
}
