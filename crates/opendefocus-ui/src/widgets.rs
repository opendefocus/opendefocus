//! Styled widgets the viewer panels share: the emblem, section headers, segmented tabs, the
//! primary button, input slots and the status dot.

use eframe::egui::{self, Color32, CornerRadius, Pos2, RichText, Sense, Stroke, Vec2};

use crate::theme::{BRAND, HOVER, LINE, MUTED, ON_BRAND, RADIUS, RAISED, TEXT};

/// Space above a section header, in points.
const SECTION_GAP: f32 = 10.0;
/// Text size of section headers, in points.
const SECTION_TEXT: f32 = 10.5;
/// Height of the segmented tab bar and the primary button, in points.
const BAR_HEIGHT: f32 = 30.0;
/// Inset of the tab buttons inside the tab bar, in points.
const TAB_INSET: f32 = 3.0;
/// Widest a file name in an input slot is drawn before it is truncated, in points.
const SLOT_NAME_WIDTH: f32 = 200.0;
/// Diameter of the status dot, in points.
const DOT: f32 = 8.0;
/// The OpenDefocus emblem (by Welmoed Boersma), cut round from the header artwork.
const LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");

/// Draws the OpenDefocus emblem in a square of `size` points.
///
/// The emblem is decoded once and kept as a texture in the context's temporary data. If it
/// cannot be decoded, the square is left empty.
pub(crate) fn logo(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if let Some(texture) = logo_texture(ui.ctx()) {
        egui::Image::new((texture.id(), rect.size())).paint_at(ui, rect);
    }
}

/// Returns the emblem's texture, uploading it on first use.
fn logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique("opendefocus-logo");
    if let Some(texture) = ctx.data(|data| data.get_temp::<egui::TextureHandle>(id)) {
        return Some(texture);
    }
    let image = decode_logo()?;
    let texture = ctx.load_texture("opendefocus-logo", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    Some(texture)
}

/// Decodes the embedded emblem into an egui image, or `None` if the PNG is unreadable.
fn decode_logo() -> Option<egui::ColorImage> {
    // The PNG is embedded at compile time and checked by a test, so a failure here only drops
    // the decoration.
    let rgba = image::load_from_memory(LOGO_PNG).ok()?.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        rgba.as_raw(),
    ))
}

/// Draws a section header: `title` in small capitals followed by a hairline to the panel edge.
pub(crate) fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(SECTION_GAP);
    ui.horizontal(|ui| {
        let label = ui.label(
            RichText::new(title.to_uppercase())
                .size(SECTION_TEXT)
                .color(MUTED)
                .strong()
                .extra_letter_spacing(0.8),
        );
        let y = label.rect.center().y;
        let left = label.rect.right() + ui.spacing().item_spacing.x;
        let right = ui.max_rect().right();
        if right > left {
            ui.painter().hline(left..=right, y, Stroke::new(1.0, LINE));
        }
    });
}

/// Draws equal-width segmented tabs filling the row, one per entry in `labels`.
///
/// `selected` is the index of the open tab; clicking another tab changes it.
pub(crate) fn tabs(ui: &mut egui::Ui, selected: &mut u8, labels: &[&str]) {
    let width = ui.available_width();
    let (bar, _) = ui.allocate_exact_size(Vec2::new(width, BAR_HEIGHT), Sense::hover());
    ui.painter()
        .rect_filled(bar, CornerRadius::same(RADIUS), RAISED);
    let count = labels.len().max(1) as f32;
    let inner = bar.shrink(TAB_INSET);
    let tab_width = inner.width() / count;
    for (index, label) in (0_u8..).zip(labels) {
        let rect = egui::Rect::from_min_size(
            Pos2::new(inner.left() + tab_width * f32::from(index), inner.top()),
            Vec2::new(tab_width, inner.height()),
        );
        let response = ui.interact(rect, ui.scope_id().with(("tab", index)), Sense::click());
        if response.clicked() {
            *selected = index;
        }
        let active = *selected == index;
        let (fill, color) = if active {
            (BRAND, ON_BRAND)
        } else if response.hovered() {
            (HOVER, TEXT)
        } else {
            (Color32::TRANSPARENT, MUTED)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(RADIUS - 2), fill);
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            *label,
            egui::TextStyle::Button.resolve(ui.style()),
            color,
        );
    }
}

/// Draws the full-width brand-blue button for the main action of the panel.
///
/// Disabled when `enabled` is false; returns the button's response.
pub(crate) fn primary_button(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    let button = egui::Button::new(RichText::new(text).color(ON_BRAND).strong())
        .fill(BRAND)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(RADIUS))
        .min_size(Vec2::new(ui.available_width(), BAR_HEIGHT));
    ui.add_enabled(enabled, button)
}

/// What the user did with an [`input_slot`] this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SlotAction {
    /// Nothing was clicked.
    None,
    /// The slot was clicked: load a file into it.
    Load,
    /// The slot's clear button was clicked.
    Clear,
}

/// Draws an input slot: a chip with a muted `label` and the loaded file's `name`, or a muted
/// "+ `label`" chip when `name` is `None`.
///
/// Clicking the chip asks to load a file; a filled slot that is `clearable` also shows a clear
/// button. Long names are truncated, with the full name on hover.
pub(crate) fn input_slot(
    ui: &mut egui::Ui,
    label: &str,
    name: Option<&str>,
    clearable: bool,
) -> SlotAction {
    let Some(name) = name else {
        let button = egui::Button::new(RichText::new(format!("+ {label}")).color(MUTED))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(CornerRadius::same(u8::MAX));
        return if ui.add(button).clicked() {
            SlotAction::Load
        } else {
            SlotAction::None
        };
    };
    let mut action = SlotAction::None;
    egui::Frame::new()
        .fill(RAISED)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(u8::MAX))
        .inner_margin(egui::Margin::symmetric(10, 2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new(label).small().color(MUTED));
            let loaded = ui
                .scope(|ui| {
                    ui.set_max_width(SLOT_NAME_WIDTH);
                    ui.add(
                        egui::Label::new(RichText::new(name).color(TEXT))
                            .truncate()
                            .sense(Sense::click()),
                    )
                })
                .inner
                .on_hover_text(format!("{name}\nClick to load another file"));
            if loaded.clicked() {
                action = SlotAction::Load;
            }
            let clear = egui::Button::new(RichText::new("×").color(MUTED)).frame(false);
            if clearable && ui.add(clear).on_hover_text("Clear").clicked() {
                action = SlotAction::Clear;
            }
        });
    action
}

/// Draws a small filled circle in `color`, vertically centred on the current row.
pub(crate) fn status_dot(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(DOT), Sense::hover());
    ui.painter().circle_filled(rect.center(), DOT * 0.5, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_logo_decodes_to_a_square_image() {
        let image = decode_logo().expect("the embedded logo is a valid PNG");
        assert_eq!(image.width(), image.height());
        assert!(image.width() >= 128);
    }
}
