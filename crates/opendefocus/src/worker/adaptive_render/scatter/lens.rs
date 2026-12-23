//! Bokeh shape of scattered highlights with an aperture image or lens effects (catseye, barndoors, astigmatism, axial
//! and spherical aberration, shimmer and coma), ported from the gather's `non_uniform_parts`, `axial_radii` and
//! `aperture_sample` so that a scattered disc has the shape the gather gives the pixels around it.
use super::aperture::Aperture;
use crate::convolve_settings::{ConvolveSettings, GlobalFlags, NonUniformFlags};
use crate::{coma, shimmer};
use glam::Vec2;
use std::sync::Arc;

/// Share of a source's distance by which the astigmatic offset moves it per unit of amount (`ASTIGMATIC_WARP`).
pub(super) const ASTIGMATISM_SCALE: f32 = 0.8;
/// Smallest share of the radius that astigmatism leaves the disc along its squeezed axis, which bounds the reach.
const MIN_ASTIGMATIC_SQUEEZE: f32 = 0.25;

/// Returns how many times its radius a disc can reach under astigmatism of `amount` at the screen position `strength`,
/// zero at the lens centre and one at the frame edge.
pub(in super::super) fn astigmatic_stretch(amount: f32, strength: f32) -> f32 {
    1.0 / (1.0 - ASTIGMATISM_SCALE * amount.abs() * strength).max(MIN_ASTIGMATIC_SQUEEZE)
}

/// The lens of a frame, for the shapes of its scattered highlights.
pub(in crate::worker::adaptive_render) struct Lens {
    /// The gather's uniform for the full-size frame.
    pub(super) settings: ConvolveSettings,
    /// Shimmer pattern, `None` without shimmer.
    pub(super) shimmer: Option<Arc<shimmer::Pattern>>,
    /// Aperture image, `None` for a disc.
    pub(super) aperture: Option<Aperture>,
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

    /// Returns the factors (x, y) from pixel offsets to the round lens space (`pixel_aspect_scale`).
    pub(super) fn aspect(&self) -> [f32; 2] {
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
    pub(super) fn real_position(&self, [row, column]: [f32; 2]) -> [f32; 2] {
        [
            self.settings.full_region.x as f32 + column,
            self.settings.full_region.y as f32 + row,
        ]
    }

    /// Returns the screen position of frame position `real` (`lens_screen`).
    pub(super) fn screen(&self, real: [f32; 2]) -> [f32; 2] {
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
    pub(super) fn effects(&self) -> NonUniformFlags {
        if GlobalFlags::from_bits_truncate(self.settings.flags)
            .contains(GlobalFlags::USE_NON_UNIFORM)
        {
            NonUniformFlags::from_bits_truncate(self.settings.non_uniform_flags)
        } else {
            NonUniformFlags::empty()
        }
    }

    /// Returns the coma of the source at `source` (row, column) for a disc without fade.
    pub(super) fn coma(&self, source: [f32; 2]) -> Vec2 {
        let real = Vec2::from_array(self.real_position(source));
        self.settings.coma_vector(real)
    }

    /// Returns how many times the radius a disc of the source at `source` (row, column) can reach: coma draws it out,
    /// and astigmatism squeezes it along one axis, which stretches the other.
    pub(super) fn reach_scale(&self, source: [f32; 2]) -> f32 {
        let coma = coma::reach(self.coma(source).length());
        if !self
            .effects()
            .contains(NonUniformFlags::ASTIGMATISM_ENABLED)
        {
            return coma;
        }
        let screen = self.screen(self.real_position(source));
        let lens = &self.settings;
        let strength = screen[0]
            .abs()
            .max(screen[1].abs())
            .powf(1.0 / lens.astigmatism_gamma);
        astigmatic_stretch(lens.astigmatism_amount, strength) * coma
    }
}

#[cfg(test)]
/// Tests for the lens shapes of scattered discs.
mod tests {
    use super::super::shape::Shape;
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

    impl Lens {
        /// Returns the weights of the disc of signed `coc` of a source at `source` at `pixel` (both row, column).
        fn weights(&self, pixel: [f32; 2], source: [f32; 2], coc: f32) -> [f32; 4] {
            Shape::new(self, source, coc).weights(pixel)
        }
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

    /// Returns the largest weight that the disc of signed `coc` of a source at `source` (row, column) has outside the
    /// columns it is said to reach.
    fn largest_outside(lens: &Lens, source: [f32; 2], coc: f32) -> f32 {
        let shape = Shape::new(lens, source, coc);
        let reach = (coc.abs() * lens.reach_scale(source)).ceil() as i64 + 2;
        let mut largest = 0.0_f32;
        for dy in -reach..=reach {
            let columns = shape.columns(dy, reach);
            for dx in (-reach..=reach).filter(|dx| !columns.contains(dx)) {
                let weights = shape.weights([source[0] + dy as f32, source[1] + dx as f32]);
                largest = weights.into_iter().fold(largest, f32::max);
            }
        }
        largest
    }

    #[test]
    /// A disc has no weight outside the columns it is said to reach, which are far fewer than its square has.
    fn discs_stay_within_the_columns_they_reach() {
        let effects: [fn(&mut Settings); 5] = [
            |settings| settings.non_uniform.astigmatism.enable = true,
            |settings| {
                settings.non_uniform.astigmatism.enable = true;
                settings.non_uniform.astigmatism.amount = -2.0;
                settings.non_uniform.inverse_foreground = true;
                settings.non_uniform.axial_aberration.enable = true;
            },
            |settings| {
                settings.non_uniform.catseye.enable = true;
                settings.defocus.circle_of_confusion.pixel_aspect = 2.0;
            },
            |settings| {
                settings.non_uniform.astigmatism.enable = true;
                settings.defocus.circle_of_confusion.pixel_aspect = 0.5;
            },
            |settings| settings.non_uniform.spherical_aberration.enable = true,
        ];
        for (index, enable) in effects.into_iter().enumerate() {
            let lens = lens(enable);
            for source in [[100.0, 200.0], [12.0, 370.0], [190.0, 20.0]] {
                for coc in [COC, -COC, 0.4] {
                    let outside = largest_outside(&lens, source, coc);
                    assert!(outside <= 0.0, "{index} {source:?} {coc}: {outside}");
                }
            }
        }
        let lens = lens(|settings| settings.non_uniform.spherical_aberration.enable = true);
        let shape = Shape::new(&lens, [100.0, 200.0], COC);
        assert!(shape.columns(12, 14).count() < 16);
        assert!(shape.columns(14, 14).is_empty());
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
