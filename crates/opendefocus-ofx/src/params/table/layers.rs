//! The rows of `OpenDefocusLayered`: the depth of every layer without a depth map.
use super::{ParamDef, ParamKind};

/// Depth of each layer, from back to front. The render reads them by itself, as a depth belongs to a picture and not to
/// the lens.
pub const LAYER_PARAMS: [ParamDef; 8] = [
    layer_depth("layer1Depth", "Layer 1 Depth"),
    layer_depth("layer2Depth", "Layer 2 Depth"),
    layer_depth("layer3Depth", "Layer 3 Depth"),
    layer_depth("layer4Depth", "Layer 4 Depth"),
    layer_depth("layer5Depth", "Layer 5 Depth"),
    layer_depth("layer6Depth", "Layer 6 Depth"),
    layer_depth("layer7Depth", "Layer 7 Depth"),
    layer_depth("layer8Depth", "Layer 8 Depth"),
];

/// The row of the depth of one layer.
const fn layer_depth(name: &'static str, label: &'static str) -> ParamDef {
    ParamDef {
        name,
        label,
        hint: "Depth of the whole layer, read as Math says. Only used when no depth map is connected to the layer. It sets the blur, and not what lies in front: a higher layer always does",
        kind: ParamKind::Double {
            min: -1_000_000.0,
            max: 1_000_000.0,
            default: 0.0,
        },
        group: "layers",
        apply: |_, _| {},
    }
}
