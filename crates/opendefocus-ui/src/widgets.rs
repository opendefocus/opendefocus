//! Styled widgets the viewer panels share: the logo, section headers, segmented tabs, the
//! primary button, file chips and the status dot.

use eframe::egui::{self, Color32, CornerRadius, Pos2, RichText, Sense, Stroke, Vec2};

use crate::theme::{ACCENT, HOVER, LINE, MUTED, ON_ACCENT, RADIUS, RAISED, TEXT};

/// Space above a section header, in points.
const SECTION_GAP: f32 = 10.0;
/// Text size of section headers, in points.
const SECTION_TEXT: f32 = 10.5;
/// Height of the segmented tab bar and the primary button, in points.
const BAR_HEIGHT: f32 = 30.0;
/// Inset of the tab buttons inside the tab bar, in points.
const TAB_INSET: f32 = 3.0;
/// Diameter of the status dot, in points.
const DOT: f32 = 8.0;
/// Share of the accent colour each logo disc adds; overlaps add up, like real highlights.
const LOGO_FILL: f32 = 0.42;
/// Share of the accent colour the bright ring at each logo disc's edge adds.
const LOGO_RING: f32 = 0.5;

/// Draws the logo: three overlapping amber discs, like out-of-focus highlights, in a square of
/// `size` points.
pub(crate) fn logo(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let radius = size * 0.3;
    let fill = additive(LOGO_FILL);
    let ring = Stroke::new((size * 0.03).max(1.0), additive(LOGO_RING));
    let painter = ui.painter();
    for (x, y) in [(0.36, 0.38), (0.64, 0.38), (0.5, 0.64)] {
        let center = Pos2::new(rect.left() + size * x, rect.top() + size * y);
        painter.circle(center, radius, fill, ring);
    }
}

/// Returns the accent colour scaled by `share` with zero alpha, which egui blends additively.
fn additive(share: f32) -> Color32 {
    let scale = |channel: u8| (f32::from(channel) * share).round() as u8;
    Color32::from_rgba_premultiplied(scale(ACCENT.r()), scale(ACCENT.g()), scale(ACCENT.b()), 0)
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
            (ACCENT, ON_ACCENT)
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

/// Draws the full-width accent button for the main action of the panel.
///
/// Disabled when `enabled` is false; returns the button's response.
pub(crate) fn primary_button(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    let button = egui::Button::new(RichText::new(text).color(ON_ACCENT).strong())
        .fill(ACCENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(RADIUS))
        .min_size(Vec2::new(ui.available_width(), BAR_HEIGHT));
    ui.add_enabled(enabled, button)
}

/// Draws a rounded chip with a muted `label` and the `value` it names, such as a file name.
pub(crate) fn chip(ui: &mut egui::Ui, label: &str, value: &str) {
    egui::Frame::new()
        .fill(RAISED)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(u8::MAX))
        .inner_margin(egui::Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.label(RichText::new(label).small().color(MUTED));
            ui.label(RichText::new(value).small().color(TEXT));
        });
}

/// Draws a small filled circle in `color`, vertically centred on the current row.
pub(crate) fn status_dot(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(DOT), Sense::hover());
    ui.painter().circle_filled(rect.center(), DOT * 0.5, color);
}
