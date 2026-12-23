//! Shimmer: the pattern that gives every defocused disc its own soft, tinted bands, in the form the gather shader and the
//! highlight scatter share. The shader's `shimmer_weight` repeats the maths of [`Pattern::weight`].
mod glass;

use crate::convolve_settings::{ConvolveSettings, pixel_aspect_scale};
pub(crate) use crate::datamodel::SHIMMER_TILE_SIZE as TILE_SIZE;
use crate::{parallel, spherical};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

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

/// Both looks of the finest level of the pattern, `LAYERS` layers one after the other. Built once, on first use.
static LOOKS: LazyLock<Vec<glass::Texel>> = LazyLock::new(|| {
    glass::tiles::<LAYERS>(std::array::from_fn(|layer| {
        FIRST_RADIUS * (1 << layer) as f32
    }))
    .concat()
});
/// The last pattern that [`Pattern::shared`] made.
static SHARED: Mutex<Option<Arc<Pattern>>> = Mutex::new(None);

/// One texel of the pattern: its brightness, one on average, and its tint, zero on average, which adds to red what it
/// takes from blue.
type Texel = [f32; 2];

/// The pattern at one softness.
pub(crate) struct Pattern {
    /// Share of the soft look, from 0 (thin lines) to 1 (broad bands).
    softness: f32,
    /// Mip levels, from `TILE_SIZE` texels per side down to one, that each hold their `LAYERS` layers one after the
    /// other. Each texel is the mean of the four below it, so every level of every layer keeps the means.
    pub(crate) levels: Vec<Vec<Texel>>,
}

impl Pattern {
    /// Returns the pattern at `softness`. The last one is kept, as mixing the looks for every source that is read costs
    /// more than doing it once.
    pub(crate) fn shared(softness: f32) -> Arc<Self> {
        let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
        match shared.as_ref() {
            Some(pattern) if pattern.softness.total_cmp(&softness).is_eq() => Arc::clone(pattern),
            _ => Arc::clone(shared.insert(Arc::new(Self::new(softness)))),
        }
    }

    /// Mixes the looks by `softness`.
    fn new(softness: f32) -> Self {
        let mut finest = vec![[0.0; 2]; LOOKS.len()];
        parallel::fill_bands(&mut finest, 1, |start, texels| {
            for (texel, looks) in texels.iter_mut().zip(&LOOKS[start..]) {
                *texel = mixed([looks[2], looks[3]], [looks[0], looks[1]], softness);
            }
        });
        let mut levels = vec![finest];
        let mut side = TILE_SIZE;
        while side > 1 {
            let finer = &levels[levels.len() - 1];
            let half = side / 2;
            let mut level = vec![[0.0; 2]; LAYERS * half * half];
            parallel::fill_bands(&mut level, 1, |start, texels| {
                for (index, texel) in (start..).zip(texels) {
                    let corner = 2 * (index / half) * side + 2 * (index % half);
                    let below = [corner, corner + 1, corner + side, corner + side + 1];
                    *texel = [0, 1].map(|part| {
                        0.25 * below.map(|texel| finer[texel][part]).iter().sum::<f32>()
                    });
                }
            });
            levels.push(level);
            side = half;
        }
        Self { softness, levels }
    }

    /// Returns the layer `layer` at `point` (x, y) in texels of level `level`, between the four nearest texels.
    fn bilinear(&self, layer: usize, level: usize, point: [f32; 2]) -> Texel {
        let side = TILE_SIZE >> level;
        let base = point.map(|value| (value - 0.5).floor());
        let part = [point[0] - 0.5 - base[0], point[1] - 0.5 - base[1]];
        // The side is a power of two, so the mask repeats the tile, also below zero, without a slow division.
        let wrapped = |value: usize| value & (side - 1);
        let [x, y] = base.map(|value| wrapped(value as i32 as usize));
        let texels = &self.levels[level][layer * side * side..][..side * side];
        let row = |y: usize| {
            let row = &texels[wrapped(y) * side..][..side];
            mixed(row[x], row[wrapped(x + 1)], part[0])
        };
        mixed(row(y), row(y + 1), part[1])
    }

    /// Returns the pattern between the layers around `layer` at `point` (x, y) in texels of the finest level, filtered at
    /// the mip `lod`, as the repeating trilinear sampler of the shader does.
    fn at(&self, layer: f32, point: [f32; 2], lod: f32) -> Texel {
        between(layer, LAYERS - 1, |layer| {
            between(lod, self.levels.len() - 1, |level| {
                self.bilinear(layer, level, point.map(|value| value / (1 << level) as f32))
            })
        })
    }

    /// Returns the pattern as the discs of signed CoC `coc` show it under `lens`, or `None` where they are too small.
    pub(crate) fn of_disc(&self, lens: &ConvolveSettings, coc: f32) -> Option<DiscPattern<'_>> {
        let strength = lens.shimmer_amount * spherical::fade(coc, lens.full_size_scale);
        if strength <= 0.0 {
            return None;
        }
        let aspect = pixel_aspect_scale(lens.pixel_aspect);
        let reach = SHIMMER_MAGNIFICATION - 1.0;
        // The pattern moves by the magnification per pixel of the disc and by `reach` per pixel of the source. The squared
        // sides of these two boxes add up; a trilinear level widens as much as a box of the side `sqrt(3) * 2^lod`.
        let side2 = (SHIMMER_MAGNIFICATION * SHIMMER_MAGNIFICATION + reach * reach)
            * lens.shimmer_axis.length_squared()
            * aspect[0]
            * aspect[1];
        let radius = coc.abs() * lens.shimmer_axis.length();
        Some(DiscPattern {
            pattern: self,
            strength,
            color: lens.shimmer_color,
            axis: lens.shimmer_axis,
            aspect,
            start: SEED_STEPS.map(|step| (lens.shimmer_seed.wrapping_mul(step) >> 22) as f32),
            layer: (radius / FIRST_RADIUS).log2(),
            lod: 0.5 * (side2 / 3.0).log2(),
        })
    }
}

