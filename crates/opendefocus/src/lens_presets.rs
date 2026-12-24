//! Ready-made lens looks, as values of the existing bokeh and lens effect settings.

use crate::datamodel::bokeh_creator::{self, FilterType};
use crate::datamodel::{Settings, non_uniform, render::FilterMode};

/// A lens look to start from.
#[derive(Clone, Copy, Debug)]
pub struct LensPreset {
    /// Name shown in a list.
    pub name: &'static str,
    /// Sets what differs from a lens without any effect.
    look: fn(&mut Settings),
}

/// The presets, in the order a list shows them. New ones go last, so that saved projects keep their choice.
pub const LENS_PRESETS: &[LensPreset] = &[
    LensPreset {
        name: "Clean",
        look: |_| {},
    },
    LensPreset {
        name: "Anamorphic",
        look: anamorphic,
    },
    LensPreset {
        name: "Golden age",
        look: golden_age,
    },
    LensPreset {
        name: "Seventies",
        look: seventies,
    },
    LensPreset {
        name: "Dreamy",
        look: dreamy,
    },
    LensPreset {
        name: "Swirl",
        look: swirl,
    },
    LensPreset {
        name: "Soap bubble",
        look: soap_bubble,
    },
    LensPreset {
        name: "Creamy",
        look: creamy,
    },
    LensPreset {
        name: "Rain",
        look: rain,
    },
];

impl LensPreset {
    /// Sets everything on the Bokeh, Non-uniform and Post tabs of `settings` to this look, whatever it was. What the
    /// look does not use goes back to its default.
    ///
    /// Everything else keeps its value: size, focus with its tilt, camera with its iris, eclipsed bokeh, lens dirt,
    /// highlight boost, quality, the use of a map of the water drops, and the frame of the water drops and of the wet lens,
    /// which the host's time decides.
    pub fn apply(&self, settings: &mut Settings) {
        let defaults = Settings::default();
        settings.bokeh = defaults.bokeh;
        settings.render.filter.set_mode(FilterMode::Simple);
        settings.non_uniform = non_uniform::Settings {
            focus_tilt: settings.non_uniform.focus_tilt,
            eclipsed_bokeh: settings.non_uniform.eclipsed_bokeh,
            lens_dirt: settings.non_uniform.lens_dirt,
            ..defaults.non_uniform
        };
        let (drops_frame, drops_map, wet_frame) = (
            settings.post.water_drops.frame,
            settings.post.water_drops.map,
            settings.post.wet_lens.frame,
        );
        settings.post = defaults.post;
        settings.post.water_drops.frame = drops_frame;
        settings.post.water_drops.map = drops_map;
        settings.post.wet_lens.frame = wet_frame;
        (self.look)(settings);
    }

    /// Returns whether `settings` have this look.
    #[must_use]
    pub fn matches(&self, settings: &Settings) -> bool {
        let mut applied = settings.clone();
        self.apply(&mut applied);
        applied == *settings
    }
}

/// Turns on the generated bokeh with this shape of the aperture, and returns its settings.
fn generated_bokeh(settings: &mut Settings, shape: FilterType) -> &mut bokeh_creator::Settings {
    settings.render.filter.set_mode(FilterMode::BokehCreator);
    settings.bokeh.set_filter_type(shape);
    &mut settings.bokeh
}

/// Sets how much the catseye cuts the discs towards the corners.
fn catseye(settings: &mut Settings, amount: f32) {
    settings.non_uniform.catseye.enable = true;
    settings.non_uniform.catseye.amount = amount;
}

/// Sets how much the discs are stretched towards the edges. A negative amount stretches them along the circle.
fn astigmatism(settings: &mut Settings, amount: f32) {
    settings.non_uniform.astigmatism.enable = true;
    settings.non_uniform.astigmatism.amount = amount;
}

/// Sets the spherical aberration. A positive amount gives bright rims behind focus.
fn spherical_aberration(settings: &mut Settings, amount: f32) {
    settings.non_uniform.spherical_aberration.enable = true;
    settings.non_uniform.spherical_aberration.amount = amount;
}

/// Sets the colour fringes in front of and behind focus.
fn axial_aberration(settings: &mut Settings, amount: f32) {
    settings.non_uniform.axial_aberration.enable = true;
    settings.non_uniform.axial_aberration.amount = amount;
}

/// Sets how much darker the corners are.
fn vignetting(settings: &mut Settings, amount: f32) {
    settings.post.vignetting.enable = true;
    settings.post.vignetting.amount = amount;
}

/// Sets the share of all light that scatters, and how far.
fn diffusion(settings: &mut Settings, amount: f32, size: f32) {
    settings.post.diffusion.enable = true;
    settings.post.diffusion.amount = amount;
    settings.post.diffusion.size = size;
}

