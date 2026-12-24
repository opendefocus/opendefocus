//! Shimmer: the pattern that gives every defocused disc its own soft, tinted bands. The shader's `shimmer_weight` reads
//! it.
mod glass;
mod spectrum;

pub(crate) use crate::datamodel::SHIMMER_TILE_SIZE as TILE_SIZE;
use crate::parallel;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

/// Radius in texels of the discs that the first layer of the pattern is for; every further layer doubles it.
const FIRST_RADIUS: f32 = 16.0;
/// Layers of the pattern. Patches wider than a disc would change its brightness as a whole, and with it the total
/// light, so each layer is evened out over the surroundings of its own size of disc.
pub(crate) const LAYERS: usize = 5;
/// All looks of the finest level of the pattern, `LAYERS` layers one after the other. Built once, on first use.
static LOOKS: LazyLock<Vec<glass::Texel>> = LazyLock::new(|| {
    glass::tiles::<LAYERS>(std::array::from_fn(|layer| {
        FIRST_RADIUS * (1 << layer) as f32
    }))
    .concat()
});
/// The last pattern that [`Pattern::shared`] made.
static SHARED: Mutex<Option<Arc<Pattern>>> = Mutex::new(None);

/// One texel of the pattern: how much it weighs red, green and blue light, one on average.
type Texel = [f32; 3];

/// The pattern with one softness and one spread of its colours.
pub(crate) struct Pattern {
    /// Share of the soft look, from 0 (thin lines) to 1 (broad bands), and how far the colours part, from 0 to 1.
    look: [f32; 2],
    /// Mip levels, from `TILE_SIZE` texels per side down to one, that each hold their `LAYERS` layers one after the
    /// other, as [`packed`] texels. Each texel is the mean of the four below it, so every level of every layer keeps the
    /// means.
    pub(crate) levels: Vec<Vec<u32>>,
}

impl Pattern {
    /// Returns the pattern with a softness and a rainbow of `look`. The last one is kept, as mixing the looks for every
    /// source that is read costs more than doing it once.
    pub(crate) fn shared(look: [f32; 2]) -> Arc<Self> {
        let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
        match shared.as_ref() {
            Some(pattern) if pattern.look.map(f32::to_bits) == look.map(f32::to_bits) => {
                Arc::clone(pattern)
            }
            _ => Arc::clone(shared.insert(Arc::new(Self::new(look)))),
        }
    }

    /// Mixes the looks and averages the result into smaller levels.
    fn new(look: [f32; 2]) -> Self {
        let mut finer = vec![[0.0; 3]; LOOKS.len()];
        parallel::fill_bands(&mut finer, 1, |start, texels| {
            for (texel, looks) in texels.iter_mut().zip(&LOOKS[start..]) {
                *texel = mixed(looks, look);
            }
        });
        let mut levels = vec![packed_all(&finer)];
        let mut side = TILE_SIZE;
        while side > 1 {
            let half = side / 2;
            let mut level = vec![[0.0; 3]; LAYERS * half * half];
            parallel::fill_bands(&mut level, 1, |start, texels| {
                for (index, texel) in (start..).zip(texels) {
                    let corner = 2 * (index / half) * side + 2 * (index % half);
                    let below = [corner, corner + 1, corner + side, corner + side + 1];
                    *texel = std::array::from_fn(|part| {
                        0.25 * below.map(|texel| finer[texel][part]).iter().sum::<f32>()
                    });
                }
            });
            levels.push(packed_all(&level));
            finer = level;
            side = half;
        }
        Self { look, levels }
    }
}

/// Returns the texel of `looks` at a softness and a rainbow.
fn mixed(looks: &glass::Texel, [softness, rainbow]: [f32; 2]) -> Texel {
    let of_look = |look: &[i16; 5]| {
        let [light, red, blue, far_red, far_blue] =
            look.map(|value| f32::from(value) / glass::STEPS);
        [
            light,
            red + rainbow * (far_red - red),
            blue + rainbow * (far_blue - blue),
        ]
    };
    let (soft, sharp) = (of_look(&looks[0]), of_look(&looks[1]));
    let [light, red, blue] =
        std::array::from_fn(|part| sharp[part] + softness * (soft[part] - sharp[part]));
    let green = red * spectrum::GREEN_TINT[0] + blue * spectrum::GREEN_TINT[1];
    [light + red, light + green, light + blue]
}

/// Returns every one of `texels` [`packed`].
fn packed_all(texels: &[Texel]) -> Vec<u32> {
    let mut values = vec![0; texels.len()];
    parallel::fill_bands(&mut values, 1, |start, values| {
        for (value, texel) in values.iter_mut().zip(&texels[start..]) {
            *value = packed(*texel);
        }
    });
    values
}

/// Returns `texel`, whose values lie from 0 to 8, as `Rgb9e5Ufloat`: nine bits per colour and an exponent for all three. It
/// takes the space of two half floats, and reading twice the data made a frame 11 % to 18 % slower.
fn packed(texel: Texel) -> u32 {
    /// Bias of the exponent and its nine bits of fraction.
    const BIAS: i32 = 15 + 9;
    /// Values from which the exponent grows by one, with room to round up.
    const FULL: f32 = 511.5;
    let largest = texel.iter().copied().fold(0.0, f32::max);
    let mut exponent = 0;
    while exponent < 31 && largest * 2.0f32.powi(BIAS - exponent) >= FULL {
        exponent += 1;
    }
    let scale = 2.0f32.powi(BIAS - exponent);
    let [red, green, blue] = texel.map(|value| (value * scale).round() as u32);
    red | green << 9 | blue << 18 | (exponent as u32) << 27
}

