//! Planning of water on the front glass of the lens: the lights that the water catches, the blobs that bend them into
//! flares, the large planes that light up near them, and the soft drops of daylight.
use super::{post_applies, water::ALIGNMENT};
use crate::{
    datamodel::Settings,
    lens_field::LensField,
    parallel::{band_rows, run_all},
};
use ndarray::{ArrayView2, ArrayView3, Axis, s};

/// Edge in pixels of the squares of the frame that are gathered into one light each.
const LIGHT_BLOCK: usize = 16;
/// Most lights that a frame gathers; more lights than that merge into larger squares.
const MAX_LIGHTS: usize = 256;
/// Largest variation: how far the glass that a light in the corner of the frame passes is from the middle, in radii of
/// the aperture.
pub(crate) const MAX_VARIATION: f32 = 4.0;
/// Largest distance from the middle of a blob to the middle of the glass along an axis, in radii of the aperture.
const GLASS: f32 = MAX_VARIATION + 1.3;
/// Most drops of water on the glass, at an amount of one: about three on a glass as large as the aperture.
const FLARE_DROPS: f32 = 110.0;
/// Blobs that make up a drop.
const BLOBS: usize = 22;
/// Farthest that a blob lies from the middle of its drop, in radii of the aperture.
const DROP_RADIUS: f32 = 0.55;
/// Most that overlapping blobs bend light, as a share of the reach of the flares.
const STRONGEST_BEND: f32 = 1.3;
/// Share of the blobs of a drop that bend light even without detail.
const SMOOTH: f32 = 0.10;
/// Share of the blobs over which finer ones fade out.
const FADE: f32 = 0.15;
/// Distance from its middle at which a blob no longer bends light, in its sizes.
const BLOB_REACH: f32 = 4.2;
/// How far water creeps down the glass per frame, in radii of the aperture: drops mostly stay where they are.
const CREEP: f32 = 0.0004;
/// Pixels around a pixel whose counts of light the smoothing reads: five texels, and one for the blend between them.
const COUNT_REACH: u32 = 12;
/// Most planes.
pub(crate) const MAX_PLANES: u32 = 8;
/// Most drops of daylight, at an amount of one.
const MAX_DROPS: f32 = 220.0;
/// Farthest that a soft drop reaches from its middle, in mean radii: the largest size, stretch, outline and fade.
const LARGEST_DROP: f32 = 1.33 * 1.7 * 1.12 * 1.7;
/// Distance to the middle of a plane at which a light has 1/e of its effect, in frame heights.
const PLANE_REACH: f32 = 0.42;
/// Rec. 709 luminance weights of linear RGB.
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// Even random numbers from zero up to one.
struct Random(u32);

impl Random {
    /// Returns the next number.
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        let word = ((self.0 >> ((self.0 >> 28) + 4)) ^ self.0).wrapping_mul(277_803_737);
        ((word >> 22) ^ word) as f32 / 4_294_967_296.0
    }

    /// Returns the next number from `low` up to `high`.
    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.next()
    }
}

/// A light in the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct Light {
    /// Middle in physical full-frame pixels, signed radius of its bokeh in pixels, and number of its first grain.
    pub(crate) place: [f32; 4],
    /// Sum of the RGB over its pixels, and its number of grains.
    pub(crate) color: [f32; 4],
    /// Middle of the glass that it passes in radii of the aperture, and the first and the number of the blobs there.
    pub(crate) glass: [f32; 4],
}

/// Light that the glass catches in a frame.
pub(crate) struct CaughtLight {
    /// The bright lights of the frame.
    pub(crate) lights: Vec<Light>,
    /// Mean RGB of the frame.
    pub(crate) mean: [f32; 3],
}

/// A blob of water that bends light.
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct Blob {
    /// Middle on the glass in radii of the aperture, and the cosine and sine of its direction.
    place: [f32; 4],
    /// One over its size along and across its direction, how far it bends light at most as a share of the size of the
    /// flares, and 0.
    shape: [f32; 4],
}

/// A large see-through plane: a drop so close to the lens that it is far out of focus.
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct Plane {
    /// Middle in physical full-frame pixels, radius, and direction of the crisp part of the edge.
    place: [f32; 4],
    /// RGB, and direction of the streaks.
    color: [f32; 4],
    /// Phases of the waves of the outline.
    phases: [f32; 4],
    /// Cosine and sine of the direction in which it is stretched, the stretch, and a random number.
    stretch: [f32; 4],
}

