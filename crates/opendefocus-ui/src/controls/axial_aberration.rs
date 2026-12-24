//! The axial aberration section of the non-uniform tab, with the pickers of the custom fringe colours.

use opendefocus::datamodel::non_uniform::{AxialAberration, AxialAberrationType};

use super::{choose, egui, section, slider};

/// Draws the controls of `axial`. The colour pickers show with the custom pair only.
///
/// Returns true if any setting changed.
pub(super) fn controls(ui: &mut egui::Ui, axial: &mut AxialAberration) -> bool {
    section(ui, "Axial aberration");
    let mut changed = ui
        .checkbox(&mut axial.enable, "Enable axial aberration")
        .changed();
    ui.add_enabled_ui(axial.enable, |ui| {
        changed |= slider(ui, &mut axial.amount, -1.0..=1.0, "axial amount");
        let mut color = axial.color_type();
        changed |= choose(
            ui,
            "colors",
            &mut color,
            &[
                (AxialAberrationType::RedBlue, "Red / blue"),
                (AxialAberrationType::BlueYellow, "Blue / yellow"),
                (AxialAberrationType::GreenPurple, "Green / purple"),
                (AxialAberrationType::Custom, "Custom"),
            ],
        );
        axial.set_color_type(color);
        if color == AxialAberrationType::Custom {
            for (name, fringe) in [
                ("front color", &mut axial.front_color),
                ("back color", &mut axial.back_color),
            ] {
                ui.horizontal(|ui| {
                    changed |= ui.color_edit_button_rgb(fringe).changed();
                    ui.label(name);
                });
            }
        }
    });
    changed
}