/// Sets the glow around bright lights.
fn bloom(settings: &mut Settings, amount: f32) {
    settings.post.bloom.enable = true;
    settings.post.bloom.amount = amount;
}

/// A 2x anamorphic lens: narrow ovals, with a little colour at the edges of the frame.
fn anamorphic(settings: &mut Settings) {
    let bokeh = generated_bokeh(settings, FilterType::Disc);
    bokeh.aspect_ratio = 0.5;
    bokeh.inner_color = 0.75;
    bokeh.ring_size = 0.06;
    bokeh.outer_blur = 0.05;
    bokeh.inner_blur = 0.1;
    catseye(settings, 0.7);
    settings.non_uniform.catseye.softness = 0.15;
    let fringes = &mut settings.post.lateral_chromatic_aberration;
    fringes.enable = true;
    fringes.amount = 0.0015;
    fringes.gamma = 1.5;
    vignetting(settings, 0.35);
    bloom(settings, 0.05);
}

/// An old cinema lens: cut discs with a slightly brighter rim, and dark corners.
fn golden_age(settings: &mut Settings) {
    let bokeh = generated_bokeh(settings, FilterType::Disc);
    bokeh.inner_color = 0.75;
    bokeh.ring_size = 0.1;
    bokeh.outer_blur = 0.12;
    bokeh.inner_blur = 0.2;
    catseye(settings, 1.1);
    settings.non_uniform.catseye.softness = 0.25;
    astigmatism(settings, -0.4);
    axial_aberration(settings, 0.1);
    diffusion(settings, 0.15, 0.015);
    vignetting(settings, 0.7);
}

/// A rounded triangle, bright in the middle with a soft falloff.
fn seventies(settings: &mut Settings) {
    let bokeh = generated_bokeh(settings, FilterType::Blade);
    bokeh.blades = 3;
    bokeh.curvature = 0.35;
    bokeh.angle = 30.0;
    bokeh.inner_color = 1.0;
    bokeh.ring_color = 0.55;
    bokeh.ring_size = 0.45;
    bokeh.outer_blur = 0.12;
    bokeh.inner_blur = 0.9;
    catseye(settings, 0.4);
    bloom(settings, 0.1);
    vignetting(settings, 0.4);
}

/// Round discs with faint rings, a glow around lights and low contrast.
fn dreamy(settings: &mut Settings) {
    let bokeh = generated_bokeh(settings, FilterType::Disc);
    bokeh.inner_color = 0.6;
    bokeh.ring_size = 0.06;
    bokeh.outer_blur = 0.05;
    bokeh.inner_blur = 0.15;
    bokeh.rings.count = 9;
    bokeh.rings.intensity = 0.35;
    catseye(settings, 0.4);
    spherical_aberration(settings, 0.3);
    diffusion(settings, 0.35, 0.025);
    bloom(settings, 0.15);
    settings.post.bloom.size = 0.03;
    vignetting(settings, 0.4);
}

/// Discs that turn around the centre of the image: cut on the outside, and stretched along the circle.
fn swirl(settings: &mut Settings) {
    let bokeh = generated_bokeh(settings, FilterType::Disc);
    bokeh.inner_color = 0.7;
    bokeh.ring_size = 0.07;
    bokeh.outer_blur = 0.05;
    bokeh.inner_blur = 0.1;
    catseye(settings, 1.1);
    settings.non_uniform.catseye.softness = 0.1;
    astigmatism(settings, -1.0);
    vignetting(settings, 0.45);
}

/// Discs behind focus with a thin, bright rim.
fn soap_bubble(settings: &mut Settings) {
    let bokeh = generated_bokeh(settings, FilterType::Disc);
    bokeh.inner_color = 0.25;
    bokeh.ring_size = 0.045;
    bokeh.outer_blur = 0.03;
    bokeh.inner_blur = 0.06;
    spherical_aberration(settings, 1.0);
    catseye(settings, 0.35);
}

/// Eight blades and discs that fade out towards their rim.
fn creamy(settings: &mut Settings) {
    let bokeh = generated_bokeh(settings, FilterType::Blade);
    bokeh.blades = 8;
    bokeh.inner_color = 1.0;
    bokeh.ring_size = 0.0;
    bokeh.outer_blur = 0.55;
    bokeh.inner_blur = 0.0;
    catseye(settings, 0.4);
    diffusion(settings, 0.12, 0.012);
}

/// Blur radius in pixels of the drops of [`rain`]. The blur that follows the focus is so large for drops on the glass
/// that nothing is left of them.
const RAIN_DROPS_BLUR: f32 = 34.0;