/// A soft drop of daylight.
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct Smudge {
    /// Middle in physical full-frame pixels, radius, and opacity.
    place: [f32; 4],
    /// Cosine and sine of the direction away from the middle of the frame, the stretch, and a phase.
    shape: [f32; 4],
}

/// Water on the lens planned for a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WetLens {
    /// Share of the light in the flares.
    pub(crate) flares: f32,
    /// How far the flares reach in physical pixels.
    pub(crate) flare_reach: f32,
    /// Share of the light in the planes, their radius in physical pixels, and their number.
    planes: [f32; 3],
    /// Contrast of the streaks in the planes.
    pub(crate) streaks: f32,
    /// How far the glass that a light in the corner of the frame passes is from the middle, in radii of the aperture.
    variation: f32,
    /// Number of drops on the glass that bend light into flares.
    amount: usize,
    /// How much of the water is fine, from 0 to 1.
    detail: f32,
    /// Number of drops of daylight, and their mean radius in physical pixels.
    drops: [f32; 2],
    /// Luminance above which light flares.
    threshold: f32,
    /// Selects the random water.
    seed: u32,
    /// How far the water has crept down the glass, in radii of the aperture.
    crept: f32,
    /// Frame size in physical pixels.
    pub(crate) frame: [f32; 2],
    /// Factors from pixels to physical pixels.
    pub(crate) aspect: [f32; 2],
}

impl WetLens {
    /// Plans the water of `settings`, or `None` when it is off or the render is a setup overlay.
    pub(crate) fn new(settings: &Settings) -> Option<Self> {
        let wet = &settings.post.wet_lens;
        if !wet.enable
            || wet.flares <= 0.0 && wet.planes <= 0.0 && wet.drops <= 0.0
            || !post_applies(settings)
        {
            return None;
        }
        let aspect = LensField::new(settings).aspect;
        let size = &settings.render.resolution;
        let frame = [size.x as f32 * aspect[0], size.y as f32 * aspect[1]];
        Some(Self {
            flares: wet.flares,
            flare_reach: wet.flare_size * frame[1],
            planes: [
                wet.planes,
                wet.plane_size * frame[1],
                wet.plane_count.min(MAX_PLANES) as f32,
            ],
            streaks: wet.streaks,
            variation: wet.variation,
            amount: (wet.amount * FLARE_DROPS).round() as usize,
            detail: wet.detail,
            drops: [wet.drops * MAX_DROPS, wet.drop_size * frame[1]],
            threshold: wet.threshold,
            seed: wet.seed,
            crept: wet.frame * wet.speed * CREEP,
            frame,
            aspect,
        })
    }

    /// Power by which light that bends little bends even less: fine water is mostly a thin film.
    pub(crate) fn film(&self) -> f32 {
        self.detail.sqrt()
    }

    /// Radii of the aperture that the view moves over the glass per physical pixel in the frame.
    pub(crate) fn glass_per_pixel(&self) -> f32 {
        self.variation / (0.5 * self.frame[0].hypot(self.frame[1]))
    }

    /// Radius of the glass around a light through which water can send its light into the aperture, in radii of that.
    pub(crate) fn lit_glass(&self) -> f32 {
        1.0 + STRONGEST_BEND * self.flare_reach * self.glass_per_pixel()
    }

    /// Returns whether the water needs the lights of the frame.
    pub(crate) fn needs_lights(&self) -> bool {
        self.flares > 0.0 || self.planes[0] > 0.0
    }

