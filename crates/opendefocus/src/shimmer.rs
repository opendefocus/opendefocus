//! Shimmer: the pattern that gives every defocused disc its own soft, tinted bands. The shader's `shimmer_weight` reads
//! it.
mod glass;

pub(crate) use crate::datamodel::SHIMMER_TILE_SIZE as TILE_SIZE;
use crate::parallel;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

/// Radius in texels of the discs that the first layer of the pattern is for; every further layer doubles it.
const FIRST_RADIUS: f32 = 16.0;
/// Layers of the pattern. Patches wider than a disc would change its brightness as a whole, and with it the total
/// light, so each layer is evened out over the surroundings of its own size of disc.
pub(crate) const LAYERS: usize = 5;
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
}

/// Returns the texel at the share `part` of the way from `a` to `b`.
fn mixed(a: Texel, b: Texel, part: f32) -> Texel {
    [0, 1].map(|index| a[index] * (1.0 - part) + b[index] * part)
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
}
