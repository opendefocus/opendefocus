//! The shimmer pattern: the light that lands behind three layers of uneven glass, as tiles that repeat seamlessly.
//!
//! Every layer bends an even grid of rays by the slope of its surface. Where rays gather there are bright folds and
//! streaks, where they spread it is dim, and as no ray is lost the mean stays one.
use crate::parallel;

/// Side of the tile in texels, a power of two.
pub(crate) const TILE_SIZE: usize = 1024;
/// Rays per texel and axis.
const RAYS: usize = 3;
/// Largest value of the pattern: the brightest folds are a few texels wide and would flicker if they were brighter.
const PEAK: f32 = 8.0;
/// Standard deviation in texels of the blur that turns the folds of the coarse layer into soft patches.
const PATCH_BLUR: f32 = 11.0;
/// Share of the light that passes the streak layer unbent.
const STREAK_BASE: f32 = 0.45;
/// Share of the light that passes the grain layer unbent.
const GRAIN_BASE: f32 = 0.75;

/// Standard deviation of the surroundings over which a tile is evened out, per texel of its disc's radius.
const SURROUND: f32 = 0.35;
/// Times that a tile is divided by the mean of its surroundings; the second corrects what the first leaves.
const EVENING_PASSES: usize = 2;

/// One set of bumps on a glass surface.
struct Bumps {
    /// Selects the random bumps.
    seed: u32,
    /// Size along and across the streaks, as the standard deviations in texels of the blur that shapes the bumps.
    size: [f32; 2],
    /// Root mean square distance in texels by which they bend a ray.
    bend: f32,
}

/// Surface behind which the soft bright patches gather.
const PATCHES: [Bumps; 2] = [
    Bumps {
        seed: 1,
        size: [80.0, 34.0],
        bend: 30.0,
    },
    Bumps {
        seed: 2,
        size: [70.0, 16.0],
        bend: 8.0,
    },
];
/// Surface that draws the silky streaks.
const STREAKS: [Bumps; 3] = [
    Bumps {
        seed: 3,
        size: [60.0, 22.0],
        bend: 7.2,
    },
    Bumps {
        seed: 4,
        size: [110.0, 3.5],
        bend: 2.6,
    },
    Bumps {
        seed: 5,
        size: [24.0, 7.0],
        bend: 2.4,
    },
];
/// Surface that draws the fine grain.
const GRAIN: [Bumps; 1] = [Bumps {
    seed: 6,
    size: [4.0, 3.0],
    bend: 1.1,
}];

/// Returns the pattern for discs of each of `radii` texels: `TILE_SIZE` rows of as many texels, with a mean of one that
/// about holds inside every disc too.
pub(super) fn tiles<const COUNT: usize>(radii: [f32; COUNT]) -> Vec<Vec<f32>> {
    let glass = tile();
    let glass = &glass;
    let evened = radii.map(|radius| {
        move || {
            let mut tile = glass.clone();
            for _ in 0..EVENING_PASSES {
                let around = blurred(&tile, [SURROUND * radius; 2]);
                tile.iter_mut()
                    .zip(around)
                    .for_each(|(value, around)| *value = (*value / around).min(PEAK));
            }
            with_unit_mean(tile)
        }
    });
    parallel::run_all(evened.into())
}

/// Returns the light behind all three layers.
fn tile() -> Vec<f32> {
    let surfaces: [&[Bumps]; 3] = [&PATCHES, &STREAKS, &GRAIN];
    let layers = parallel::run_all(surfaces.map(|bumps| move || light(bumps)).into());
    let patches = blurred(&layers[0], [PATCH_BLUR; 2]);
    patches
        .iter()
        .zip(layers[1].iter().zip(&layers[2]))
        .map(|(patch, (streak, grain))| {
            let streak = STREAK_BASE + (1.0 - STREAK_BASE) * streak;
            let grain = GRAIN_BASE + (1.0 - GRAIN_BASE) * grain;
            (patch * streak * grain).min(PEAK)
        })
        .collect()
}

/// Returns `values` divided by their mean.
fn with_unit_mean(mut values: Vec<f32>) -> Vec<f32> {
    let mean = mean(&values);
    for value in &mut values {
        *value /= mean;
    }
    values
}

/// Returns the mean of `values`.
fn mean(values: &[f32]) -> f32 {
    (values.iter().map(|value| f64::from(*value)).sum::<f64>() / values.len() as f64) as f32
}

