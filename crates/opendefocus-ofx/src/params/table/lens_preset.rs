//! The choice of a lens preset, which writes the values of a look into the lens parameters.
use super::{LENS_PRESET_PARAM, ParamDef, ParamKind};

/// Chooses the look. The renderer never sees it: the values it wrote are what counts.
pub(super) const PRESET: ParamDef = ParamDef {
    name: LENS_PRESET_PARAM,
    label: "Lens Preset",
    hint: "Set everything on the Bokeh, Non-Uniform and Post tabs to a ready-made look, except Focus Tilt and Eclipsed Bokeh. Every value stays editable, and Custom means that you changed one",
    kind: ParamKind::Choice {
        // Custom, and then the names in `LENS_PRESETS`.
        options: &[
            "Custom",
            "Clean",
            "Anamorphic",
            "Golden age",
            "Seventies",
            "Dreamy",
            "Swirl",
            "Soap bubble",
            "Creamy",
            "Rain",
        ],
        default: 0,
    },
    group: "nonUniform",
    apply: |_, _| {},
};
