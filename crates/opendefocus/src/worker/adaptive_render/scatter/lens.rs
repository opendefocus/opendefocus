//! Bokeh shape of scattered highlights with an aperture image or lens effects (catseye, barndoors, astigmatism, axial
//! and spherical aberration, and shimmer), ported from the gather's `non_uniform_parts`, `axial_radii` and `aperture_sample` so that a
//! scattered disc has the shape the gather gives the pixels around it.
use super::aperture::Aperture;
use crate::convolve_settings::{ConvolveSettings, GlobalFlags, NonUniformFlags};
use crate::{shimmer, spherical};
use std::sync::Arc;

/// Value of the barndoor edge function at which the cut lies (`BARNDOOR_EDGE`).
const BARNDOOR_EDGE: f32 = 1.0e-5;
/// Share of a source's distance by which the astigmatic offset moves it per unit of amount (`ASTIGMATIC_WARP`).
const ASTIGMATISM_SCALE: f32 = 0.8;
/// Smallest share of the radius that astigmatism leaves the disc along its squeezed axis, which bounds the reach.
const MIN_ASTIGMATIC_SQUEEZE: f32 = 0.25;

/// Returns how many times its radius a disc can reach under astigmatism of `amount` at the screen position `strength`,
/// zero at the lens centre and one at the frame edge.
pub(in super::super) fn astigmatic_stretch(amount: f32, strength: f32) -> f32 {
    1.0 / (1.0 - ASTIGMATISM_SCALE * amount.abs() * strength).max(MIN_ASTIGMATIC_SQUEEZE)
}
/// CoC in pixels from which catseye and barndoors reach their full amount (`0.2` in the gather).
const EFFECT_FULL_COC: f32 = 5.0;

/// The lens of a frame, for the shapes of its scattered highlights.
pub(in crate::worker::adaptive_render) struct Lens {
    /// The gather's uniform for the full-size frame.
    settings: ConvolveSettings,
    /// Shimmer pattern, `None` without shimmer.
    shimmer: Option<Arc<shimmer::Pattern>>,
    /// Aperture image, `None` for a disc.
    aperture: Option<Aperture>,
}

/// Returns `value` raised to `exponent` with its sign kept.
fn signed_pow(value: f32, exponent: f32) -> f32 {
    value.signum() * value.abs().powf(exponent)
}

impl Lens {
    /// Wraps the uniform of the full-size frame, whose filter resolution must be that of `aperture`, the aperture
    /// image or `None` for a disc. Returns `None` for a disc without lens effects, which is drawn plain.
    pub(in crate::worker::adaptive_render) fn new(
        settings: ConvolveSettings,
        aperture: Option<Aperture>,
    ) -> Option<Self> {
        let flags = GlobalFlags::from_bits_truncate(settings.flags);
        let effects = GlobalFlags::USE_NON_UNIFORM | GlobalFlags::AXIAL_ABERRATION_ENABLE;
        if aperture.is_none() && !flags.intersects(effects) {
            return None;
        }
        let mut lens = Self {
            settings,
            shimmer: None,
            aperture,
        };
        if lens.effects().contains(NonUniformFlags::SHIMMER_ENABLED) {
            lens.shimmer = Some(shimmer::Pattern::shared(settings.shimmer_softness));
        }
        Some(lens)
    }

    /// Returns the spherical aberration profile of a disc of signed `radius` at the share `u` of its radius, one
    /// without the effect (`spherical_weight`).
    fn spherical(&self, u: f32, radius: f32) -> f32 {
        if !self.effects().contains(NonUniformFlags::SPHERICAL_ENABLED) {
            return 1.0;
        }
        let lens = &self.settings;
        let k = spherical::coefficient(lens.spherical_amount, radius, lens.full_size_scale);
        spherical::profile(spherical::pixel_share(u, radius.abs().max(0.5)), k)
    }