/// The pattern as the discs of one size show it.
pub(crate) struct DiscPattern<'a> {
    /// The pattern.
    pattern: &'a Pattern,
    /// Strength of the effect, above zero.
    strength: f32,
    /// Share of the tint.
    color: f32,
    /// Direction and scale of the pattern, in texels per pixel.
    axis: glam::Vec2,
    /// Factors (x, y) from pixel offsets to the round lens space.
    aspect: [f32; 2],
    /// Texel (x, y) at which the seed starts the pattern.
    start: [f32; 2],
    /// Position between the layers, which hold the discs of doubling radii.
    layer: f32,
    /// Mip level that filters the pattern.
    lod: f32,
}

impl DiscPattern<'_> {
    /// Returns the RGBA weights of a source at the offset `distance` (x, y) from the pixel at the frame position `real`
    /// (x, y).
    pub(crate) fn weight(&self, real: [f32; 2], distance: [f32; 2]) -> [f32; 4] {
        let reach = SHIMMER_MAGNIFICATION - 1.0;
        let [x, y] =
            [0, 1].map(|index| (real[index] + 0.5 - reach * distance[index]) * self.aspect[index]);
        let point = [
            x * self.axis.x + y * self.axis.y + self.start[0],
            y * self.axis.x - x * self.axis.y + self.start[1],
        ];
        let [light, tint] = self.pattern.at(self.layer, point, self.lod);
        TINT.map(|share| 1.0 + self.strength * (light - 1.0 + self.color * tint * share))
    }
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
    /// Every softness keeps the means of every layer at every level and weighs no colour below zero. Lines show in every
    /// size of disc and bands in all but the smallest, and neither makes a disc brighter as a whole.
    fn the_pattern_keeps_its_means_and_varies() {
        for (softness, first_shown) in [(0.0, 0), (0.5, 0), (1.0, 2)] {
            let levels = Pattern::new(softness).levels;
            assert_eq!(levels.len(), 11);
            for (level, texels) in levels.iter().enumerate() {
                for (layer, texels) in texels.chunks_exact(texels.len() / LAYERS).enumerate() {
                    let (light, light_deviation) = statistics(texels, 0);
                    let (tint, tint_deviation) = statistics(texels, 1);
                    let name = format!(
                        "{softness}: level {level} layer {layer}: {light_deviation} {tint_deviation}"
                    );
                    assert!((light - 1.0).abs() < 1.0e-4, "{name}: mean {light}");
                    assert!(tint.abs() < 1.0e-4, "{name}: mean tint {tint}");
                    let lowest = texels.iter().map(|[light, tint]| light - tint.abs());
                    assert!(lowest.fold(1.0f32, f32::min) > 0.0, "{name}");
                    assert!(texels.iter().all(|texel| texel[0] < 5.0), "{name}");
                    let varied = light_deviation > 0.04 && tint_deviation > 0.05;
                    assert!(level > 0 || layer < first_shown || varied, "{name}");
                    let even = light_deviation < 0.05 && tint_deviation < 0.05;
                    assert!(level < layer + 6 || even, "{name}");
                }
            }
        }
    }

    #[test]
    /// The shared pattern is made again only when the softness changes.
    fn the_shared_pattern_follows_the_softness() {
        let soft = Pattern::shared(0.8);
        assert_eq!(soft.levels[0], Pattern::new(0.8).levels[0]);
        let sharp = Pattern::shared(0.2);
        assert_eq!(sharp.levels[0], Pattern::new(0.2).levels[0]);
        assert_ne!(soft.levels[0], sharp.levels[0]);
    }

    #[test]
    /// The pattern repeats without a seam, runs through its texels and is even at the coarsest level.
    fn the_pattern_repeats_and_interpolates() {
        /// A position between two layers.
        const LAYER: f32 = 1.4;
        let side = TILE_SIZE as f32;
        let pattern = Pattern::new(0.5);
        let near =
            |a: Texel, b: Texel, limit: f32| (0..2).all(|part| (a[part] - b[part]).abs() < limit);
        for step in 0..400 {
            let point = [step as f32 * 0.61, step as f32 * 0.37 - 70.0];
            for lod in [0.0, 1.3, 6.5] {
                let value = pattern.at(LAYER, point, lod);
                let repeated = pattern.at(LAYER, [point[0] - side, point[1] + 2.0 * side], lod);
                assert!(near(value, repeated, 1.0e-2), "{point:?} {lod}");
            }
            let edge = pattern.at(LAYER, [step as f32 * 0.01 - 2.0, 9.0], 0.0);
            let next = pattern.at(LAYER, [step as f32 * 0.01 - 1.99, 9.0], 0.0);
            assert!(near(edge, next, 0.05), "seam at {step}");
        }
        let texel = 7 * TILE_SIZE + 3;
        assert_eq!(pattern.at(0.0, [3.5, 7.5], 0.0), pattern.levels[0][texel]);
        assert_eq!(
            pattern.at(1.0, [3.5, 7.5], 0.0),
            pattern.levels[0][TILE_SIZE * TILE_SIZE + texel]
        );
        assert!(near(
            pattern.at(LAYER, [3.0, 7.0], 20.0),
            [1.0, 0.0],
            1.0e-4
        ));
    }
}
