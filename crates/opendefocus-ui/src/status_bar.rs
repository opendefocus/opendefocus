//! Bottom status panel of the UI, showing the current status line and a detail line.

use std::sync::Arc;

use eframe::egui;

use crate::{
    theme::{ACCENT, ERROR, MUTED, OK},
    widgets::status_dot,
};

/// Horizontal and vertical inner margin of the status bar, in points.
const STATUS_MARGIN: (i8, i8) = (12, 6);

/// Draws the bottom status panel.
///
/// The first line shows a dot for the state (red error, blue busy, grey changed, green up to
/// date) and `status` with its full text on hover. The second line shows the error in red if
/// there is one, otherwise what the viewer is `busy` with or that settings changed, otherwise a link to the `newer` release,
/// if any.
pub(crate) fn status_bar(
    ui: &mut egui::Ui,
    status: &str,
    dirty: bool,
    busy: Option<&str>,
    error: Option<&str>,
    newer: Option<&str>,
) {
    let ctx = ui.ctx().clone();
    let style = Arc::clone(ui.style());
    let frame = egui::Frame::side_top_panel(&style)
        .inner_margin(egui::Margin::symmetric(STATUS_MARGIN.0, STATUS_MARGIN.1));
    let row_height =
        ctx.fonts_mut(|fonts| fonts.row_height(&egui::TextStyle::Body.resolve(&style)));
    let height = row_height * 2.0 + style.spacing.item_spacing.y + frame.total_margin().sum().y;
    egui::Panel::bottom("status")
        .exact_size(height)
        .frame(frame)
        .show(ui, |ui| {
            let state = if error.is_some() {
                ERROR
            } else if busy.is_some() {
                ACCENT
            } else if dirty {
                MUTED
            } else {
                OK
            };
            // A plain `horizontal` row is at least `interact_size.y` tall, more than the height
            // reserved for this line, so the row is sized to the text.
            let line = egui::vec2(ui.available_width(), row_height);
            let layout = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(line, layout, |ui| {
                status_dot(ui, state);
                ui.add(egui::Label::new(status).truncate())
                    .on_hover_text(status);
            });
            #[cfg(not(target_arch = "wasm32"))]
            if let (Some(version), None, false, false) = (newer, error, busy.is_some(), dirty) {
                ui.hyperlink_to(
                    format!("OpenDefocus {version} is available"),
                    opendefocus_update::RELEASES_URL,
                );
                return;
            }
            // The web viewer is always the version that is online.
            #[cfg(target_arch = "wasm32")]
            let _ = newer;
            let detail = error.or(busy).unwrap_or(if dirty {
                "Settings changed — result needs rendering"
            } else {
                " "
            });
            let color = if error.is_some() { ERROR } else { MUTED };
            ui.add(egui::Label::new(egui::RichText::new(detail).color(color)).truncate())
                .on_hover_text(detail);
        });
}