    /// Returns the RGBA kernel of a disc of signed `radius` at the offset `distance` (x, y) from its source, with a
    /// one pixel feather (`aperture_sample` with a unit footprint).
    fn kernel(&self, radius: f32, distance: [f32; 2]) -> [f32; 4] {
        let lens = &self.settings;
        let aspect = self.aspect();
        let resolution = [
            lens.filter_resolution.x as f32,
            lens.filter_resolution.y as f32,
        ];
        let inverted = radius > 0.0
            && GlobalFlags::from_bits_truncate(lens.flags)
                .contains(GlobalFlags::INVERSE_FOREGROUND_BOKEH_SHAPE);
        let Some(aperture) = &self.aperture else {
            let support = radius.abs().max(0.5);
            let mut sample = [distance[0] * aspect[0], distance[1] * aspect[1]];
            if inverted && resolution[0] > 0.0 && resolution[1] > 0.0 {
                sample = [0, 1].map(|axis| sample[axis] + 2.0 * support / resolution[axis]);
            }
            let reach = sample[0].hypot(sample[1]);
            let coverage = (support - reach + 0.5).clamp(0.0, 1.0);
            return [coverage * self.spherical(reach / support, radius); 4];
        };
        let extent = [
            lens.filter_aspect_ratio.min(1.0),
            lens.filter_aspect_ratio_normalizer.min(1.0),
        ];
        let diameter = extent.map(|share| (radius.abs() * 2.0).max(1.0) * share);
        let uv: [f32; 2] = std::array::from_fn(|axis| {
            let coordinate = -(distance[axis] * aspect[axis]) * (resolution[axis] / diameter[axis])
                + resolution[axis] * 0.5;
            (coordinate - if inverted { 1.0 } else { 0.0 }) / resolution[axis]
        });
        let normalized = uv.map(|value| (value - 0.5) * 2.0);
        if normalized[0] * normalized[0] + normalized[1] * normalized[1] >= 1.0 {
            return [0.0; 4];
        }
        let max_scale = (diameter[0] / (resolution[0] * aspect[0]))
            .max(diameter[1] / (resolution[1] * aspect[1]));
        let profile = self.spherical(normalized[0].hypot(normalized[1]), radius);
        aperture
            .sample(uv, (1.0 / max_scale).log2().max(0.0))
            .map(|weight| weight * profile)
    }

    /// Returns the factors (x, y) from pixel offsets to the round lens space (`pixel_aspect_scale`).
    fn aspect(&self) -> [f32; 2] {
        let lens = &self.settings;
        [
            if lens.pixel_aspect > 1.0 {
                lens.pixel_aspect
            } else {
                1.0
            },
            if lens.pixel_aspect < 1.0 {
                lens.pixel_aspect_normalizer
            } else {
                1.0
            },
        ]
    }

    /// Returns the frame position (x, y) of `pixel`, given as (row, column) in the frame array.
    fn real_position(&self, [row, column]: [f32; 2]) -> [f32; 2] {
        [
            self.settings.full_region.x as f32 + column,
            self.settings.full_region.y as f32 + row,
        ]
    }

    /// Returns the screen position of frame position `real` (`lens_screen`).
    fn screen(&self, real: [f32; 2]) -> [f32; 2] {
        let lens = &self.settings;
        let normalizer = [
            if lens.center.x == 0.0 {
                lens.resolution.x as f32 * 0.5
            } else {
                lens.center.x
            },
            if lens.center.y == 0.0 {
                lens.resolution.y as f32 * 0.5
            } else {
                lens.center.y
            },
        ];
        let inverse_y =
            if GlobalFlags::from_bits_truncate(lens.flags).contains(GlobalFlags::INVERSE_Y) {
                -1.0
            } else {
                1.0
            };
        [
            (real[0] - lens.center.x) / normalizer[0] * inverse_y,
            (real[1] - lens.center.y) / normalizer[1] * inverse_y,
        ]
    }

    /// Returns the enabled non-uniform effects.
    fn effects(&self) -> NonUniformFlags {
        if GlobalFlags::from_bits_truncate(self.settings.flags)
            .contains(GlobalFlags::USE_NON_UNIFORM)
        {
            NonUniformFlags::from_bits_truncate(self.settings.non_uniform_flags)
        } else {
            NonUniformFlags::empty()
        }
    }

    /// Returns how many times the radius a disc of the source at `source` (row, column) can reach: astigmatism
    /// squeezes it along one axis, which stretches the other.
    pub(super) fn reach_scale(&self, source: [f32; 2]) -> f32 {
        if !self
            .effects()
            .contains(NonUniformFlags::ASTIGMATISM_ENABLED)
        {
            return 1.0;
        }
        let screen = self.screen(self.real_position(source));
        let lens = &self.settings;
        let strength = screen[0]
            .abs()
            .max(screen[1].abs())
            .powf(1.0 / lens.astigmatism_gamma);
        astigmatic_stretch(lens.astigmatism_amount, strength)
    }