    /// Gathers the light above the threshold in `source`, the frame before the lens whose first pixel is at the
    /// full-frame pixel `origin`, into at most [`MAX_LIGHTS`] lights. `coc` holds the signed radius of the bokeh of
    /// every pixel.
    pub(crate) fn lights(
        &self,
        source: &ArrayView3<'_, f32>,
        coc: &ArrayView2<'_, f32>,
        origin: [i32; 2],
    ) -> Vec<Light> {
        let (height, width, channels) = source.dim();
        if channels < 3 {
            return Vec::new();
        }
        let rows = height.div_ceil(LIGHT_BLOCK);
        let per_task = band_rows((rows, width * LIGHT_BLOCK, channels)).max(1);
        let tasks = (0..rows).step_by(per_task).map(|first| {
            move || -> Vec<Sum> {
                (first..(first + per_task).min(rows))
                    .flat_map(|row| {
                        (0..width.div_ceil(LIGHT_BLOCK)).map(move |column| (row, column))
                    })
                    .map(|at| self.block_light(source, coc, at))
                    .collect()
            }
        });
        let sums: Vec<Sum> = run_all(tasks.collect()).into_iter().flatten().collect();
        let mut grid = (sums, width.div_ceil(LIGHT_BLOCK));
        while grid.0.iter().filter(|sum| sum.weight > 0.0).count() > MAX_LIGHTS {
            grid = merged(&grid.0, grid.1);
        }
        let offset = [
            origin[0] as f32 * self.aspect[0],
            origin[1] as f32 * self.aspect[1],
        ];
        grid.0
            .iter()
            .filter(|sum| sum.weight > 0.0)
            .map(|sum| sum.light(offset))
            .collect()
    }

    /// Adds up the light above the threshold in the square at the row and column `at` of the grid.
    fn block_light(
        &self,
        source: &ArrayView3<'_, f32>,
        coc: &ArrayView2<'_, f32>,
        at: (usize, usize),
    ) -> Sum {
        let (height, width, _) = source.dim();
        let (top, left) = (at.0 * LIGHT_BLOCK, at.1 * LIGHT_BLOCK);
        let (bottom, right) = (
            (top + LIGHT_BLOCK).min(height),
            (left + LIGHT_BLOCK).min(width),
        );
        let mut sum = Sum::default();
        let block = source.slice(s![top..bottom, left..right, ..3]);
        for (y, row) in block.axis_iter(Axis(0)).enumerate() {
            for (x, pixel) in row.axis_iter(Axis(0)).enumerate() {
                let luma: f32 = pixel
                    .iter()
                    .zip(LUMA)
                    .map(|(value, weight)| value * weight)
                    .sum();
                if luma > self.threshold && luma.is_finite() {
                    let share = (luma - self.threshold) / luma;
                    let place = [
                        ((left + x) as f32 + 0.5) * self.aspect[0],
                        ((top + y) as f32 + 0.5) * self.aspect[1],
                    ];
                    let rgb = [pixel[0], pixel[1], pixel[2]].map(|value| value.max(0.0) * share);
                    sum.add(rgb, luma * share, place, coc[[top + y, left + x]]);
                }
            }
        }
        sum
    }

    /// Returns the blobs of water in front of each of `lights`, one light after the other, and writes which they are into
    /// the lights.
    pub(crate) fn blobs_before(&self, lights: &mut [Light]) -> Vec<Blob> {
        let blobs = self.blobs();
        let [width, height] = self.frame;
        let (scale, lit) = (self.glass_per_pixel(), self.lit_glass());
        let mut before = Vec::new();
        for light in lights {
            let glass = [
                scale * (light.place[0] - 0.5 * width),
                scale * (light.place[1] - 0.5 * height),
            ];
            let first = before.len();
            before.extend(blobs.iter().filter(|blob| {
                let distance = (blob.place[0] - glass[0]).hypot(blob.place[1] - glass[1]);
                blob.shape[2] > 0.0 && distance < lit + BLOB_REACH / blob.shape[0]
            }));
            light.glass = [
                glass[0],
                glass[1],
                first as f32,
                (before.len() - first) as f32,
            ];
        }
        before
    }

    /// Returns the blobs of water that make up the drops on the glass.
    fn blobs(&self) -> Vec<Blob> {
        let mut random = Random(self.seed.wrapping_mul(2_654_435_761).wrapping_add(11));
        let span = 2.0 * GLASS;
        let mut blobs = Vec::with_capacity(self.amount * BLOBS);
        for _ in 0..self.amount {
            let across = random.between(-GLASS, GLASS);
            let down = random.between(0.0, span) + self.crept * random.between(0.0, 2.0);
            let middle = [across, down.rem_euclid(span) - GLASS];
            blobs.extend((0..BLOBS).map(|index| self.blob(&mut random, index, middle)));
        }
        blobs
    }

