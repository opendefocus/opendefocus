//! The row of the input encoding in the parameter table.
use super::{ParamDef, ParamKind};

/// Name of the parameter. The plugin reads it by itself, as the renderer only knows linear light.
pub const INPUT_ENCODING_PARAM: &str = "inputEncoding";

/// Curve of the Source. The order of the options is that of `InputEncoding`, and saved projects use it.
pub(super) const ENCODING: ParamDef = ParamDef {
    name: INPUT_ENCODING_PARAM,
    label: "Input Encoding",
    hint: "How the Source stores its colours. The blur needs linear light: other encodings are converted to it before the blur and back afterwards. In DaVinci Resolve, choose the gamma of the timeline or clip. Colour primaries, alpha and Depth are not converted",
    kind: ParamKind::Choice {
        options: &[
            "Linear",
            "DaVinci Intermediate",
            "ARRI LogC3 (EI 800)",
            "ARRI LogC4",
            "Sony S-Log3",
            "RED Log3G10",
            "sRGB",
            "Rec.709 (gamma 2.4)",
        ],
        default: 0,
    },
    group: "defocus",
    apply: |_, _| {},
};
