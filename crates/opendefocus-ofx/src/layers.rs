//! The two plugins of the library, and the inputs that carry their pictures and depth maps.

use core::ffi::CStr;

use crate::params::LAYER_PARAMS;

/// Name of the input clip that carries the image to defocus.
pub(crate) const CLIP_SOURCE: &CStr = c"Source";
/// Name of the optional clip that carries the depth map.
pub(crate) const CLIP_DEPTH: &CStr = c"Depth";

/// A plugin of the library. Both share their parameters and their render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginKind {
    /// OpenDefocus: one image and its depth map.
    Single,
    /// `OpenDefocusLayered`: several images, each with a depth of its own.
    Layered,
}

/// The inputs of one picture.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PictureInput {
    /// Name of the clip with the image.
    pub(crate) image: &'static CStr,
    /// Name of the clip with its depth map.
    pub(crate) depth: &'static CStr,
    /// Name of the parameter with the depth of the whole picture, used when no map is connected.
    pub(crate) depth_param: Option<&'static str>,
}

/// The picture of OpenDefocus.
const SOURCE: [PictureInput; 1] = [PictureInput {
    image: CLIP_SOURCE,
    depth: CLIP_DEPTH,
    depth_param: None,
}];

/// The layers of `OpenDefocusLayered`, from back to front. Never rename or reorder them: saved projects use the names,
/// and hosts number the inputs in this order.
const LAYERS: [PictureInput; LAYER_PARAMS.len()] = [
    layer(c"Layer1", c"Depth1", 0),
    layer(c"Layer2", c"Depth2", 1),
    layer(c"Layer3", c"Depth3", 2),
    layer(c"Layer4", c"Depth4", 3),
    layer(c"Layer5", c"Depth5", 4),
    layer(c"Layer6", c"Depth6", 5),
    layer(c"Layer7", c"Depth7", 6),
    layer(c"Layer8", c"Depth8", 7),
];

/// The library renders as many layers as the plugin has.
const _: () = assert!(LAYERS.len() == opendefocus::MAX_LAYERS);

/// The inputs of the layer at `index`.
const fn layer(image: &'static CStr, depth: &'static CStr, index: usize) -> PictureInput {
    PictureInput {
        image,
        depth,
        depth_param: Some(LAYER_PARAMS[index].name),
    }
}

impl PluginKind {
    /// The pictures that the plugin takes, from back to front.
    pub(crate) fn pictures(self) -> &'static [PictureInput] {
        match self {
            Self::Single => &SOURCE,
            Self::Layered => &LAYERS,
        }
    }

    /// Whether an image may stay unconnected.
    pub(crate) fn images_are_optional(self) -> bool {
        self == Self::Layered
    }
}