/// Water on the front of the lens in the rain: drops, and lights that spread in the water.
fn rain(settings: &mut Settings) {
    let bokeh = generated_bokeh(settings, FilterType::Blade);
    bokeh.blades = 7;
    bokeh.inner_color = 0.75;
    bokeh.ring_size = 0.07;
    bokeh.outer_blur = 0.04;
    catseye(settings, 0.4);
    let shimmer = &mut settings.non_uniform.shimmer;
    shimmer.enable = true;
    shimmer.amount = 0.4;
    shimmer.color = 0.4;
    let drops = &mut settings.post.water_drops;
    drops.enable = true;
    drops.amount = 0.08;
    drops.size = 0.012;
    drops.brightness = 2.0;
    drops.auto_blur = false;
    drops.blur = RAIN_DROPS_BLUR;
    let wet = &mut settings.post.wet_lens;
    wet.enable = true;
    wet.flares = 0.35;
    wet.flare_size = 0.6;
    wet.detail = 0.1;
    wet.amount = 0.4;
    wet.planes = 0.3;
    diffusion(settings, 0.12, 0.03);
    bloom(settings, 0.1);
}

/// Tests of what a preset sets and what it leaves alone.
#[cfg(test)]
mod tests {
    use super::*;

    /// Settings with an effect of every kind on.
    fn busy() -> Settings {
        let mut settings = Settings::default();
        settings.bokeh.blades = 9;
        settings.render.filter.set_mode(FilterMode::Image);
        let lens = &mut settings.non_uniform;
        lens.barndoors.enable = true;
        lens.shimmer.enable = true;
        lens.inverse_foreground = false;
        lens.eclipsed_bokeh = true;
        lens.focus_tilt.enable = true;
        lens.lens_dirt.enable = true;
        settings.defocus.circle_of_confusion.size = 42.0;
        settings.defocus.iris.enable = true;
        settings.defocus.highlight_boost.enable = true;
        settings.post.vignetting.falloff = 1.0;
        settings.post.bloom.enable = true;
        settings.post.diffusion.size = 0.5;
        settings.post.water_drops.seed = 3;
        settings.post.water_drops.frame = 12.0;
        settings.post.water_drops.map = 1;
        settings.post.wet_lens.drops = 0.5;
        settings.post.wet_lens.frame = 34.0;
        settings
    }

    /// Checks that a preset gives the same look whatever was set before, and leaves size, focus, camera and time alone.
    #[test]
    fn a_preset_sets_the_whole_lens_and_nothing_else() {
        for preset in LENS_PRESETS {
            let (mut fresh, mut changed) = (Settings::default(), busy());
            preset.apply(&mut fresh);
            preset.apply(&mut changed);
            let name = preset.name;
            assert_eq!(changed.bokeh, fresh.bokeh, "{name}");
            assert_eq!(changed.render, fresh.render, "{name}");
            let kept = busy();
            assert_eq!(changed.defocus, kept.defocus, "{name}");
            let mut post = changed.post;
            assert_eq!(post.water_drops.frame, 12.0, "{name}");
            assert_eq!(post.water_drops.map, 1, "{name}");
            assert_eq!(post.wet_lens.frame, 34.0, "{name}");
            post.water_drops.frame = fresh.post.water_drops.frame;
            post.water_drops.map = fresh.post.water_drops.map;
            post.wet_lens.frame = fresh.post.wet_lens.frame;
            assert_eq!(post, fresh.post, "{name}");
            let mut lens = changed.non_uniform;
            assert!(lens.eclipsed_bokeh && lens.focus_tilt.enable, "{name}");
            assert!(lens.lens_dirt.enable, "{name}");
            lens.lens_dirt = fresh.non_uniform.lens_dirt;
            lens.eclipsed_bokeh = false;
            lens.focus_tilt = fresh.non_uniform.focus_tilt;
            assert_eq!(lens, fresh.non_uniform, "{name}");
        }
    }

    /// Checks that settings have the look of the one preset that was applied, until its lens is edited.
    #[test]
    fn settings_match_only_the_preset_they_came_from() {
        let names = |settings: &Settings| -> Vec<&str> {
            let matching = LENS_PRESETS
                .iter()
                .filter(|preset| preset.matches(settings));
            matching.map(|preset| preset.name).collect()
        };
        for preset in LENS_PRESETS {
            let mut settings = busy();
            assert_eq!(names(&settings), [] as [&str; 0]);
            preset.apply(&mut settings);
            settings.defocus.circle_of_confusion.size = 7.0;
            assert_eq!(names(&settings), [preset.name]);
            settings.non_uniform.catseye.amount += 0.1;
            assert_eq!(names(&settings), [] as [&str; 0]);
        }
    }

    /// Checks that the renderer accepts every preset.
    #[cfg(feature = "wgpu")]
    #[test]
    fn every_preset_is_valid() {
        for preset in LENS_PRESETS {
            let mut settings = Settings::default();
            preset.apply(&mut settings);
            let checked = crate::validate_adaptive_settings(&settings);
            assert!(checked.is_ok(), "{}: {checked:?}", preset.name);
        }
    }
}