/// Returns the light behind a surface with `bumps`: the density of the rays that it bends.
fn light(bumps: &[Bumps]) -> Vec<f32> {
    let mut bend = vec![[0.0f32; 2]; TILE_SIZE * TILE_SIZE];
    for bumps in bumps {
        let height = blurred(&white_noise(bumps.seed), bumps.size);
        let slope = |index: usize| {
            let (x, y) = (index % TILE_SIZE, index / TILE_SIZE);
            [
                height[texel(x + 1, y)] - height[texel(x + TILE_SIZE - 1, y)],
                height[texel(x, y + 1)] - height[texel(x, y + TILE_SIZE - 1)],
            ]
        };
        let steepness: Vec<f32> = (0..height.len())
            .map(|index| slope(index).iter().map(|part| part * part).sum())
            .collect();
        let scale = bumps.bend / mean(&steepness).sqrt();
        for (index, bend) in bend.iter_mut().enumerate() {
            let slope = slope(index);
            *bend = [0, 1].map(|axis| bend[axis] + scale * slope[axis]);
        }
    }
    let mut density = vec![0.0; TILE_SIZE * TILE_SIZE];
    let share = 1.0 / (RAYS * RAYS) as f32;
    for row in 0..TILE_SIZE * RAYS {
        for column in 0..TILE_SIZE * RAYS {
            let start = [column, row].map(|ray| (ray as f32 + 0.5) / RAYS as f32 - 0.5);
            let mut end = start;
            for (index, weight) in corners(start) {
                for axis in 0..2 {
                    end[axis] += weight * bend[index][axis];
                }
            }
            for (index, weight) in corners(end) {
                density[index] += share * weight;
            }
        }
    }
    density
}

/// Returns the index of the texel at `x` and `y`, which wrap around the tile.
fn texel(x: usize, y: usize) -> usize {
    (y % TILE_SIZE) * TILE_SIZE + x % TILE_SIZE
}

/// Returns the four texels around `at` (x, y), in texels from the middle of the first, with their bilinear weights.
fn corners(at: [f32; 2]) -> [(usize, f32); 4] {
    let base = at.map(f32::floor);
    let part = [at[0] - base[0], at[1] - base[1]];
    let [x, y] = base.map(|value| (value as i32).rem_euclid(TILE_SIZE as i32) as usize);
    [
        (texel(x, y), (1.0 - part[0]) * (1.0 - part[1])),
        (texel(x + 1, y), part[0] * (1.0 - part[1])),
        (texel(x, y + 1), (1.0 - part[0]) * part[1]),
        (texel(x + 1, y + 1), part[0] * part[1]),
    ]
}

/// Returns a tile of independent random values around zero for `seed`.
fn white_noise(seed: u32) -> Vec<f32> {
    (0..(TILE_SIZE * TILE_SIZE) as u32)
        .map(|index| {
            let mut bits = index.wrapping_mul(0x9e37_79b1) ^ seed.wrapping_mul(0xc2b2_ae3d);
            bits = (bits ^ (bits >> 16)).wrapping_mul(0x85eb_ca6b);
            bits = (bits ^ (bits >> 13)).wrapping_mul(0xc2b2_ae35);
            (bits ^ (bits >> 16)) as f32 / u32::MAX as f32 - 0.5
        })
        .collect()
}

/// Returns `values` blurred by about a Gaussian of the standard deviations `size` (x, y) in texels, around the tile.
fn blurred(values: &[f32], size: [f32; 2]) -> Vec<f32> {
    // Each pass blurs the rows and returns the transposed tile.
    blurred_rows(&blurred_rows(values, size[0]), size[1])
}

/// Returns the transpose of `values` with its rows blurred by three boxes, which together are close to a Gaussian of
/// the standard deviation `size` in texels.
fn blurred_rows(values: &[f32], size: f32) -> Vec<f32> {
    /// Boxes that approach the Gaussian.
    const BOXES: usize = 3;
    // A box of side s has the variance (s^2 - 1) / 12.
    let side = (12.0 * size * size / BOXES as f32 + 1.0).sqrt();
    let reach = (((side - 1.0) / 2.0).round() as usize).max(1);
    let share = 1.0 / (2 * reach + 1) as f64;
    let mut transposed = vec![0.0; values.len()];
    for (y, row) in values.as_chunks::<TILE_SIZE>().0.iter().enumerate() {
        let mut row = row.to_vec();
        for _ in 0..BOXES {
            let at = |x: usize| f64::from(row[x % TILE_SIZE]);
            let mut sum: f64 = (0..=2 * reach).map(|x| at(TILE_SIZE - reach + x)).sum();
            row = (0..TILE_SIZE)
                .map(|x| {
                    let value = sum * share;
                    sum += at(x + reach + 1) - at(x + TILE_SIZE - reach);
                    value as f32
                })
                .collect();
        }
        for (x, value) in row.into_iter().enumerate() {
            transposed[x * TILE_SIZE + y] = value;
        }
    }
    transposed
}
