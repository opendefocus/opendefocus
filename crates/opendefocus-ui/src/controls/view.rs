//! The choice of what the viewer shows: the result, the bokeh, the bokeh grid or the focus.

use opendefocus::datamodel::{Settings, defocus::DefocusMode, render::ResultMode};

use super::{choose, egui, section};

/// Draws the view choice of `settings` and the options of the chosen view. The focus shows in depth mode only.
///
/// Returns true if any setting changed.
pub(super) fn controls(ui: &mut egui::Ui, settings: &mut Settings) -> bool {
    section(ui, "View");
    let mut views = vec![
        (ResultMode::Result, "Result"),
        (ResultMode::Bokeh, "Bokeh"),
        (ResultMode::BokehGrid, "Bokeh grid"),
    ];
    let mut view = settings.render.result_mode();
    if settings.defocus.defocus_mode() == DefocusMode::Depth {
        views.push((ResultMode::FocalPlaneSetup, "Focus"));
    } else if view == ResultMode::FocalPlaneSetup {
        view = ResultMode::Result;
    }
    let mut changed = choose(ui, "view", &mut view, &views);
    settings.render.set_result_mode(view);
    match view {
        ResultMode::BokehGrid => {
            changed |= ui
                .checkbox(
                    &mut settings.render.bokeh_grid_in_front,
                    "In front of focus",
                )
                .changed();
        }
        ResultMode::FocalPlaneSetup => {
            changed |= ui
                .checkbox(&mut settings.defocus.show_image, "Overlay on image")
                .changed();
        }
        ResultMode::Result | ResultMode::Bokeh => {}
    }
    changed
}
