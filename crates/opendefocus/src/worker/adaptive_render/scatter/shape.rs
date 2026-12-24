//! The disc of one scattered highlight with an aperture image or lens effects. What only depends on the source, such as
//! its place on the screen, is worked out once, and the weights only for the pixels the disc can reach.
use super::lens::{ASTIGMATISM_SCALE, Lens};
use crate::convolve_settings::{GlobalFlags, NonUniformFlags};
use crate::{coma, shimmer::DiscPattern, spherical};
use glam::Vec2;
use std::ops::Range;

/// Value of the barndoor edge function at which the cut lies (`BARNDOOR_EDGE`).
const BARNDOOR_EDGE: f32 = 1.0e-5;
/// CoC in pixels from which catseye and barndoors reach their full amount (`0.2` in the gather).
const EFFECT_FULL_COC: f32 = 5.0;
/// Share of the catseye from which its mask is fully there, as in the gather.
const CATSEYE_MASK_SHARE: f32 = 0.125;
/// Pixels from the radius to the end of the feather, and as many again for rounding.
const RIM: f32 = 1.0;
/// Squared length in lens pixels of one pixel along a row below which its columns are not worked out.
const MIN_COLUMN_SCALE: f32 = 1.0e-6;

/// Returns `value` raised to `exponent` with its sign kept.
fn signed_pow(value: f32, exponent: f32) -> f32 {
    value.signum() * value.abs().powf(exponent)
}

/// The kernel of one colour channel.
#[derive(Clone, Copy)]
struct Kernel {
    /// Signed radius in pixels.
    radius: f32,
    /// Radius in pixels up to the middle of the feather.
    support: f32,
    /// Whether the disc is turned over (`INVERSE_FOREGROUND_BOKEH_SHAPE`).
    inverted: bool,
    /// Shift (x, y) in the round lens space of a turned disc without an aperture image.
    shift: [f32; 2],
    /// Coefficient of the spherical aberration profile, `None` without the effect.
    spherical: Option<f32>,
    /// Texels (x, y) of the aperture image per pixel and its mip level; zero without an image.
    image: ([f32; 2], f32),
    /// Coma of the disc ([`coma::vector`], faded for its radius), `None` without the effect.
    coma: Option<Vec2>,
}

impl Kernel {
    /// Prepares the kernel of a disc of signed `radius` for the enabled `effects` of `lens`, whose factors from pixels
    /// to the round lens space are `aspect`, and the unfaded `coma` of its source.
    fn new(
        lens: &Lens,
        effects: NonUniformFlags,
        aspect: [f32; 2],
        coma: Vec2,
        radius: f32,
    ) -> Self {
        let settings = &lens.settings;
        let texels = [
            settings.filter_resolution.x as f32,
            settings.filter_resolution.y as f32,
        ];
        let support = radius.abs().max(0.5);
        let inverted = turned_over(lens, radius > 0.0);
        let shift = if inverted && texels[0] > 0.0 && texels[1] > 0.0 {
            texels.map(|size| 2.0 * support / size)
        } else {
            [0.0; 2]
        };
        let image = lens.aperture.as_ref().map(|_| {
            let extent = [
                settings.filter_aspect_ratio.min(1.0),
                settings.filter_aspect_ratio_normalizer.min(1.0),
            ];
            let diameter = extent.map(|share| (radius.abs() * 2.0).max(1.0) * share);
            let max_scale =
                (diameter[0] / (texels[0] * aspect[0])).max(diameter[1] / (texels[1] * aspect[1]));
            let scale = [texels[0] / diameter[0], texels[1] / diameter[1]];
            (scale, (1.0 / max_scale).log2().max(0.0))
        });
        Self {
            radius,
            support,
            inverted,
            shift,
            spherical: effects
                .contains(NonUniformFlags::SPHERICAL_ENABLED)
                .then(|| {
                    let amount = settings.spherical_amount;
                    spherical::coefficient(amount, radius, settings.full_size_scale)
                }),
            image: image.unwrap_or_default(),
            coma: Some(coma * coma::fade(radius, settings.full_size_scale))
                .filter(|coma| *coma != Vec2::ZERO),
        }
    }

