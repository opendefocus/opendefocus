//! The choice of a ready-made lens look.

use opendefocus::{LENS_PRESETS, datamodel::Settings};

use super::{choose, egui, section};

/// Draws the list of lens presets and applies a chosen one to `settings`. The list shows the look the settings have, or
/// Custom.
///
/// Returns true if any setting changed.
pub(super) fn controls(ui: &mut egui::Ui, settings: &mut Settings) -> bool {
    section(ui, "Lens preset");
    let mut chosen = LENS_PRESETS
        .iter()
        .position(|preset| preset.matches(settings));
    let mut options = Vec::with_capacity(LENS_PRESETS.len() + 1);
    if chosen.is_none() {
        options.push((None, "Custom"));
    }
    let presets = LENS_PRESETS.iter().enumerate();
    options.extend(presets.map(|(index, preset)| (Some(index), preset.name)));
    let changed = choose(ui, "lens preset", &mut chosen, &options);
    if let Some(preset) = chosen.filter(|_| changed).and_then(|i| LENS_PRESETS.get(i)) {
        preset.apply(settings);
    }
    changed
}

/// Tests that the viewer shows a preset as it is.
#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::super::super::Viewer;
    use super::*;

    /// Checks that drawing the tabs of a look changes none of its values, as a slider that clamps to its range would.
    #[test]
    fn drawing_the_tabs_keeps_every_preset() {
        let (jobs, _input) = mpsc::channel();
        let (_output, results) = mpsc::channel();
        let mut viewer = Viewer::from_channels(jobs, results);
        for preset in LENS_PRESETS {
            preset.apply(&mut viewer.settings);
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    viewer.bokeh_controls(ui);
                    viewer.non_uniform_controls(ui);
                    viewer.post_controls(ui);
                });
            });
            output.textures_delta.clear();
            assert!(preset.matches(&viewer.settings), "{}", preset.name);
        }
    }
}
