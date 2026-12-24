//! The rows of the parameter table that choose what the output shows.
use opendefocus::datamodel::render::ResultMode;

use super::{ParamDef, ParamKind, choice};

/// Outputs in the order of the options of [`VIEW`].
const OUTPUTS: [ResultMode; 4] = [
    ResultMode::Result,
    ResultMode::Bokeh,
    ResultMode::BokehGrid,
    ResultMode::FocalPlaneSetup,
];

/// What the output shows.
pub(super) const VIEW: ParamDef = ParamDef {
    name: "view",
    label: "View",
    hint: "Result: the defocused image. Bokeh: the bokeh shape alone. Bokeh Grid: points of light over the frame, which show what the lens effects do. Focus: which parts are in focus (green), in front of it (red) and behind it (blue); needs Depth mode",
    kind: ParamKind::Choice {
        options: &["Result", "Bokeh", "Bokeh Grid", "Focus"],
        default: 0,
    },
    group: "defocus",
    apply: |s, v| {
        let output = usize::try_from(choice(v))
            .ok()
            .and_then(|at| OUTPUTS.get(at));
        s.render
            .set_result_mode(output.copied().unwrap_or_default());
        // The overlay lies over the shot, not on black.
        s.defocus.show_image = output == Some(&ResultMode::FocalPlaneSetup);
    },
};

/// Side of the focus that the bokeh grid shows.
pub(super) const SIDE: ParamDef = ParamDef {
    name: "viewSide",
    label: "Grid Side",
    hint: "Side of the focus that the bokeh grid shows",
    kind: ParamKind::Choice {
        options: &["Behind Focus", "In Front of Focus"],
        default: 0,
    },
    group: "defocus",
    apply: |s, v| s.render.bokeh_grid_in_front = choice(v) == 1,
};