    /// Returns the offset (x, y) in the round lens space at which the pupil shows a pixel at the offset `round` from the
    /// source, and the brightness there (`coma_at`).
    fn pupil(&self, round: [f32; 2]) -> ([f32; 2], f32) {
        self.coma.map_or((round, 1.0), |coma| {
            let (pupil, brightness) = coma::warp(Vec2::from_array(round) / self.support, coma);
            ((pupil * self.support).to_array(), brightness)
        })
    }

    /// Returns the spherical aberration profile at the share `u` of the radius, one without the effect
    /// (`spherical_weight`).
    fn profile(&self, u: f32) -> f32 {
        self.spherical.map_or(1.0, |k| {
            spherical::profile(spherical::pixel_share(u, self.support), k)
        })
    }
}

/// Returns whether `lens` turns over a disc in `front` of the focus.
fn turned_over(lens: &Lens, front: bool) -> bool {
    front
        && GlobalFlags::from_bits_truncate(lens.settings.flags)
            .contains(GlobalFlags::INVERSE_FOREGROUND_BOKEH_SHAPE)
}

/// How the lens effects see one source position.
#[derive(Clone, Copy)]
struct Place {
    /// Rows of the astigmatic warp, for a source behind the focus and one in front of it; zero without the effect.
    warps: [[[f32; 3]; 2]; 2],
    /// Centre (x, y) of the catseye circle, zero without the effect.
    catseye: [f32; 2],
    /// Offset and strength of the barndoors per axis, zero without the effect.
    barndoors: [[f32; 2]; 2],
}

/// The shape of the disc of one source.
pub(super) struct Shape<'a> {
    /// The lens of the frame.
    lens: &'a Lens,
    /// Enabled non-uniform effects.
    effects: NonUniformFlags,
    /// Position (row, column) of the source.
    source: [f32; 2],
    /// Signed CoC of the source.
    coc: f32,
    /// Factors (x, y) from pixel offsets to the round lens space.
    aspect: [f32; 2],
    /// Kernel per channel.
    kernels: [Kernel; 4],
    /// Kernel of a disc of the CoC, through which the catseye and the barndoors see the pupil.
    pupil: Kernel,
    /// Whether all channels have the same kernel.
    uniform: bool,
    /// Share of the catseye that the source has, which grows from where the effect starts.
    catseye_share: f32,
    /// Size (x, y) in texels of the aperture image.
    texels: [f32; 2],
    /// Shimmer of the disc, `None` without.
    shimmer: Option<DiscPattern<'a>>,
    /// What the effects need of the source, or `None` with stretched pixels, where the gather finds another position for
    /// every pixel of the disc.
    place: Option<Place>,
}

impl<'a> Shape<'a> {
    /// Prepares the disc of signed `coc` of a source at `source` (row, column).
    pub(super) fn new(lens: &'a Lens, source: [f32; 2], coc: f32) -> Self {
        let (effects, aspect, coma) = (lens.effects(), lens.aspect(), lens.coma(source));
        let kernels = lens
            .settings
            .axial_radii(coc)
            .map(|radius| Kernel::new(lens, effects, aspect, coma, radius));
        let size = lens.settings.filter_resolution;
        let mut shape = Self {
            lens,
            effects,
            source,
            coc,
            aspect,
            kernels,
            pupil: Kernel::new(lens, effects, aspect, coma, coc),
            uniform: kernels
                .iter()
                .all(|kernel| kernel.radius.to_bits() == kernels[0].radius.to_bits()),
            texels: [size.x as f32, size.y as f32],
            shimmer: lens
                .shimmer
                .as_ref()
                .and_then(|pattern| pattern.of_disc(&lens.settings, coc)),
            catseye_share: lens
                .settings
                .catseye_share(glam::Vec2::from_array(lens.real_position(source))),
            place: None,
        };
        // Neither factor is below one.
        if aspect.iter().all(|&factor| factor <= 1.0) {
            shape.place = Some(shape.place(lens.real_position(source)));
        }
        shape
    }