    /// Returns whether the barndoors leave open the sample at `corrected` (aspect-corrected distance) from the
    /// destination, whose source lies at `screen` (`barndoor_cut`).
    fn barndoors_open(&self, screen: [f32; 2], kernel: [f32; 2], coc: f32) -> bool {
        let lens = &self.settings;
        let effects = self.effects();
        let amount = lens.barndoors_amount * (coc.abs() / EFFECT_FULL_COC).clamp(0.0, 1.0);
        let multiplier = [
            amount
                * if screen[0] < 0.0 {
                    lens.barndoors_right
                } else {
                    lens.barndoors_left
                }
                * 0.02,
            amount
                * if screen[1] < 0.0 {
                    lens.barndoors_top
                } else {
                    lens.barndoors_bottom
                }
                * 0.02,
        ];
        let mut inverse = if effects.contains(NonUniformFlags::BARNDOORS_INVERSE) {
            1.0
        } else {
            -1.0
        };
        if coc > 0.0 && effects.contains(NonUniformFlags::BARNDOORS_INVERSE_FOREGROUND) {
            inverse = -inverse;
        }
        (0..2).all(|axis| {
            let positive = if screen[axis] >= 0.0 { 1.0 } else { -1.0 };
            let offset = inverse * kernel[axis] + (multiplier[axis] - 0.5) * positive;
            1.0 - offset * signed_pow(screen[axis], 1.0 / lens.barndoors_gamma) > BARNDOOR_EDGE
        })
    }

    /// Returns the catseye opacity of a sample of `kernel` for a source at `screen` (the catseye part of
    /// `non_uniform_parts`).
    fn catseye(&self, screen: [f32; 2], kernel: [f32; 2], coc: f32) -> f32 {
        let lens = &self.settings;
        let effects = self.effects();
        let mut inverse = if coc > 0.0 && effects.contains(NonUniformFlags::CATSEYE_INVERSE) {
            -1.0
        } else {
            1.0
        };
        if coc > 0.0 && effects.contains(NonUniformFlags::CATSEYE_INVERSE_FOREGROUND) {
            inverse = -inverse;
        }
        let strength = (coc.abs() / EFFECT_FULL_COC).clamp(0.0, 1.0);
        let (width, height) = (
            lens.resolution.x as f32,
            lens.resolution.y as f32 * lens.pixel_aspect_normalizer,
        );
        let relative = effects.contains(NonUniformFlags::CATSEYE_SCREEN_RELATIVE);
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
        let mut length = 0.0;
        for axis in 0..2 {
            let exponent = division[axis] / lens.catseye_gamma;
            let centre = signed_pow(screen[axis] * strength, exponent);
            let aperture = kernel[axis] + inverse * centre * lens.catseye_amount;
            length += aperture * aperture;
        }
        let mask = 1.0 - length * 0.25;
        if lens.catseye_softness <= 0.0 {
            if mask > 0.0 { 1.0 } else { 0.0 }
        } else {
            (mask / (lens.catseye_softness * 0.5)).clamp(0.0, 1.0)
        }
    }

    /// Returns the astigmatic offset (x, y) of a sample at `corrected` (aspect-corrected distance) of the source at pixel
    /// position `source` and screen position `screen`, rotated by the source's direction to the lens centre (the
    /// shader's `astigmatic_offset`). A source in `front` of the focus takes the other direction than one behind it
    /// when the foreground is inverted.
    fn astigmatism(
        &self,
        source: [f32; 2],
        screen: [f32; 2],
        corrected: [f32; 2],
        front: bool,
    ) -> [f32; 2] {
        let lens = &self.settings;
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
        let inverted = front
            && GlobalFlags::from_bits_truncate(lens.flags)
                .contains(GlobalFlags::INVERSE_FOREGROUND_BOKEH_SHAPE);
        let (rotation, axes) = if (lens.astigmatism_amount < 0.0) == inverted {
            (rotation, [screen[1], screen[0]])
        } else {
            ([rotation[2], rotation[3], rotation[0], rotation[1]], screen)
        };
        let scale = ASTIGMATISM_SCALE * lens.astigmatism_amount.abs();
        let gamma = 1.0 / lens.astigmatism_gamma;
        [
            (corrected[0] * rotation[1] + corrected[1] * rotation[0])
                * scale
                * axes[0].abs().powf(gamma),
            (-corrected[0] * rotation[2] + corrected[1] * rotation[3])
                * scale
                * axes[1].abs().powf(gamma),
        ]
    }

