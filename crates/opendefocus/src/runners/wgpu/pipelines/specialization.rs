//! Lens flags that select a specialized gather pipeline.
use crate::convolve_settings::{ConvolveSettings, GlobalFlags, NonUniformFlags};

/// Global flags that switch a whole lens feature; `SPECIALIZED_LENS_BITS` in the gather shader.
const LENS_BITS: GlobalFlags = GlobalFlags::SIMPLE_DISC
    .union(GlobalFlags::USE_NON_UNIFORM)
    .union(GlobalFlags::AXIAL_ABERRATION_ENABLE)
    // Turns the astigmatism in front of the focus; read from the uniform, it cost 6% of an Accurate frame with
    // astigmatism, and 11% when it is off.
    .union(GlobalFlags::INVERSE_FOREGROUND_BOKEH_SHAPE)
    .union(GlobalFlags::MONOCHROME_APERTURE);
/// Non-uniform flags that switch a whole effect; `SPECIALIZED_NON_UNIFORM_BITS` in the gather shader.
const NON_UNIFORM_BITS: NonUniformFlags = NonUniformFlags::CATSEYE_ENABLED
    .union(NonUniformFlags::ASTIGMATISM_ENABLED)
    .union(NonUniformFlags::BARNDOORS_ENABLED)
    .union(NonUniformFlags::SPHERICAL_ENABLED)
    .union(NonUniformFlags::SHIMMER_ENABLED)
    .union(NonUniformFlags::COMA_ENABLED)
    .union(NonUniformFlags::DIRT_ENABLED)
    .union(NonUniformFlags::POWERS)
    // The sign of the astigmatism swaps the screen axes of every warped sample; read from the uniform, that select cost
    // 6% of an Accurate frame with astigmatism on Metal.
    .union(NonUniformFlags::ASTIGMATISM_TURNED)
    // Read from the uniform, the range of the catseye cost 28% of an Accurate frame with a catseye that has none.
    .union(NonUniformFlags::CATSEYE_VARIES);

/// Lens flags compiled into a sampled or exact gather pipeline as constants. The gather shader serves every aperture and lens
/// effect; with the feature switches known at pipeline creation the driver removes the paths of the features that are
/// off. Only those switches are specialized, so options within a feature do not compile another pipeline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(in crate::runners::wgpu) struct LensSpecialization {
    /// Feature switches of `ConvolveSettings::flags`.
    pub(super) flags: u32,
    /// Feature switches of `ConvolveSettings::non_uniform_flags`.
    pub(super) non_uniform_flags: u32,
    /// Whether the near map eclipses far sources.
    pub(in crate::runners::wgpu) eclipsed: bool,
    /// Whether that map holds the picture layers in front rather than the frame's own foreground.
    pub(in crate::runners::wgpu) layered: bool,
}

/// Returns whether the blurred foreground or a picture layer in front cuts into the bokeh of the background.
pub(in crate::runners::wgpu) fn eclipses_bokeh(lens: &ConvolveSettings) -> bool {
    GlobalFlags::from_bits_retain(lens.flags)
        .intersects(GlobalFlags::ECLIPSED_BOKEH | GlobalFlags::LAYERED)
}

/// Returns whether picture layers in front cut into the bokeh.
pub(in crate::runners::wgpu) fn is_layered(lens: &ConvolveSettings) -> bool {
    GlobalFlags::from_bits_retain(lens.flags).contains(GlobalFlags::LAYERED)
}

impl LensSpecialization {
    /// Returns the specialization for the lens uniform the gather binds.
    pub(in crate::runners::wgpu) fn of(lens: &ConvolveSettings) -> Self {
        Self {
            flags: lens.flags & LENS_BITS.bits(),
            non_uniform_flags: lens.non_uniform_flags & NON_UNIFORM_BITS.bits(),
            eclipsed: eclipses_bokeh(lens),
            layered: is_layered(lens),
        }
    }
}

#[cfg(test)]
/// Tests for the specialization key.
mod tests {
    use super::*;

    #[test]
    /// Verifies the key keeps the feature switches, with the bit values the shader masks, and drops the options.
    fn key_keeps_only_feature_switches() {
        assert_eq!(LENS_BITS.bits(), 0x13a);
        assert_eq!(NON_UNIFORM_BITS.bits(), 0x7f31);
        let lens = ConvolveSettings {
            flags: (GlobalFlags::SIMPLE_DISC | GlobalFlags::INVERSE_Y).bits(),
            non_uniform_flags: (NonUniformFlags::CATSEYE_ENABLED
                | NonUniformFlags::CATSEYE_INVERSE)
                .bits(),
            ..Default::default()
        };
        assert_eq!(
            LensSpecialization::of(&lens),
            LensSpecialization {
                flags: GlobalFlags::SIMPLE_DISC.bits(),
                non_uniform_flags: NonUniformFlags::CATSEYE_ENABLED.bits(),
                eclipsed: false,
                layered: false,
            }
        );
    }
}