    /// Works out what the effects need of a source at the frame position `real` (x, y).
    fn place(&self, real: [f32; 2]) -> Place {
        let screen = self.lens.screen(real);
        let mut place = Place {
            warps: [[[0.0; 3]; 2]; 2],
            catseye: [0.0; 2],
            barndoors: [[0.0; 2]; 2],
        };
        if self.effects.contains(NonUniformFlags::ASTIGMATISM_ENABLED) {
            place.warps = [false, true].map(|front| self.warp(real, screen, front));
        }
        if self.effects.contains(NonUniformFlags::CATSEYE_ENABLED) {
            place.catseye = self
                .catseye_centre(screen)
                .map(|at| at * self.catseye_share);
        }
        if self.effects.contains(NonUniformFlags::BARNDOORS_ENABLED) {
            place.barndoors = self.barndoors(screen);
        }
        place
    }

    /// Returns the astigmatic warp of a source at the frame position `source` and screen position `screen`, rotated by
    /// the source's direction to the lens centre (the shader's `astigmatic_offset`): per axis the factors of the
    /// aspect-corrected distance (x, y) and the strength of their sum, to be scaled by [`Self::warp_scale`]. A source in `front` of the focus takes the
    /// other direction than one behind it when the foreground is inverted.
    fn warp(&self, source: [f32; 2], screen: [f32; 2], front: bool) -> [[f32; 3]; 2] {
        let lens = &self.lens.settings;
        let delta = [lens.center.x - source[0], lens.center.y - source[1]];
        let mut rotation = [0.0, 1.0, 0.0, 1.0];
        let length = delta[0].hypot(delta[1]);
        if length > 0.0 {
            let [dx, dy] = delta.map(|value| value / length);
            [rotation[0], rotation[1]] = if source[1] < lens.center.y {
                [-dx, dy.abs()]
            } else {
                [dx, -dy]
            };
            [rotation[2], rotation[3]] = if source[0] < lens.center.x {
                [dy, dx]
            } else {
                [-dy, -dx]
            };
        }
        // The turned direction warps as the other one conjugated by a quarter turn, as the shader's
        // `astigmatism_turned`: the rotation becomes `zwxy` and the screen powers swap axes.
        let (rotation, axes) = if (lens.astigmatism_amount < 0.0) == turned_over(self.lens, front) {
            (rotation, [screen[1], screen[0]])
        } else {
            ([rotation[2], rotation[3], rotation[0], rotation[1]], screen)
        };
        let strength = axes.map(|axis| axis.abs().powf(1.0 / lens.astigmatism_gamma));
        [
            [rotation[1], rotation[0], strength[0]],
            [-rotation[2], rotation[3], strength[1]],
        ]
    }

    /// Returns the share of its distance by which the astigmatic warp of strength one moves a sample.
    fn warp_scale(&self) -> f32 {
        ASTIGMATISM_SCALE * self.lens.settings.astigmatism_amount.abs()
    }

    /// Returns the centre (x, y) of the catseye circle for a source at `screen`.
    fn catseye_centre(&self, screen: [f32; 2]) -> [f32; 2] {
        let (lens, coc) = (&self.lens.settings, self.coc);
        let mut inverse = if coc > 0.0 && self.effects.contains(NonUniformFlags::CATSEYE_INVERSE) {
            -1.0
        } else {
            1.0
        };
        if coc > 0.0 && self.effects.contains(NonUniformFlags::CATSEYE_KEEPS_SIDE) {
            inverse = -inverse;
        }
        let strength = (coc.abs() / EFFECT_FULL_COC).clamp(0.0, 1.0);
        let (width, height) = (
            lens.resolution.x as f32,
            lens.resolution.y as f32 * lens.pixel_aspect_normalizer,
        );
        let relative = self
            .effects
            .contains(NonUniformFlags::CATSEYE_SCREEN_RELATIVE);
        let division = [
            if relative && width > height {
                height / width
            } else {
                1.0
            },
            if relative && width < height {
                width / height
            } else {
                1.0
            },
        ];
        std::array::from_fn(|axis| {
            let exponent = division[axis] / lens.catseye_gamma;
            inverse * signed_pow(screen[axis] * strength, exponent) * lens.catseye_amount
        })
    }

