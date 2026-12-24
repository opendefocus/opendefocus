//! Converts the colours of the Source from the encoding of the host's timeline to the linear light that the renderer
//! blurs, and the result back. Only the curve changes, not the primaries.

use super::{Array3, Axis, Failure, Outcome};
use core::f32::consts::LN_2;

/// Largest linear value a curve decodes to, that of a half float. The log curves grow so fast beyond their range that
/// a stray encoded value would otherwise overflow the blur.
const LARGEST_LIGHT: f32 = 65504.0;

/// The curve that the colours of the Source are encoded with, in the order of the `inputEncoding` choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InputEncoding {
    /// Scene-linear light, which needs no conversion.
    Linear,
    /// Blackmagic Design, "DaVinci Resolve 17 Wide Gamut Intermediate", August 2021.
    DaVinciIntermediate,
    /// ARRI, "ALEXA Log C Curve: Usage in VFX", exposure values at EI 800.
    LogC3,
    /// ARRI, "ARRI `LogC4` Logarithmic Color Space Specification", January 2025.
    LogC4,
    /// Sony, "Technical Summary for S-Gamut3.Cine/S-Log3 and S-Gamut3/S-Log3".
    SLog3,
    /// RED, "White Paper on `REDWideGamutRGB` and `Log3G10`", with the linear part below -0.01.
    Log3G10,
    /// IEC 61966-2-1.
    Srgb,
    /// The 2.4 gamma of a Rec.709 display, ITU-R BT.1886 with a black level of zero.
    Rec709,
}

/// Parameters of DaVinci Intermediate, named as in its specification.
mod davinci {
    /// `DI_A`: offset of the light.
    pub(super) const A: f32 = 0.0075;
    /// `DI_B`: offset of the logarithm.
    pub(super) const B: f32 = 7.0;
    /// `DI_C`: scale of the logarithm.
    pub(super) const C: f32 = 0.073_292_48;
    /// `DI_M`: slope of the linear part.
    pub(super) const M: f32 = 10.444_269;
    /// `DI_LIN_CUT`: light at which the linear part ends.
    pub(super) const LINEAR_CUT: f32 = 0.002_624_09;
    /// `DI_LOG_CUT`: encoded value at which the linear part ends.
    pub(super) const LOG_CUT: f32 = 0.027_406_68;
}

/// Parameters of `LogC3` for exposure values at EI 800, named as in its specification.
mod logc3 {
    /// Light at which the linear part ends.
    pub(super) const CUT: f32 = 0.010_591;
    /// Scale of the light.
    pub(super) const A: f32 = 5.555_556;
    /// Offset of the light.
    pub(super) const B: f32 = 0.052_272;
    /// Scale of the logarithm.
    pub(super) const C: f32 = 0.247_190;
    /// Offset of the logarithm.
    pub(super) const D: f32 = 0.385_537;
    /// Slope of the linear part.
    pub(super) const E: f32 = 5.367_655;
    /// Encoded black.
    pub(super) const F: f32 = 0.092_809;
}

/// Parameters of `LogC4`, named as in its specification.
mod logc4 {
    /// Scale of the light.
    pub(super) const A: f32 = (262_144.0 - 16.0) / 117.45;
    /// Scale of the logarithm.
    pub(super) const B: f32 = (1023.0 - 95.0) / 1023.0;
    /// Encoded black.
    pub(super) const C: f32 = 95.0 / 1023.0;

    /// Returns the light `t` below which the curve is linear, and the inverse slope `s` of that part.
    pub(super) fn linear_part() -> (f32, f32) {
        let power = (6.0 - 14.0 * C / B).exp2();
        ((power - 64.0) / A, 14.0 * super::LN_2 * power / (A * B))
    }
}

/// Parameters of S-Log3 in 10-bit code values, as its formula gives them.
mod slog3 {
    /// Light at which the linear part ends.
    pub(super) const CUT: f32 = 0.011_25;
    /// Encoded value of [`CUT`].
    pub(super) const LOG_CUT: f32 = 171.210_3;
    /// Encoded black.
    pub(super) const BLACK: f32 = 95.0;
    /// Encoded 18 % grey.
    pub(super) const GREY: f32 = 420.0;
    /// Code values per factor of ten in light.
    pub(super) const DECADE: f32 = 261.5;
}

/// Parameters of `Log3G10`, named as in its specification.
mod log3g10 {
    /// Scale of the logarithm.
    pub(super) const A: f32 = 0.224_282;
    /// Scale of the light.
    pub(super) const B: f32 = 155.975_33;
    /// Offset of the light.
    pub(super) const C: f32 = 0.01;
    /// Slope of the linear part.
    pub(super) const G: f32 = 15.1927;
}

/// Light at which the linear part of sRGB ends.
const SRGB_CUT: f32 = 0.003_130_8;
/// Slope of the linear part of sRGB.
const SRGB_SLOPE: f32 = 12.92;

impl InputEncoding {
    /// Returns the encoding at `index` of the `inputEncoding` choice.
    ///
    /// # Errors
    ///
    /// Fails when the choice has no such option.
    pub(super) fn from_index(index: i32) -> Outcome<Self> {
        Ok(match index {
            0 => Self::Linear,
            1 => Self::DaVinciIntermediate,
            2 => Self::LogC3,
            3 => Self::LogC4,
            4 => Self::SLog3,
            5 => Self::Log3G10,
            6 => Self::Srgb,
            7 => Self::Rec709,
            _ => return Err(Failure::Message(format!("unknown input encoding {index}"))),
        })
    }