    /// Returns the per-channel coverage of the disc of signed `coc` of a source at `source` (row, column) at
    /// destination `pixel` (row, column), as `aperture_weight` shapes it before normalisation, with a one pixel
    /// feather.
    pub(super) fn weights(&self, pixel: [f32; 2], source: [f32; 2], coc: f32) -> [f32; 4] {
        let aspect = self.aspect();
        let real = self.real_position(pixel);
        let distance = [source[1] - pixel[1], source[0] - pixel[0]];
        let corrected = [distance[0] * aspect[0], distance[1] * aspect[1]];
        let screen = self.screen([real[0] + corrected[0], real[1] + corrected[1]]);
        let kernel = corrected.map(|value| value / coc * 2.0);
        let effects = self.effects();
        let mut opacity = 1.0;
        if effects.contains(NonUniformFlags::BARNDOORS_ENABLED)
            && !self.barndoors_open(screen, kernel, coc)
        {
            return [0.0; 4];
        }
        if effects.contains(NonUniformFlags::CATSEYE_ENABLED) {
            opacity *= self.catseye(screen, kernel, coc);
        }
        if opacity <= 0.0 {
            return [0.0; 4];
        }
        let glass = self.shimmer.as_ref().map_or([1.0; 4], |pattern| {
            pattern.weight(&self.settings, real, distance, coc)
        });
        let astigmatic = effects.contains(NonUniformFlags::ASTIGMATISM_ENABLED);
        let source_position = [real[0] + corrected[0], real[1] + corrected[1]];
        let radii = self.settings.axial_radii(coc);
        let mut result = [0.0; 4];
        let mut previous: Option<(f32, [f32; 4])> = None;
        for (channel, radius) in radii.into_iter().enumerate() {
            let kernel = match previous {
                Some((last, kernel)) if last.to_bits() == radius.to_bits() => kernel,
                _ => {
                    let offset = if astigmatic {
                        self.astigmatism(source_position, screen, corrected, radius > 0.0)
                    } else {
                        [0.0; 2]
                    };
                    self.kernel(radius, [distance[0] + offset[0], distance[1] + offset[1]])
                }
            };
            previous = Some((radius, kernel));
            result[channel] = kernel[channel] * opacity * glass[channel];
        }
        result
    }
}

#[cfg(test)]
/// Tests for the lens shapes of scattered discs.
mod tests {
    use super::*;
    use crate::datamodel::{
        IVector4, Settings, UVector2, Vector2, render::RenderSpecs, settings_to_convolve_settings,
    };
    use glam::UVec2;

    /// Frame size of the tests (width, height).
    const FRAME: [u32; 2] = [400, 200];
    /// Signed CoC of the test discs: a background disc of radius 12.
    const COC: f32 = -12.0;

    /// Returns the lens of a frame of [`FRAME`] centred on the frame, after `enable` switched effects on.
    fn lens(enable: impl FnOnce(&mut Settings)) -> Lens {
        let mut settings = Settings::default();
        settings.render.resolution = UVector2 {
            x: FRAME[0],
            y: FRAME[1],
        };
        settings.render.center = Vector2 {
            x: FRAME[0] as f32 * 0.5,
            y: FRAME[1] as f32 * 0.5,
        };
        enable(&mut settings);
        let full = IVector4 {
            x: 0,
            y: 0,
            z: FRAME[0] as i32,
            w: FRAME[1] as i32,
        };
        let specs = RenderSpecs {
            full_region: full,
            render_region: full,
        };
        Lens::new(
            settings_to_convolve_settings(&settings, &specs, UVec2::ZERO, 0),
            None,
        )
        .expect("an effect is on")
    }

