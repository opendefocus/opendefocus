//! Visual identity of the viewer: the palette, spacing, corner radii and text sizes, applied
//! once to the egui context so every panel and widget shares them.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Vec2,
    style::{WidgetVisuals, Widgets},
};

/// Background of the image canvas, darker than the panels so the image stands out.
pub(crate) const CANVAS: Color32 = Color32::from_rgb(0x0c, 0x0d, 0x10);
/// Background of the side, top and bottom panels.
pub(crate) const PANEL: Color32 = Color32::from_rgb(0x15, 0x17, 0x1c);
/// Resting fill of buttons, sliders, tabs and chips.
pub(crate) const RAISED: Color32 = Color32::from_rgb(0x1f, 0x22, 0x29);
/// Fill of a widget under the pointer.
pub(crate) const HOVER: Color32 = Color32::from_rgb(0x29, 0x2d, 0x36);
/// Fill of a widget while it is pressed or dragged.
const PRESSED: Color32 = Color32::from_rgb(0x32, 0x37, 0x42);
/// Hairlines between panels and around widgets.
pub(crate) const LINE: Color32 = Color32::from_rgb(0x2a, 0x2e, 0x37);
/// Border of a widget under the pointer.
const LINE_HOVER: Color32 = Color32::from_rgb(0x3d, 0x43, 0x50);
/// Values, buttons and other text that matters most.
pub(crate) const TEXT: Color32 = Color32::from_rgb(0xe8, 0xea, 0xef);
/// Labels next to values.
const LABEL: Color32 = Color32::from_rgb(0xc3, 0xc7, 0xd0);
/// Captions, section titles and inactive tabs.
pub(crate) const MUTED: Color32 = Color32::from_rgb(0x8b, 0x91, 0x9e);
/// Warm amber, like a bright bokeh highlight: the one accent colour of the viewer.
pub(crate) const ACCENT: Color32 = Color32::from_rgb(0xf2, 0xa5, 0x41);
/// Darker amber behind selections and the filled part of sliders, so text on it stays readable.
const ACCENT_DIM: Color32 = Color32::from_rgb(0x8f, 0x5f, 0x22);
/// Text drawn on an accent fill.
pub(crate) const ON_ACCENT: Color32 = Color32::from_rgb(0x1b, 0x12, 0x04);
/// Status colour when the result is up to date.
pub(crate) const OK: Color32 = Color32::from_rgb(0x5b, 0xc4, 0x8a);
/// Status and message colour for errors.
pub(crate) const ERROR: Color32 = Color32::from_rgb(0xf2, 0x6b, 0x5e);

/// Corner radius of buttons, sliders and other small widgets, in points.
pub(crate) const RADIUS: u8 = 6;
/// Corner radius of windows, menus and popups, in points.
const WINDOW_RADIUS: u8 = 10;
/// Width of the scroll bar in the side panel, in points.
const SCROLL_BAR_WIDTH: f32 = 6.0;
/// Inner margin of the side panel, in points.
pub(crate) const PANEL_MARGIN: i8 = 14;

/// Makes the viewer dark and applies its palette, spacing and text sizes.
pub(crate) fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, style);
}

/// Writes the viewer's text sizes, spacing and visuals into `style`.
fn style(style: &mut egui::Style) {
    style.text_styles = [
        (TextStyle::Heading, 17.0, FontFamily::Proportional),
        (TextStyle::Body, 13.0, FontFamily::Proportional),
        (TextStyle::Button, 13.0, FontFamily::Proportional),
        (TextStyle::Small, 11.0, FontFamily::Proportional),
        (TextStyle::Monospace, 12.0, FontFamily::Monospace),
    ]
    .into_iter()
    .map(|(text_style, size, family)| (text_style, FontId::new(size, family)))
    .collect();
    let spacing = &mut style.spacing;
    spacing.item_spacing = Vec2::new(8.0, 7.0);
    spacing.button_padding = Vec2::new(10.0, 4.0);
    spacing.interact_size.y = 24.0;
    spacing.slider_width = 124.0;
    spacing.slider_rail_height = 4.0;
    spacing.window_margin = Margin::same(12);
    spacing.menu_margin = Margin::same(6);
    // A solid bar reserves its own column, so it never covers the tabs or slider labels.
    spacing.scroll = egui::style::ScrollStyle {
        bar_width: SCROLL_BAR_WIDTH,
        ..egui::style::ScrollStyle::solid()
    };
    visuals(&mut style.visuals);
}

/// Writes the viewer's colours, strokes, radii and shadows into `visuals`.
fn visuals(visuals: &mut egui::Visuals) {
    visuals.dark_mode = true;
    visuals.override_text_color = None;
    visuals.widgets = widgets();
    visuals.selection.bg_fill = ACCENT_DIM;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.slider_trailing_fill = true;
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = ACCENT;
    visuals.error_fg_color = ERROR;
    visuals.panel_fill = PANEL;
    visuals.window_fill = PANEL;
    visuals.window_stroke = Stroke::new(1.0, LINE);
    visuals.extreme_bg_color = CANVAS;
    visuals.faint_bg_color = RAISED;
    visuals.text_edit_bg_color = Some(CANVAS);
    visuals.window_corner_radius = CornerRadius::same(WINDOW_RADIUS);
    visuals.menu_corner_radius = CornerRadius::same(WINDOW_RADIUS);
    visuals.window_shadow = Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(140),
    };
    visuals.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };
}

/// Returns the fills, borders and text strokes of widgets in each interaction state.
///
/// Widgets do not grow on hover (no expansion), so the panel does not shift under the pointer.
fn widgets() -> Widgets {
    let state = |fill, border: Color32, text, width| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(1.0, border),
        corner_radius: CornerRadius::same(RADIUS),
        fg_stroke: Stroke::new(width, text),
        expansion: 0.0,
    };
    Widgets {
        noninteractive: state(PANEL, LINE, LABEL, 1.0),
        inactive: state(RAISED, LINE, TEXT, 1.0),
        hovered: state(HOVER, LINE_HOVER, TEXT, 1.5),
        active: state(PRESSED, ACCENT, TEXT, 2.0),
        open: state(HOVER, LINE_HOVER, TEXT, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_makes_the_viewer_dark_with_the_accent_selection() {
        let ctx = egui::Context::default();
        apply(&ctx);
        let style = ctx.style_of(egui::Theme::Dark);
        assert!(style.visuals.dark_mode);
        assert_eq!(ctx.theme(), egui::Theme::Dark);
        assert_eq!(style.visuals.selection.stroke.color, ACCENT);
        assert_eq!(style.visuals.panel_fill, PANEL);
    }
}