    /// Returns the blob `index` of the drop at `middle` on the glass, with its shape from `random`.
    fn blob(&self, random: &mut Random, index: usize, middle: [f32; 2]) -> Blob {
        // The largest blob gives the veil, and ever smaller and longer ones add folds and rays.
        let fine = index as f32 / BLOBS as f32;
        let size = 0.38 * (0.035_f32 / 0.38).powf(fine) * random.between(0.7, 1.25);
        let long = random.between(1.0, 2.0 + 4.0 * fine);
        let turn = random.between(0.0, std::f32::consts::PI);
        let (away, angle) = (
            DROP_RADIUS * random.next(),
            random.between(0.0, std::f32::consts::TAU),
        );
        // Without detail only the largest blobs bend light, which gives broad, smooth veils.
        let kept = ((SMOOTH + (1.0 - SMOOTH) * self.detail - fine) / FADE + 1.0).clamp(0.0, 1.0);
        let bend = kept * (1.0 - 0.8 * fine) * random.between(0.4, 1.0);
        Blob {
            place: [
                middle[0] + away * angle.cos(),
                middle[1] + away * angle.sin(),
                turn.cos(),
                turn.sin(),
            ],
            shape: [1.0 / (size * long.sqrt()), long.sqrt() / size, bend, 0.0],
        }
    }

    /// Returns the planes, lit by `lights`. They stay where they are, and only their brightness follows the lights.
    pub(crate) fn planes(&self, lights: &[Light]) -> Vec<Plane> {
        let [share, radius, count] = self.planes;
        if share <= 0.0 || radius <= 0.0 {
            return Vec::new();
        }
        let mut random = Random(self.seed.wrapping_mul(2_654_435_761).wrapping_add(47));
        let [width, height] = self.frame;
        let corner = [
            f32::from(random.next() < 0.5),
            f32::from(random.next() < 0.5),
        ];
        (0..count as usize)
            .map(|index| {
                // They hang together near one corner, and the later ones farther from it.
                let away = 0.12 + 0.95 * index as f32 / MAX_PLANES as f32 * 2.0;
                let angle = random.between(0.0, std::f32::consts::FRAC_PI_2);
                let middle = [
                    (corner[0] * width - angle.cos() * away * height * (2.0 * corner[0] - 1.0)),
                    (corner[1] * height
                        - angle.sin() * away.min(0.75) * height * (2.0 * corner[1] - 1.0)),
                ];
                let size = radius * random.between(0.78, 1.22);
                let faint = if index < 2 {
                    1.0
                } else {
                    random.between(0.35, 0.9)
                };
                let area = std::f32::consts::PI * size * size;
                let mut color = [0.0_f32; 3];
                for light in lights {
                    let distance = (light.place[0] - middle[0]).hypot(light.place[1] - middle[1]);
                    let near = (-(distance / (PLANE_REACH * height)).powi(2)).exp();
                    for (sum, value) in color.iter_mut().zip(light.color) {
                        *sum += value * near * share * faint / area;
                    }
                }
                // The crisp part of the edge faces the middle of the frame.
                let inward = (0.5 * height - middle[1]).atan2(0.5 * width - middle[0]);
                let turn = random.between(0.0, std::f32::consts::PI);
                Plane {
                    place: [
                        middle[0],
                        middle[1],
                        size,
                        inward + random.between(-0.5, 0.5),
                    ],
                    color: [color[0], color[1], color[2], random.between(0.9, 2.2)],
                    phases: [0; 4].map(|_: i32| random.between(0.0, std::f32::consts::TAU)),
                    stretch: [
                        turn.cos(),
                        turn.sin(),
                        random.between(1.0, 1.25),
                        random.next(),
                    ],
                }
            })
            .collect()
    }

    /// Returns the soft drops of daylight.
    pub(crate) fn smudges(&self) -> Vec<Smudge> {
        let mut random = Random(self.seed.wrapping_mul(2_654_435_761).wrapping_add(83));
        let [width, height] = self.frame;
        (0..self.drops[0].round() as usize)
            .map(|_| {
                let place = [
                    random.between(-0.02, 1.02) * width,
                    random.between(-0.02, 1.02) * height,
                ];
                let outward = [place[0] - 0.5 * width, place[1] - 0.5 * height];
                let far = outward[0].hypot(outward[1]).max(1.0);
                let field = (far / (0.5 * width.hypot(height))).min(1.0);
                let size = self.drops[1] * random.between(0.67, 1.33);
                Smudge {
                    place: [place[0], place[1], size, random.between(0.5, 1.0)],
                    shape: [
                        outward[0] / far,
                        outward[1] / far,
                        1.0 + 0.7 * field * random.next(),
                        random.between(0.0, std::f32::consts::TAU),
                    ],
                }
            })
            .collect()
    }
}