    /// Returns the catseye opacity of a sample of `kernel` (the catseye part of `non_uniform_parts`).
    fn catseye(&self, centre: [f32; 2], kernel: [f32; 2]) -> f32 {
        let softness = self.lens.settings.catseye_softness;
        let mut length = 0.0;
        for axis in 0..2 {
            let aperture = kernel[axis] + centre[axis];
            length += aperture * aperture;
        }
        let mask = 1.0 - length * self.lens.settings.catseye_edge;
        let mask = if softness <= 0.0 {
            if mask > 0.0 { 1.0 } else { 0.0 }
        } else {
            (mask / (softness * 0.5)).clamp(0.0, 1.0)
        };
        1.0 + (mask - 1.0) * (self.catseye_share / CATSEYE_MASK_SHARE).min(1.0)
    }

    /// Returns the offset and the strength of the barndoors per axis for a source at `screen`.
    fn barndoors(&self, screen: [f32; 2]) -> [[f32; 2]; 2] {
        let lens = &self.lens.settings;
        let amount = lens.barndoors_amount * (self.coc.abs() / EFFECT_FULL_COC).clamp(0.0, 1.0);
        let sides = [
            if screen[0] < 0.0 {
                lens.barndoors_right
            } else {
                lens.barndoors_left
            },
            if screen[1] < 0.0 {
                lens.barndoors_top
            } else {
                lens.barndoors_bottom
            },
        ];
        std::array::from_fn(|axis| {
            let positive = if screen[axis] >= 0.0 { 1.0 } else { -1.0 };
            [
                (amount * sides[axis] * 0.02 - 0.5) * positive,
                signed_pow(screen[axis], 1.0 / lens.barndoors_gamma),
            ]
        })
    }

    /// Returns whether the `barndoors` leave open the sample of `kernel` (`barndoor_cut`).
    fn barndoors_open(&self, barndoors: [[f32; 2]; 2], kernel: [f32; 2]) -> bool {
        let mut inverse = if self.effects.contains(NonUniformFlags::BARNDOORS_INVERSE) {
            1.0
        } else {
            -1.0
        };
        if self.coc > 0.0 && self.effects.contains(NonUniformFlags::BARNDOORS_KEEPS_SIDE) {
            inverse = -inverse;
        }
        barndoors
            .into_iter()
            .zip(kernel)
            .all(|([offset, strength], kernel)| {
                1.0 - (inverse * kernel + offset) * strength > BARNDOOR_EDGE
            })
    }

    /// Returns the RGBA weights of `kernel` at the offset `distance` (x, y) from its source, with a one pixel feather
    /// (`aperture_sample` with a unit footprint), seen through its coma.
    fn sample(&self, kernel: &Kernel, distance: [f32; 2]) -> [f32; 4] {
        let round = [distance[0] * self.aspect[0], distance[1] * self.aspect[1]];
        let (round, brightness) = kernel.pupil(round);
        let Some(aperture) = &self.lens.aperture else {
            let [x, y] = [round[0] + kernel.shift[0], round[1] + kernel.shift[1]];
            let reach = (x * x + y * y).sqrt();
            let coverage = (kernel.support - reach + 0.5).clamp(0.0, 1.0);
            if coverage <= 0.0 {
                return [0.0; 4];
            }
            return [coverage * brightness * kernel.profile(reach / kernel.support); 4];
        };
        let (scale, lod) = kernel.image;
        let uv: [f32; 2] = std::array::from_fn(|axis| {
            let coordinate = -round[axis] * scale[axis] + self.texels[axis] * 0.5;
            (coordinate - if kernel.inverted { 1.0 } else { 0.0 }) / self.texels[axis]
        });
        let normalized = uv.map(|value| (value - 0.5) * 2.0);
        if normalized[0] * normalized[0] + normalized[1] * normalized[1] >= 1.0 {
            return [0.0; 4];
        }
        let profile = brightness
            * kernel
                .spherical
                .map_or(1.0, |_| kernel.profile(normalized[0].hypot(normalized[1])));
        aperture.sample(uv, lod).map(|weight| weight * profile)
    }

