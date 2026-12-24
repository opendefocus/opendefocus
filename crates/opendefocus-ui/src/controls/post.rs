//! The post tab of the control panel: the effects on the finished image.

use super::{Viewer, egui, section, slider, slider_unclamped};

impl Viewer {
    /// Draws the post tab: water drops, wet lens, lateral chromatic aberration, diffusion, bloom and
    /// vignetting.
    ///
    /// Returns true if any setting changed.
    pub(super) fn post_controls(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        let post = &mut self.settings.post;
        section(ui, "Water drops");
        let water = &mut post.water_drops;
        changed |= ui
            .checkbox(&mut water.enable, "Enable water drops")
            .changed();
        ui.add_enabled_ui(water.enable, |ui| {
            changed |= slider(ui, &mut water.amount, 0.0..=1.0, "drop amount");
            changed |= slider(ui, &mut water.size, 0.0..=0.05, "drop size");
            changed |= slider(ui, &mut water.fine_drops, 0.0..=1.0, "fine drops");
            changed |= slider(ui, &mut water.irregularity, 0.0..=1.0, "irregularity");
            changed |= slider(ui, &mut water.running, 0.0..=1.0, "running drops");
            changed |= slider(ui, &mut water.speed, 0.0..=5.0, "drop speed");
            changed |= slider(ui, &mut water.angle, -90.0..=90.0, "drop direction");
            changed |= ui
                .add(egui::DragValue::new(&mut water.frame).prefix("drop frame "))
                .changed();
            changed |= slider(ui, &mut water.refraction, 0.0..=1.0, "refraction");
            changed |= slider(ui, &mut water.dispersion, 0.0..=0.25, "color fringes");
            changed |= slider(ui, &mut water.edges, 0.0..=1.0, "dark edges");
            changed |= ui
                .checkbox(&mut water.auto_blur, "automatic drop blur")
                .changed();
            ui.add_enabled_ui(water.auto_blur, |ui| {
                changed |= slider_unclamped(ui, &mut water.distance, 0.01..=10.0, "drop distance");
            });
            ui.add_enabled_ui(!water.auto_blur, |ui| {
                changed |= slider(ui, &mut water.blur, 0.0..=100.0, "drop blur");
            });
            changed |= slider(ui, &mut water.brightness, 0.0..=50.0, "drop brightness");
            changed |= ui
                .add(egui::DragValue::new(&mut water.seed).prefix("drop seed "))
                .changed();
        });
        section(ui, "Wet lens");
        let wet = &mut post.wet_lens;
        changed |= ui.checkbox(&mut wet.enable, "Enable wet lens").changed();
        ui.add_enabled_ui(wet.enable, |ui| {
            changed |= slider_unclamped(ui, &mut wet.threshold, 0.0..=50.0, "light threshold");
            changed |= slider(ui, &mut wet.flares, 0.0..=2.0, "flares");
            changed |= slider(ui, &mut wet.flare_size, 0.0..=1.0, "flare size");
            changed |= slider(ui, &mut wet.variation, 0.0..=4.0, "flare variation");
            changed |= slider(ui, &mut wet.detail, 0.0..=1.0, "flare detail");
            changed |= slider(ui, &mut wet.amount, 0.0..=1.0, "water amount");
            changed |= slider(ui, &mut wet.planes, 0.0..=2.0, "planes");
            changed |= ui
                .add(egui::Slider::new(&mut wet.plane_count, 0..=8).text("plane count"))
                .changed();
            changed |= slider(ui, &mut wet.plane_size, 0.0..=0.6, "plane size");
            changed |= slider(ui, &mut wet.streaks, 0.0..=1.0, "streaks");
            changed |= slider(ui, &mut wet.drops, 0.0..=1.0, "soft drops");
            changed |= slider(ui, &mut wet.drop_size, 0.0..=0.1, "soft drop size");
            changed |= slider(ui, &mut wet.speed, 0.0..=5.0, "water speed");
            changed |= ui
                .add(egui::DragValue::new(&mut wet.frame).prefix("water frame "))
                .changed();
            changed |= ui
                .add(egui::DragValue::new(&mut wet.seed).prefix("water seed "))
                .changed();
        });
        section(ui, "Lateral chromatic aberration");
        changed |= ui
            .checkbox(
                &mut post.lateral_chromatic_aberration.enable,
                "Enable lateral chromatic aberration",
            )
            .changed();
        ui.add_enabled_ui(post.lateral_chromatic_aberration.enable, |ui| {
            changed |= slider(
                ui,
                &mut post.lateral_chromatic_aberration.amount,
                -0.05..=0.05,
                "aberration amount",
            );
            changed |= slider(
                ui,
                &mut post.lateral_chromatic_aberration.gamma,
                0.2..=4.0,
                "aberration gamma",
            );
        });
        section(ui, "Diffusion");
        changed |= ui
            .checkbox(&mut post.diffusion.enable, "Enable diffusion")
            .changed();
        ui.add_enabled_ui(post.diffusion.enable, |ui| {
            changed |= slider(
                ui,
                &mut post.diffusion.amount,
                0.0..=1.0,
                "diffusion amount",
            );
            changed |= slider(ui, &mut post.diffusion.size, 0.0..=0.2, "diffusion size");
        });
        section(ui, "Bloom");
        changed |= ui
            .checkbox(&mut post.bloom.enable, "Enable bloom")
            .changed();
        ui.add_enabled_ui(post.bloom.enable, |ui| {
            changed |= slider(ui, &mut post.bloom.amount, 0.0..=1.0, "bloom amount");
            changed |= slider(ui, &mut post.bloom.size, 0.0..=0.2, "bloom size");
            changed |= slider_unclamped(ui, &mut post.bloom.threshold, 0.0..=10.0, "threshold");
        });
        section(ui, "Vignetting");
        let vignetting = &mut post.vignetting;
        changed |= ui
            .checkbox(&mut vignetting.enable, "Enable vignetting")
            .changed();
        ui.add_enabled_ui(vignetting.enable, |ui| {
            changed |= slider(ui, &mut vignetting.amount, 0.0..=1.0, "vignetting amount");
            changed |= slider(ui, &mut vignetting.start, 0.0..=0.99, "vignetting start");
            changed |= slider(
                ui,
                &mut vignetting.falloff,
                0.1..=10.0,
                "vignetting falloff",
            );
        });
        changed
    }
}
