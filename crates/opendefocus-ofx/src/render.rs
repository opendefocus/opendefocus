//! Instance state, the Render action, and the copies between OFX images and arrays.
//!
//! OFX rows run bottom-up (row `y1` is the bottom row) and `rowBytes` may be negative. The
//! renderer works on top-down `(height, width, channels)` arrays, so every copy flips rows.
//! Tiles: `GetRegionsOfInterest` asks for the window grown by the renderer's padding (clamped to
//! the Source region of definition), and Render gives the renderer that padded context with
//! full-frame coordinates, then writes only the window.

use core::ffi::c_void;
use std::ffi::CString;

use ndarray::{Array2, Array3, Axis, s};
use opendefocus::OpenDefocusRenderer;
use opendefocus::datamodel::defocus::DefocusMode;
use opendefocus::datamodel::render::RenderSpecs;
use opendefocus::datamodel::render::{FilterMode, ResultMode};
use opendefocus::datamodel::{IVector4, Settings, UVector2, Vector2};

use crate::camera::read_connected_camera;
use crate::ofx_sys::{
    OFX_IMAGE_CLIP_PROP_CONNECTED, OFX_IMAGE_CLIP_PROP_FORMAT, OFX_IMAGE_CLIP_PROP_ROI_PREFIX,
    OFX_IMAGE_EFFECT_PROP_COMPONENTS, OFX_IMAGE_EFFECT_PROP_PIXEL_DEPTH,
    OFX_IMAGE_EFFECT_PROP_PRE_MULTIPLICATION, OFX_IMAGE_EFFECT_PROP_PROJECT_OFFSET,
    OFX_IMAGE_EFFECT_PROP_PROJECT_SIZE, OFX_IMAGE_EFFECT_PROP_REGION_OF_DEFINITION,
    OFX_IMAGE_EFFECT_PROP_REGION_OF_INTEREST, OFX_IMAGE_EFFECT_PROP_RENDER_SCALE,
    OFX_IMAGE_EFFECT_PROP_RENDER_WINDOW, OFX_IMAGE_OPAQUE, OFX_IMAGE_PRE_MULTIPLIED,
    OFX_IMAGE_PROP_BOUNDS, OFX_IMAGE_PROP_DATA, OFX_IMAGE_PROP_PIXEL_ASPECT_RATIO,
    OFX_IMAGE_PROP_REGION_OF_DEFINITION, OFX_IMAGE_PROP_ROW_BYTES, OFX_IMAGE_UN_PRE_MULTIPLIED,
    OFX_PROP_INSTANCE_DATA, OFX_PROP_TIME, OFX_STAT_FAILED, OFX_STAT_OK, OFX_STAT_REPLY_DEFAULT,
    OfxImageClipHandle, OfxImageEffectHandle, OfxPropertySetHandle, OfxRectD, OfxStatus, OfxTime,
};
use crate::params::read_settings_with_camera;
use crate::plugin::effect_props;
use crate::suites::{
    HostSuites, OfxError, Props, Result as HostResult, c_string, message_error, stored_suites,
};

/// Name of the optional clip that carries the bokeh image for the Image filter type.
const CLIP_BOKEH: &core::ffi::CStr = c"Bokeh";
/// Name of the clip with the dirt on the lens.
const CLIP_LENS_DIRT: &core::ffi::CStr = c"LensDirt";
/// Name of the clip with the map of the water drops.
const CLIP_WATER_MAP: &core::ffi::CStr = c"WaterMap";
/// Name of the output clip the render writes into.
const CLIP_OUTPUT: &core::ffi::CStr = c"Output";

/// Pixel depth the plugin describes and renders: 32-bit float per channel.
const BIT_DEPTH_FLOAT: &str = "OfxBitDepthFloat";
/// Component set for four-channel images with alpha.
const COMPONENTS_RGBA: &str = "OfxImageComponentRGBA";
/// Component set for single-channel alpha images.
const COMPONENTS_ALPHA: &str = "OfxImageComponentAlpha";

mod action;
mod clip;
mod compiling;
mod encoding;
mod failure;
mod geometry;
mod images;
mod instance;
mod pictures;
mod regions;
mod settings;
#[cfg(test)]
mod tests;
mod turn;

pub use action::*;
use clip::{clip_handles, clip_region_of_definition, read_doubles, read_ints, render_window};
use encoding::InputEncoding;
use failure::{Failure, Outcome, fail, report, with_context};
use geometry::{
    PixelMap, Rect, clip_pixel_aspect, cover, intersect, lens_frame, reads_remote_source,
    rect_text, render_scale, set_frame, source_padding, source_request, top_down,
};
use images::{
    Image, check_abort, check_format, check_image, clear_window, fetch_image, is_unpremultiplied,
    read_window, read_window_padded, write_window,
};
pub use instance::*;
use pictures::{
    FetchedPicture, Picture, connected_pictures, defocus_without_depth, frame_region, is_connected,
    overlaps,
};
pub use regions::*;
pub use settings::*;
use turn::{run_until_aborted, take_turn};