    /// Returns the summed weights per channel of the disc of a source at `source` (row, column).
    fn area(lens: &Lens, source: [f32; 2]) -> [f32; 4] {
        let reach = (COC.abs() * lens.reach_scale(source)).ceil() + 2.0;
        let mut total = [0.0; 4];
        for dy in -reach as i32..=reach as i32 {
            for dx in -reach as i32..=reach as i32 {
                let pixel = [source[0] + dy as f32, source[1] + dx as f32];
                for (sum, weight) in total.iter_mut().zip(lens.weights(pixel, source, COC)) {
                    *sum += weight;
                }
            }
        }
        total
    }

    #[test]
    /// Catseye leaves a disc at the lens centre whole but for its soft rim, and cuts one near the frame corner.
    fn catseye_cuts_discs_away_from_the_centre() {
        let lens = lens(|settings| settings.non_uniform.catseye.enable = true);
        let whole = std::f32::consts::PI * COC * COC;
        let centre = area(&lens, [100.0, 200.0])[3];
        let corner = area(&lens, [10.0, 10.0])[3];
        assert!(
            (centre - whole).abs() < 0.1 * whole,
            "centre {centre} disc {whole}"
        );
        assert!(corner < 0.9 * centre, "corner {corner} centre {centre}");
    }

    #[test]
    /// Astigmatism reaches beyond the radius near the corner only, and axial aberration shrinks the disc of a
    /// colour channel but keeps the alpha disc.
    fn astigmatism_and_axial_aberration_reshape_the_disc() {
        let astigmatic = lens(|settings| settings.non_uniform.astigmatism.enable = true);
        assert!((astigmatic.reach_scale([100.0, 200.0]) - 1.0).abs() < 1.0e-6);
        assert!(astigmatic.reach_scale([10.0, 10.0]) > 1.0);
        let axial = lens(|settings| settings.non_uniform.axial_aberration.enable = true);
        let [red, green, blue, alpha] = area(&axial, [100.0, 200.0]);
        let whole = std::f32::consts::PI * COC * COC;
        assert!(
            (alpha - whole).abs() < 0.03 * whole,
            "alpha {alpha} disc {whole}"
        );
        assert!(
            red.min(green).min(blue) < 0.95 * alpha,
            "{red} {green} {blue} {alpha}"
        );
    }

    #[test]
    /// Spherical aberration reshapes the disc: a bright rim behind the focus plane, a bright core in front of it. The
    /// splat normalises each disc by its own total, so only the shape matters here.
    fn spherical_aberration_reshapes_the_disc() {
        let lens = lens(|settings| {
            settings.non_uniform.spherical_aberration.enable = true;
            settings.non_uniform.spherical_aberration.amount = 1.0;
        });
        let source = [100.0, 200.0];
        let at =
            |coc: f32, along: f32| lens.weights([source[0], source[1] + along], source, coc)[3];
        assert!(
            at(COC, 10.5) > 2.0 * at(COC, 0.0),
            "rim behind the focus plane"
        );
        assert!(
            at(-COC, 0.0) > 1.3 * at(-COC, 10.5),
            "core in front of the focus plane"
        );
    }

    #[test]
    /// With the inverted foreground a disc in front of the focus is stretched along the other axis than one behind it,
    /// and axial aberration turns a channel that it moves to the other side. Without it both sides stretch alike.
    fn astigmatism_turns_in_front_of_the_focus() {
        let source = [150.0, 330.0];
        let tilted = |inverse: bool, amount: f32| {
            lens(move |settings| {
                settings.non_uniform.astigmatism.enable = true;
                settings.non_uniform.astigmatism.amount = amount;
                settings.non_uniform.inverse_foreground = inverse;
            })
        };
        for amount in [1.0, -1.0] {
            let [behind, front] = [COC, -COC].map(|coc| slant(&tilted(true, amount), source, coc));
            let [behind_off, front_off] =
                [COC, -COC].map(|coc| slant(&tilted(false, amount), source, coc));
            assert!(behind[3] * front[3] < 0.0, "{amount}: {behind:?} {front:?}");
            assert!(
                behind_off[3] * front_off[3] > 0.0,
                "{amount}: inverse foreground off"
            );
            assert!(
                (behind[3] - behind_off[3]).abs() < 1e-3,
                "{amount}: background"
            );
        }
        let split = lens(|settings| {
            settings.non_uniform.astigmatism.enable = true;
            settings.non_uniform.axial_aberration.enable = true;
            settings.non_uniform.axial_aberration.amount = 8.0;
        });
        let [red, _, _, alpha] = slant(&split, source, COC);
        assert!(red * alpha < 0.0, "red beyond the focus: {red} {alpha}");
    }

