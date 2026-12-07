//! Top toolbar of the viewer: loading and clearing the inputs, the view shortcuts, and chips
//! naming the loaded files.

use eframe::egui;

use crate::{Job, Viewer, image_view::ImageView, samples, widgets::chip};

/// Horizontal and vertical inner margin of the toolbar, in points.
const TOOLBAR_MARGIN: (i8, i8) = (12, 8);

impl Viewer {
    /// Draws the top panel: the file buttons and view shortcuts, then a chip per loaded file.
    pub(crate) fn files_panel(&mut self, ui: &mut egui::Ui) {
        let frame = egui::Frame::side_top_panel(ui.style())
            .inner_margin(egui::Margin::symmetric(TOOLBAR_MARGIN.0, TOOLBAR_MARGIN.1));
        egui::Panel::top("files").frame(frame).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(!self.busy, |ui| {
                    self.file_buttons(ui);
                });
                ui.separator();
                ui.toggle_value(&mut self.show_original, "Show original");
                if ui.button("Fit").clicked() {
                    self.image_view = ImageView::default();
                }
                if ui.button("1:1").clicked() {
                    self.image_view = ImageView {
                        zoom: Some(1.0),
                        ..Default::default()
                    };
                }
            });
            let files = [
                (
                    "Image",
                    (!self.image_name.is_empty()).then_some(&self.image_name),
                ),
                ("Depth (red)", self.depth_name.as_ref()),
                ("Filter", self.filter_name.as_ref()),
            ];
            if files.iter().any(|(_, name)| name.is_some()) {
                ui.horizontal_wrapped(|ui| {
                    for (label, name) in files.iter().filter_map(|(l, n)| Some((*l, (*n)?))) {
                        chip(ui, label, name);
                    }
                });
            }
        });
    }

    /// Draws the menu that loads one of the built-in test images.
    pub(crate) fn sample_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Test images", |ui| {
            for sample in samples::SAMPLES {
                if ui.button(sample.name).clicked() {
                    self.send(Job::Sample(sample));
                    ui.close();
                }
            }
        });
    }

    /// Draws the buttons that load and clear the test images, the image, the depth map and the
    /// filter, grouped by input.
    fn file_buttons(&mut self, ui: &mut egui::Ui) {
        self.sample_menu(ui);
        if ui.button("Load image…").clicked() {
            self.pick_file(Job::Image);
        }
        ui.separator();
        if ui
            .add_enabled(self.original.is_some(), egui::Button::new("Load depth…"))
            .clicked()
        {
            self.pick_file(Job::Depth);
        }
        if ui
            .add_enabled(self.depth_name.is_some(), egui::Button::new("Clear depth"))
            .clicked()
        {
            self.send(Job::ClearDepth);
        }
        ui.separator();
        if ui.button("Load filter…").clicked() {
            self.pick_file(Job::Filter);
        }
        if ui
            .add_enabled(
                self.filter_name.is_some(),
                egui::Button::new("Clear filter"),
            )
            .clicked()
        {
            self.send(Job::ClearFilter);
        }
    }
}
