//! The iris controls of the camera, which shape the bokeh by the f-stop.

use opendefocus::datamodel::Iris;

use super::{egui, slider};

/// Draws the controls of `iris`.
///
/// Returns true if any setting changed.
pub(super) fn controls(ui: &mut egui::Ui, iris: &mut Iris) -> bool {
    let mut changed = ui
        .checkbox(&mut iris.enable, "F-stop shapes the bokeh")
        .changed();
    ui.add_enabled_ui(iris.enable, |ui| {
        changed |= slider(ui, &mut iris.wide_open_f_stop, 0.7..=8.0, "wide open");
        changed |= slider(ui, &mut iris.rotation_per_stop, -30.0..=30.0, "rotation");
    });
    changed
}