    /// Returns the covariance of row and column offsets per channel of the disc of signed `coc` of a source at `source`
    /// (row, column), over its weight: its sign tells along which diagonal the disc is stretched.
    fn slant(lens: &Lens, source: [f32; 2], coc: f32) -> [f32; 4] {
        let reach = (coc.abs() * lens.reach_scale(source)).ceil() as i32 + 2;
        let (mut moment, mut total) = ([0.0; 4], [0.0_f32; 4]);
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (dy, dx) = (dy as f32, dx as f32);
                let weights = lens.weights([source[0] + dy, source[1] + dx], source, coc);
                for channel in 0..4 {
                    moment[channel] += weights[channel] * dy * dx;
                    total[channel] += weights[channel];
                }
            }
        }
        std::array::from_fn(|channel| moment[channel] / total[channel])
    }

    /// Returns the alpha widths (along the row, along the column) of the disc of a source at `source` (row, column).
    fn widths(lens: &Lens, source: [f32; 2]) -> [f32; 2] {
        let reach = (COC.abs() * lens.reach_scale(source)).ceil() as i32 + 2;
        [[0.0, 1.0], [1.0, 0.0]].map(|[row, column]| {
            (-reach..=reach)
                .map(|step| {
                    let pixel = [
                        source[0] + row * step as f32,
                        source[1] + column * step as f32,
                    ];
                    lens.weights(pixel, source, COC)[3]
                })
                .sum()
        })
    }

    #[test]
    /// The discs of two sources mirrored across the lens centre's row are mirror images, also where they cross that
    /// row: the warp turns with the source's direction, and one taken from the destination flipped there (#293).
    fn astigmatic_discs_mirror_across_the_centre_row() {
        let centre = [FRAME[1] as f32 * 0.5, FRAME[0] as f32 * 0.5];
        for amount in [2.0, -2.0] {
            let lens = lens(|settings| {
                settings.non_uniform.astigmatism.enable = true;
                settings.non_uniform.astigmatism.amount = amount;
            });
            for [row, column] in [[2.0, 30.0], [1.0, -1.0], [6.0, 0.0]] {
                let above = [centre[0] - row, centre[1] + column];
                let below = [centre[0] + row, centre[1] + column];
                for dy in -14..=14 {
                    for dx in -14..=14 {
                        let (dy, dx) = (dy as f32, dx as f32);
                        let up = lens.weights([above[0] + dy, above[1] + dx], above, COC)[3];
                        let down = lens.weights([below[0] - dy, below[1] + dx], below, COC)[3];
                        assert!(
                            (up - down).abs() < 1e-4,
                            "amount {amount} source {row} {column} offset {dy} {dx}: {up} {down}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    /// A negative astigmatism squeezes the disc along the other axis by as much as the positive one, and keeps its
    /// area: it does not stretch it past the CoC.
    fn negative_astigmatism_squeezes_the_other_axis() {
        let astigmatic = |amount: f32| {
            lens(move |settings| {
                settings.non_uniform.astigmatism.enable = true;
                settings.non_uniform.astigmatism.amount = amount;
            })
        };
        let (positive, negative) = (astigmatic(1.0), astigmatic(-1.0));
        // The source on the lens centre's row has an axis-aligned ellipse, whose widths swap.
        for (source, centre_row) in [([100.0, 30.0], true), ([30.0, 60.0], false)] {
            let [along, across] = widths(&positive, source);
            let [turned_along, turned_across] = widths(&negative, source);
            let (area, turned_area) = (area(&positive, source)[3], area(&negative, source)[3]);
            assert!(
                (turned_area - area).abs() < 0.03 * area,
                "{turned_area} {area}"
            );
            assert!(turned_along.max(turned_across) <= 2.0 * COC.abs() + 1.0);
            if centre_row {
                assert!(across < 0.9 * along, "{along} {across}");
                assert!(
                    (turned_along - across).abs() < 1.0,
                    "{turned_along} {across}"
                );
                assert!(
                    (turned_across - along).abs() < 1.0,
                    "{turned_across} {along}"
                );
            }
        }
    }
}
