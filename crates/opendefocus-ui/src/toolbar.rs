//! Viewer toolbars: the top bar with the test images and one slot per input, and the floating
//! view controls over the canvas.

use eframe::egui;

use crate::{
    Job, Viewer,
    image_view::ImageView,
    samples,
    theme::{PANEL, RADIUS},
    widgets::{SlotAction, input_slot},
};

/// Horizontal and vertical inner margin of the toolbar, in points.
const TOOLBAR_MARGIN: (i8, i8) = (12, 8);
/// Widest a file name in an input slot is drawn before it is truncated, in points.
const SLOT_NAME_WIDTH: f32 = 200.0;
/// Widest a file name in an input slot is drawn in the compact (phone) layout, in points, so
/// two slots fit on a row.
const COMPACT_SLOT_NAME_WIDTH: f32 = 80.0;
/// Widest file name in the lens dirt slot of the settings panel, in points.
const LENS_DIRT_NAME_WIDTH: f32 = 120.0;
/// Distance of the floating view controls from the canvas corner, in points.
const VIEW_CONTROLS_INSET: f32 = 10.0;

impl Viewer {
    /// Draws the top panel: the test images menu, then a slot for the image, the depth map and
    /// the filter that loads, names and clears each. When `compact`, it starts with the toggle
    /// that opens and closes the controls sheet.
    pub(crate) fn files_panel(&mut self, ui: &mut egui::Ui, compact: bool) {
        let frame = egui::Frame::side_top_panel(ui.style())
            .inner_margin(egui::Margin::symmetric(TOOLBAR_MARGIN.0, TOOLBAR_MARGIN.1));
        egui::Panel::top("files").frame(frame).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                // Wrap between the buttons, never inside one; long file names truncate instead.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                if compact {
                    ui.toggle_value(&mut self.controls_open, "Controls");
                    ui.separator();
                }
                ui.add_enabled_ui(!self.busy, |ui| {
                    self.sample_menu(ui);
                    ui.separator();
                    let name_width = if compact {
                        COMPACT_SLOT_NAME_WIDTH
                    } else {
                        SLOT_NAME_WIDTH
                    };
                    self.input_slots(ui, name_width);
                });
            });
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

    /// Draws the image, depth and filter slots and acts on their clicks.
    ///
    /// The depth slot is disabled until an image is loaded, because a depth map belongs to it.
    /// File names wider than `name_width` points are truncated.
    fn input_slots(&mut self, ui: &mut egui::Ui, name_width: f32) {
        let image = (!self.image_name.is_empty()).then_some(self.image_name.as_str());
        if input_slot(ui, "Image", image, false, name_width) == SlotAction::Load {
            self.pick_file(Job::Image);
        }
        let has_image = self.original.is_some();
        let depth = ui
            .add_enabled_ui(has_image, |ui| {
                input_slot(
                    ui,
                    "Depth map",
                    self.depth_name.as_deref(),
                    true,
                    name_width,
                )
            })
            .inner;
        match depth {
            SlotAction::Load => self.pick_file(Job::Depth),
            SlotAction::Clear => self.send(Job::ClearDepth),
            SlotAction::None => {}
        }
        match input_slot(ui, "Filter", self.filter_name.as_deref(), true, name_width) {
            SlotAction::Load => self.pick_file(Job::Filter),
            SlotAction::Clear => self.send(Job::ClearFilter),
            SlotAction::None => {}
        }
    }

    /// Draws the slot of the image of the dirt on the lens and acts on its clicks.
    pub(crate) fn lens_dirt_slot(&mut self, ui: &mut egui::Ui) {
        match input_slot(
            ui,
            "Dirt image",
            self.lens_dirt_name.as_deref(),
            true,
            LENS_DIRT_NAME_WIDTH,
        ) {
            SlotAction::Load => self.pick_file(Job::LensDirt),
            SlotAction::Clear => self.send(Job::ClearLensDirt),
            SlotAction::None => {}
        }
    }

    /// Draws the floating view controls in the top-right corner of `canvas`: show the original,
    /// fit the image and view it at 1:1.
    pub(crate) fn view_controls(&mut self, ui: &mut egui::Ui, canvas: egui::Rect) {
        let area = canvas.shrink(VIEW_CONTROLS_INSET);
        let layout = egui::Layout::right_to_left(egui::Align::Min);
        ui.scope_builder(egui::UiBuilder::new().max_rect(area).layout(layout), |ui| {
            egui::Frame::new()
                .fill(PANEL)
                .corner_radius(egui::CornerRadius::same(RADIUS + 2))
                .inner_margin(egui::Margin::same(4))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if ui.button("1:1").on_hover_text("Actual pixels").clicked() {
                        self.image_view = ImageView {
                            zoom: Some(1.0),
                            ..Default::default()
                        };
                    }
                    if ui.button("Fit").on_hover_text("Fit the image").clicked() {
                        self.image_view = ImageView::default();
                    }
                    ui.toggle_value(&mut self.show_original, "Original")
                        .on_hover_text("Show the source image instead of the render");
                });
        });
    }
}
