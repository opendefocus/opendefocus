//! Start screen shown on the canvas before an image is loaded.

use eframe::egui::{self, RichText};

use crate::{
    Job, Viewer,
    theme::{MUTED, TEXT},
    widgets::{logo, primary_button},
};

/// Size of the logo on the start screen, in points.
const LOGO_SIZE: f32 = 64.0;
/// Width of the start screen's buttons, in points.
const BUTTON_WIDTH: f32 = 220.0;
/// Approximate height of the start screen's content, used to centre it vertically, in points.
const CONTENT_HEIGHT: f32 = 220.0;

impl Viewer {
    /// Draws the logo, a short hint and the two ways to start: loading an image or a test image.
    pub(crate) fn start_screen(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(((ui.available_height() - CONTENT_HEIGHT) * 0.5).max(0.0));
            logo(ui, LOGO_SIZE);
            ui.add_space(6.0);
            ui.label(RichText::new("OpenDefocus").heading().strong().color(TEXT));
            ui.label(
                RichText::new("Load an image and optionally a matching depth map").color(MUTED),
            );
            ui.add_space(14.0);
            ui.scope(|ui| {
                ui.set_max_width(BUTTON_WIDTH);
                if primary_button(ui, !self.busy, "Load image…").clicked() {
                    self.pick_file(Job::Image);
                }
            });
            ui.add_enabled_ui(!self.busy, |ui| {
                self.sample_menu(ui);
            });
        });
    }
}