    /// Returns the per-channel coverage of the disc at the destination `pixel` (row, column), as `aperture_weight`
    /// shapes it before normalisation.
    pub(super) fn weights(&self, pixel: [f32; 2]) -> [f32; 4] {
        let distance = [self.source[1] - pixel[1], self.source[0] - pixel[0]];
        let corrected = [distance[0] * self.aspect[0], distance[1] * self.aspect[1]];
        let stretched;
        let place = if let Some(place) = &self.place {
            place
        } else {
            let real = self.lens.real_position(pixel);
            stretched = self.place([real[0] + corrected[0], real[1] + corrected[1]]);
            &stretched
        };
        let mut opacity = 1.0;
        let cuts = NonUniformFlags::BARNDOORS_ENABLED | NonUniformFlags::CATSEYE_ENABLED;
        if self.effects.intersects(cuts) {
            // The cuts lie in the pupil, as a disc of the CoC sees it.
            let kernel = self
                .pupil
                .pupil(corrected)
                .0
                .map(|value| value / self.coc * 2.0);
            if self.effects.contains(NonUniformFlags::BARNDOORS_ENABLED)
                && !self.barndoors_open(place.barndoors, kernel)
            {
                return [0.0; 4];
            }
            if self.effects.contains(NonUniformFlags::CATSEYE_ENABLED) {
                opacity = self.catseye(place.catseye, kernel);
            }
            if opacity <= 0.0 {
                return [0.0; 4];
            }
        }
        let sample = |kernel: &Kernel| {
            if !self.effects.contains(NonUniformFlags::ASTIGMATISM_ENABLED) {
                return self.sample(kernel, distance);
            }
            let warp = &place.warps[usize::from(kernel.radius > 0.0)];
            let [x, y] = [0, 1].map(|axis| {
                let [x, y, strength] = warp[axis];
                let turned = corrected[0] * x + corrected[1] * y;
                distance[axis] + turned * self.warp_scale() * strength
            });
            self.sample(kernel, [x, y])
        };
        let result = if self.uniform {
            sample(&self.kernels[0])
        } else {
            std::array::from_fn(|channel| sample(&self.kernels[channel])[channel])
        }
        .map(|weight| weight * opacity);
        let Some(pattern) = &self.shimmer else {
            return result;
        };
        if result.iter().all(|&weight| weight <= 0.0) {
            return result;
        }
        let real = self.lens.real_position(pixel);
        let glass = pattern.weight(real, distance);
        std::array::from_fn(|channel| result[channel] * glass[channel])
    }

    /// Returns the columns the disc can reach in the row `dy` below its source, as offsets from it and at most `reach`
    /// away. Outside them all weights are zero.
    pub(super) fn columns(&self, dy: i64, reach: i64) -> Range<i64> {
        let astigmatic = self.effects.contains(NonUniformFlags::ASTIGMATISM_ENABLED);
        let warps = match (astigmatic, self.place) {
            (true, None) => return -reach..reach + 1,
            (true, Some(place)) => place.warps,
            (false, _) => [[[0.0; 3]; 2]; 2],
        };
        let mut columns: Option<Range<i64>> = None;
        for kernel in &self.kernels {
            let [x, y] = warps[usize::from(kernel.radius > 0.0)]
                .map(|[x, y, strength]| [x, y].map(|factor| factor * strength * self.warp_scale()));
            // The disc is round at `along * dx + across`, up to the sign.
            let along = [(1.0 + x[0]) * self.aspect[0], y[0] * self.aspect[0]];
            let across = [x[1], 1.0 + y[1]].map(|value| value * self.aspect[1] * dy as f32);
            let square = along[0] * along[0] + along[1] * along[1];
            if square < MIN_COLUMN_SCALE {
                return -reach..reach + 1;
            }
            let margin = RIM + kernel.shift[0].hypot(kernel.shift[1]);
            // Coma stretches the feather and the shift by up to `1 + 6 k`.
            let radius = kernel.coma.map_or(kernel.support + margin, |coma| {
                kernel.support * coma::reach(coma.length()) + 2.0 * margin
            });
            let half = along[0] * across[0] + along[1] * across[1];
            let miss = across[0] * across[0] + across[1] * across[1] - radius * radius;
            let root = half * half - square * miss;
            if root < 0.0 {
                continue;
            }
            let (centre, width) = (-half / square, root.sqrt() / square);
            let start = ((centre - width).floor() as i64).clamp(-reach, reach + 1);
            let end = ((centre + width).ceil() as i64 + 1).clamp(start, reach + 1);
            columns = Some(columns.map_or(start..end, |columns| {
                columns.start.min(start)..columns.end.max(end)
            }));
        }
        columns.unwrap_or(0..0)
    }
}