/// Returns the mean RGB of `image`, without the values that are not finite.
pub(crate) fn mean(image: &ArrayView3<'_, f32>) -> [f32; 3] {
    let rows = band_rows(image.dim());
    let tasks = image.axis_chunks_iter(Axis(0), rows).map(|band| {
        move || {
            let mut sum = [0.0_f64; 3];
            for pixel in band.rows() {
                for (total, value) in sum.iter_mut().zip(pixel) {
                    if value.is_finite() {
                        *total += f64::from(*value);
                    }
                }
            }
            sum
        }
    });
    let pixels = (image.dim().0 * image.dim().1).max(1) as f64;
    let sums = run_all(tasks.collect());
    std::array::from_fn(|channel| {
        (sums.iter().map(|sum| sum[channel]).sum::<f64>() / pixels) as f32
    })
}

/// Pixels around a pixel that the water of `settings` reads: the picture in a soft drop, or the counts beside a texel.
pub(crate) fn reach(settings: &Settings) -> u32 {
    WetLens::new(settings).map_or(0, |wet| {
        if wet.drops[0] < 0.5 {
            return COUNT_REACH;
        }
        (LARGEST_DROP * wet.drops[1]).ceil() as u32 + COUNT_REACH + 2 * ALIGNMENT
    })
}

/// Pixels of the source that the water of `settings` needs around a region: the whole frame, as its lights and its mean
/// decide what the water shows. Zero without water.
pub(crate) fn context(settings: &Settings) -> u32 {
    let size = settings.render.resolution;
    WetLens::new(settings).map_or(0, |_| size.x.max(size.y) + reach(settings))
}

/// Edge in pixels that the window of the water of `settings` aligns to; one without water.
pub(crate) fn alignment(settings: &Settings) -> u32 {
    WetLens::new(settings).map_or(1, |wet| if wet.drops[0] < 0.5 { 2 } else { ALIGNMENT })
}

/// Light added up over a square of the frame.
#[derive(Clone, Copy, Debug, Default)]
struct Sum {
    /// RGB.
    rgb: [f32; 3],
    /// Luminance, and its products with the position and the bokeh radius.
    weight: f32,
    /// Position in physical pixels times luminance.
    place: [f32; 2],
    /// Signed bokeh radius times luminance.
    coc: f32,
}

impl Sum {
    /// Adds light of the colour `rgb` and the luminance `weight` at `place`, with the bokeh radius `coc`.
    fn add(&mut self, rgb: [f32; 3], weight: f32, place: [f32; 2], coc: f32) {
        for (sum, value) in self.rgb.iter_mut().zip(rgb) {
            *sum += value;
        }
        self.weight += weight;
        self.place[0] += place[0] * weight;
        self.place[1] += place[1] * weight;
        self.coc += coc * weight;
    }

    /// Returns the light at its middle, moved by `offset` physical pixels.
    fn light(&self, offset: [f32; 2]) -> Light {
        let [x, y] = self.place.map(|value| value / self.weight);
        Light {
            place: [x + offset[0], y + offset[1], self.coc / self.weight, 0.0],
            color: [self.rgb[0], self.rgb[1], self.rgb[2], 0.0],
            glass: [0.0; 4],
        }
    }
}

/// Merges every two by two squares of `sums`, a grid with `columns` columns, and returns the smaller grid and its columns.
fn merged(sums: &[Sum], columns: usize) -> (Vec<Sum>, usize) {
    let half = columns.div_ceil(2);
    let mut grid = vec![Sum::default(); sums.len().div_ceil(columns).div_ceil(2) * half];
    for (index, sum) in sums.iter().enumerate() {
        let target = &mut grid[index / columns / 2 * half + index % columns / 2];
        for (total, value) in target.rgb.iter_mut().zip(sum.rgb) {
            *total += value;
        }
        target.weight += sum.weight;
        target.place[0] += sum.place[0];
        target.place[1] += sum.place[1];
        target.coc += sum.coc;
    }
    (grid, half)
}

#[cfg(test)]
mod tests;