#[cfg(test)]
/// Tests for the shimmer pattern.
mod tests {
    use super::*;

    /// Returns the red, green and blue of a [`packed`] texel.
    fn unpacked(value: u32) -> Texel {
        let scale = 2.0f32.powi((value >> 27) as i32 - 24);
        [0, 9, 18].map(|shift| (value >> shift & 511) as f32 * scale)
    }

    /// Returns the brightness and the tint in red, green and blue of `texel`.
    fn parts(texel: Texel) -> [f32; 4] {
        let light: f32 = (0..3).map(|part| texel[part] * spectrum::LUMA[part]).sum();
        [light, texel[0] - light, texel[1] - light, texel[2] - light]
    }

    /// Returns the mean and standard deviation of one `part` of `texels`.
    fn statistics(texels: &[Texel], part: usize) -> (f64, f64) {
        let count = texels.len() as f64;
        let values = || texels.iter().map(|texel| f64::from(parts(*texel)[part]));
        let mean = values().sum::<f64>() / count;
        let square = values().map(|value| (value - mean).powi(2)).sum::<f64>();
        (mean, (square / count).sqrt())
    }

    #[test]
    /// Every look keeps the means of every layer at every level and weighs no colour below zero. Lines show in every size
    /// of disc and bands in all but the smallest, and neither makes a disc brighter as a whole.
    fn the_pattern_keeps_its_means_and_varies() {
        for (look, first_shown) in [
            ([0.0, 0.0], 0),
            ([0.5, 0.5], 0),
            ([1.0, 0.0], 2),
            ([1.0, 1.0], 2),
            ([0.0, 1.0], 0),
        ] {
            let levels = Pattern::new(look).levels;
            assert_eq!(levels.len(), 11);
            for (level, texels) in levels.iter().enumerate() {
                for (layer, texels) in texels.chunks_exact(texels.len() / LAYERS).enumerate() {
                    let texels: Vec<Texel> = texels.iter().map(|value| unpacked(*value)).collect();
                    let (light, light_deviation) = statistics(&texels, 0);
                    let (red, tint_deviation) = statistics(&texels, 1);
                    let (blue, _) = statistics(&texels, 3);
                    let name = format!(
                        "{look:?}: level {level} layer {layer}: {light_deviation} {tint_deviation}"
                    );
                    // A single texel is off by the step of its nine bits.
                    let tolerance = if level < 6 { 3.0e-4 } else { 2.0e-3 };
                    assert!((light - 1.0).abs() < tolerance, "{name}: mean {light}");
                    assert!(
                        red.abs().max(blue.abs()) < tolerance,
                        "{name}: tint {red} {blue}"
                    );
                    let mut values = texels.iter().flatten();
                    assert!(values.all(|value| *value > 0.0 && *value < 8.0), "{name}");
                    let varied = light_deviation > 0.04 && tint_deviation > 0.05;
                    assert!(level > 0 || layer < first_shown || varied, "{name}");
                    let even = light_deviation < 0.05 && tint_deviation < 0.05;
                    assert!(level < layer + 6 || even, "{name}");
                }
            }
        }
    }

    #[test]
    /// Red lands on one side of the bands and blue on the other. Far apart they leave room for the green of a rainbow.
    fn the_colors_part_in_the_order_of_a_rainbow() {
        let side = TILE_SIZE / 4;
        let greens = [0.0, 1.0].map(|rainbow| {
            let level = &Pattern::new([1.0, rainbow]).levels[2];
            let last = &level[(LAYERS - 1) * side * side..];
            let texels: Vec<[f32; 4]> = last.iter().map(|value| parts(unpacked(*value))).collect();
            // How well the tint of a channel fits the bands moved across by `shift` texels.
            let fit = |part: usize, shift: usize| -> f32 {
                let moved = |index: usize| texels[(index + shift * side) % texels.len()];
                (0..texels.len())
                    .map(|index| (texels[index][0] - 1.0) * moved(index)[part])
                    .sum()
            };
            let (over, under) = (4, side - 4);
            assert!(
                fit(1, over) > 0.0 && fit(1, under) < 0.0,
                "red at {rainbow}"
            );
            assert!(
                fit(3, over) < 0.0 && fit(3, under) > 0.0,
                "blue at {rainbow}"
            );
            let green = texels.iter().map(|texel| texel[2]);
            green.fold(0.0, f32::max)
        });
        assert!(greens[1] > 1.5 * greens[0], "{greens:?}");
    }

    #[test]
    /// A packed texel is the texel within half a step of its largest colour, also where rounding fills all nine bits.
    fn packed_texels_keep_their_colors() {
        for texel in [
            [1.0, 0.5, 0.25],
            [0.0; 3],
            [1.9999, 0.01, 1.0],
            [7.9, 0.3, 4.0],
        ] {
            let unpacked = unpacked(packed(texel));
            let step = texel.iter().copied().fold(1.0e-6, f32::max) / 256.0;
            for (value, expected) in unpacked.iter().zip(texel) {
                assert!(
                    (value - expected).abs() <= 0.5 * step + 1.0e-6,
                    "{unpacked:?} {texel:?}"
                );
            }
        }
    }

    #[test]
    /// The shared pattern is made again only when the look changes.
    fn the_shared_pattern_follows_the_look() {
        for look in [[0.8, 0.5], [0.2, 0.5], [0.2, 1.0]] {
            assert_eq!(
                Pattern::shared(look).levels[0],
                Pattern::new(look).levels[0]
            );
        }
    }
}