    /// Returns the light that the encoded `value` stands for, at most [`LARGEST_LIGHT`]. The display curves mirror
    /// negative values, as their formulas have none.
    fn decode(self, value: f32) -> f32 {
        let light = match self {
            Self::Linear => return value,
            Self::DaVinciIntermediate if value > davinci::LOG_CUT => {
                (value / davinci::C - davinci::B).exp2() - davinci::A
            }
            Self::DaVinciIntermediate => value / davinci::M,
            Self::LogC3 if value > logc3::E * logc3::CUT + logc3::F => {
                (10.0_f32.powf((value - logc3::D) / logc3::C) - logc3::B) / logc3::A
            }
            Self::LogC3 => (value - logc3::F) / logc3::E,
            Self::LogC4 if value >= 0.0 => {
                ((14.0 * (value - logc4::C) / logc4::B + 6.0).exp2() - 64.0) / logc4::A
            }
            Self::LogC4 => {
                let (start, inverse_slope) = logc4::linear_part();
                value * inverse_slope + start
            }
            Self::SLog3 => {
                let code = value * 1023.0;
                if code >= slog3::LOG_CUT {
                    10.0_f32.powf((code - slog3::GREY) / slog3::DECADE) * 0.19 - 0.01
                } else {
                    (code - slog3::BLACK) * slog3::CUT / (slog3::LOG_CUT - slog3::BLACK)
                }
            }
            Self::Log3G10 if value >= 0.0 => {
                (10.0_f32.powf(value / log3g10::A) - 1.0) / log3g10::B - log3g10::C
            }
            Self::Log3G10 => value / log3g10::G - log3g10::C,
            Self::Srgb if value.abs() <= SRGB_SLOPE * SRGB_CUT => value / SRGB_SLOPE,
            Self::Srgb => ((value.abs() + 0.055) / 1.055).powf(2.4).copysign(value),
            Self::Rec709 => value.abs().powf(2.4).copysign(value),
        };
        light.clamp(-LARGEST_LIGHT, LARGEST_LIGHT)
    }

    /// Returns the encoded value of `light`, the inverse of [`Self::decode`].
    fn encode(self, light: f32) -> f32 {
        match self {
            Self::Linear => light,
            Self::DaVinciIntermediate if light > davinci::LINEAR_CUT => {
                ((light + davinci::A).log2() + davinci::B) * davinci::C
            }
            Self::DaVinciIntermediate => light * davinci::M,
            Self::LogC3 if light > logc3::CUT => {
                logc3::C * (logc3::A * light + logc3::B).log10() + logc3::D
            }
            Self::LogC3 => logc3::E * light + logc3::F,
            Self::LogC4 => {
                let (start, inverse_slope) = logc4::linear_part();
                if light >= start {
                    ((logc4::A * light + 64.0).log2() - 6.0) / 14.0 * logc4::B + logc4::C
                } else {
                    (light - start) / inverse_slope
                }
            }
            Self::SLog3 => {
                let code = if light >= slog3::CUT {
                    slog3::GREY + ((light + 0.01) / 0.19).log10() * slog3::DECADE
                } else {
                    light * (slog3::LOG_CUT - slog3::BLACK) / slog3::CUT + slog3::BLACK
                };
                code / 1023.0
            }
            Self::Log3G10 if light >= -log3g10::C => {
                log3g10::A * ((light + log3g10::C) * log3g10::B + 1.0).log10()
            }
            Self::Log3G10 => (light + log3g10::C) * log3g10::G,
            Self::Srgb if light.abs() <= SRGB_CUT => light * SRGB_SLOPE,
            Self::Srgb => (1.055 * light.abs().powf(1.0 / 2.4) - 0.055).copysign(light),
            Self::Rec709 => light.abs().powf(1.0 / 2.4).copysign(light),
        }
    }

    /// Turns the encoded RGBA `values` into premultiplied light. They are premultiplied, unless `unpremultiplied`.
    pub(super) fn decode_image(self, values: &mut Array3<f32>, unpremultiplied: bool) {
        if unpremultiplied {
            convert(values, |value, alpha| self.decode(value) * alpha);
        } else {
            self.convert_premultiplied(values, Self::decode);
        }
    }

    /// Encodes the premultiplied light in the RGBA `values`. They stay premultiplied.
    pub(super) fn encode_image(self, values: &mut Array3<f32>) {
        self.convert_premultiplied(values, Self::encode);
    }

    /// Applies `curve` to the colours of the premultiplied RGBA `values` as they were before the multiplication. A
    /// pixel without alpha has no such colour and stays as it is.
    fn convert_premultiplied(self, values: &mut Array3<f32>, curve: fn(Self, f32) -> f32) {
        if self == Self::Linear {
            return;
        }
        convert(values, |value, alpha| {
            if alpha > 0.0 {
                curve(self, value / alpha) * alpha
            } else {
                value
            }
        });
    }
}

/// Replaces every colour of the RGBA `values` by `curve` of the colour and its alpha, on all processor cores.
fn convert(values: &mut Array3<f32>, curve: impl Fn(f32, f32) -> f32 + Sync) {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let band = values.dim().0.div_ceil(threads).max(1);
    let curve = &curve;
    std::thread::scope(|scope| {
        for mut rows in values.axis_chunks_iter_mut(Axis(0), band) {
            scope.spawn(move || {
                for mut pixel in rows.lanes_mut(Axis(2)) {
                    let alpha = pixel[3];
                    for channel in 0..3 {
                        pixel[channel] = curve(pixel[channel], alpha);
                    }
                }
            });
        }
    });
}

#[cfg(test)]
/// Tests of the curves and of the conversion of images.
mod tests;
