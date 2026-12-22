//! The shimmer pattern: the light that lands behind uneven glass, as tiles that repeat seamlessly.
//!
//! A surface bends an even grid of rays by its slope. Where rays gather there are bright bands and lines, where they
//! spread it is dim, and as no ray is lost the mean stays one. Glass bends blue more than red, so that the two part to
//! either side of a band: one side is orange and the other blue.
use crate::parallel;

/// Side of the tile in texels, a power of two.
pub(crate) const TILE_SIZE: usize = 1024;
/// Rays per texel and axis.
const RAYS: usize = 3;
/// Largest brightness of the pattern: the brightest folds are narrow and would flicker if they were brighter.
const PEAK: f32 = 4.0;
/// Smallest brightness of the pattern, so that every weight stays above zero.
const FLOOR: f32 = 0.05;
/// Largest tint as a share of the brightness, so that no colour goes below zero.
const TINT_LIMIT: f32 = 0.95;
/// Standard deviation in texels of the blur of the noise that decides where the glass is clean. It is wider than most
/// discs, so that some are nearly clean and others full of bands.
const PLACE_BLUR: f32 = 62.0;
/// Least and most brightness contrast from place to place.
const LIGHT_PLACES: [f32; 2] = [0.12, 1.5];
/// Least and most tint from place to place.
const TINT_PLACES: [f32; 2] = [0.05, 1.6];

/// Standard deviation of the surroundings over which a tile is evened out, per texel of its disc's radius.
const SURROUND: f32 = 0.35;
/// Times that a tile is evened out by the mean of its surroundings; the second corrects what the first leaves.
const EVENING_PASSES: usize = 2;

/// One texel of the pattern: the brightness and tint of its soft look, and then those of its sharp look. A brightness is
/// one on average; a tint is zero on average and adds to red what it takes from blue. As both looks keep these means and
/// neither takes a colour below zero, any mix of them does too.
pub(crate) type Texel = [f32; 4];

/// One set of bumps on a glass surface.
struct Bumps {
    /// Selects the random bumps.
    seed: u32,
    /// Size along and across the streaks, as the standard deviations in texels of the blur that shapes the bumps.
    size: [f32; 2],
    /// Root mean square distance in texels by which they bend a ray.
    bend: f32,
}

/// How the glass draws the light behind one surface.
struct Look {
    /// Bumps of the surface.
    bumps: [Bumps; 2],
    /// Standard deviation in texels of the blur of the light.
    blur: f32,
    /// Contrast of the light.
    contrast: f32,
    /// Distance in texels across the streaks by which red and blue part to either side of a band.
    part: usize,
    /// Standard deviation in texels of the blur that keeps the tint free of detail.
    tint_blur: f32,
    /// Standard deviation of the tint.
    tint: f32,
}

/// Broad, soft bands.
const SOFT: Look = Look {
    bumps: [
        Bumps {
            seed: 1,
            size: [143.0, 55.0],
            bend: 34.0,
        },
        Bumps {
            seed: 2,
            size: [176.0, 25.0],
            bend: 6.6,
        },
    ],
    blur: 20.0,
    contrast: 0.9,
    part: 26,
    tint_blur: 16.0,
    tint: 0.38,
};
/// Thin, sharp lines.
const SHARP: Look = Look {
    bumps: [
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
    ],
    blur: 1.2,
    contrast: 0.75,
    part: 5,
    tint_blur: 3.0,
    tint: 0.3,
};
/// Seed of the places where the brightness varies much or little.
const LIGHT_PLACES_SEED: u32 = 5;
/// Seed of the places where the tint is strong or faint.
const TINT_PLACES_SEED: u32 = 6;

/// Returns the pattern for discs of each of `radii` texels: `TILE_SIZE` rows of as many texels, whose means about hold
/// inside every disc too.
pub(super) fn tiles<const COUNT: usize>(radii: [f32; COUNT]) -> Vec<Vec<Texel>> {
    let looks = parallel::run_all([&SOFT, &SHARP].map(|look| move || tile(look)).into());
    let parts = looks
        .iter()
        .flat_map(|(light, tint)| radii.map(|radius| move || evened(light, tint, radius)))
        .collect();
    let parts = parallel::run_all(parts);
    let (soft, sharp) = parts.split_at(COUNT);
    soft.iter()
        .zip(sharp)
        .map(|(soft, sharp)| {
            soft.iter()
                .zip(sharp)
                .map(|(soft, sharp)| [soft[0], soft[1], sharp[0], sharp[1]])
                .collect()
        })
        .collect()
}

/// Returns `light` and `tint` for discs of `radius` texels, evened out over the surroundings of that size.
fn evened(light: &[f32], tint: &[f32], radius: f32) -> Vec<[f32; 2]> {
    let (mut light, mut tint) = (light.to_vec(), tint.to_vec());
    for _ in 0..EVENING_PASSES {
        let around = blurred(&light, [SURROUND * radius; 2]);
        for (value, around) in light.iter_mut().zip(around) {
            *value = (*value / around).clamp(FLOOR, PEAK);
        }
        let around = blurred(&tint, [SURROUND * radius; 2]);
        for (value, around) in tint.iter_mut().zip(around) {
            *value -= around;
        }
    }
    let light = with_unit_mean(light);
    for (value, light) in tint.iter_mut().zip(&light) {
        *value = value.clamp(-TINT_LIMIT * light, TINT_LIMIT * light);
    }
    let middle = mean(&tint);
    light
        .into_iter()
        .zip(tint)
        .map(|(light, tint)| [light, tint - middle])
        .collect()
}

/// Returns the brightness and the tint of `look`.
fn tile(look: &Look) -> (Vec<f32>, Vec<f32>) {
    let light = blurred(&light(&look.bumps), [look.blur; 2]);
    let brightness = places(LIGHT_PLACES_SEED, LIGHT_PLACES)
        .iter()
        .zip(&light)
        .map(|(place, light)| {
            (1.0 + place * look.contrast * (light.min(PEAK) - 1.0)).clamp(FLOOR, PEAK)
        })
        .collect();
    let soft = blurred(&light, [look.tint_blur; 2]);
    let parted: Vec<f32> = (0..soft.len())
        .map(|index| {
            let (x, y) = (index % TILE_SIZE, index / TILE_SIZE);
            soft[texel(x, y + TILE_SIZE - look.part)] - soft[texel(x, y + look.part)]
        })
        .collect();
    let scale = look.tint / deviation(&parted);
    let tint = places(TINT_PLACES_SEED, TINT_PLACES)
        .iter()
        .zip(parted)
        .map(|(place, tint)| place * scale * tint)
        .collect();
    (brightness, tint)
}

/// Returns a contrast per texel that drifts between the two values of `range`, from the random places of `seed`.
fn places(seed: u32, range: [f32; 2]) -> Vec<f32> {
    let noise = blurred(&white_noise(seed), [PLACE_BLUR; 2]);
    let scale = deviation(&noise);
    noise
        .iter()
        .map(|value| {
            let share = 0.5 + 0.5 * (value / scale).tanh();
            range[0] + (range[1] - range[0]) * share
        })
        .collect()
}

/// Returns the root mean square of `values`, which lie around zero.
fn deviation(values: &[f32]) -> f32 {
    let squares: Vec<f32> = values.iter().map(|value| value * value).collect();
    mean(&squares).sqrt()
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
