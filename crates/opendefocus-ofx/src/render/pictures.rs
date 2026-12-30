//! The pictures of a render, from back to front: which inputs are connected, the frame that they cover together, and
//! their images and depths. OpenDefocus has one picture, `OpenDefocusLayered` up to eight.

use opendefocus::Layer;

use super::{
    Array2, COMPONENTS_ALPHA, COMPONENTS_RGBA, DefocusMode, HostSuites, Image, InputEncoding,
    OFX_IMAGE_CLIP_PROP_CONNECTED, OfxImageClipHandle, OfxImageEffectHandle, OfxPropertySetHandle,
    OfxTime, Outcome, PixelMap, Props, Rect, Settings, check_format, check_image, clip_handles,
    clip_region_of_definition, fail, fetch_image, intersect, is_unpremultiplied,
    read_window_padded, rect_text, s,
};
use crate::layers::{PictureInput, PluginKind};
use crate::params::param_handle;
use crate::suites::param_get_f64;

/// The clips of one picture that is connected.
#[derive(Clone, Copy)]
pub(super) struct PictureClips {
    /// Names of the inputs.
    pub(super) input: PictureInput,
    /// Clip with the image.
    pub(super) image: OfxImageClipHandle,
    /// Properties of that clip.
    pub(super) image_props: OfxPropertySetHandle,
    /// Clip with the depth map, when one is connected.
    pub(super) depth: Option<OfxImageClipHandle>,
}

/// Where the depth of a picture comes from.
#[derive(Clone, Copy)]
pub(super) enum DepthInput {
    /// The render reads no depth.
    Unused,
    /// A depth map.
    Map(OfxImageClipHandle),
    /// One depth for the whole picture.
    Value(f32),
}

/// A picture whose image was asked from the host.
pub(super) struct FetchedPicture<'a> {
    /// The clips of the picture.
    pub(super) clips: PictureClips,
    /// Where its depth comes from.
    pub(super) depth: DepthInput,
    /// Pixels in which the picture is defined. It is empty elsewhere.
    pub(super) rod: Rect,
    /// The image. A host may have none for a layer that lies outside of what is rendered.
    pub(super) image: Outcome<Image<'a>>,
}

/// A picture that is ready to be read.
pub(super) struct Picture<'a> {
    /// Name of the image input.
    name: &'static str,
    /// See [`FetchedPicture::rod`].
    pub(super) rod: Rect,
    /// The image.
    image: Image<'a>,
    /// Whether its colours still have to be multiplied by its alpha.
    unpremultiplied: bool,
    /// The depth map, or the depth of the whole picture, or neither when the render reads no depth.
    depth: Option<PictureDepth<'a>>,
}

/// The depth of a picture.
enum PictureDepth<'a> {
    /// A depth map with its number of channels.
    Map(Image<'a>, usize),
    /// One depth for the whole picture.
    Value(f32),
}

/// Returns whether the host reports the clip with the properties `props` as connected.
pub(super) fn is_connected(suites: &HostSuites, props: OfxPropertySetHandle) -> Outcome<bool> {
    Ok(Props::new(props, suites.property).get_int(OFX_IMAGE_CLIP_PROP_CONNECTED, 0)? != 0)
}

/// Returns the pictures of the effect that the plugin `kind` renders, from back to front. Unconnected layers are left
/// out.
///
/// # Errors
///
/// Fails when the host rejects a clip, or when no layer is connected.
pub(super) fn connected_pictures(
    suites: &HostSuites,
    effect: OfxImageEffectHandle,
    kind: PluginKind,
) -> Outcome<Vec<PictureClips>> {
    let mut pictures = Vec::new();
    for &input in kind.pictures() {
        let (image, image_props) = clip_handles(suites, effect, input.image)?;
        if kind.images_are_optional() && !is_connected(suites, image_props)? {
            continue;
        }
        let (depth, depth_props) = clip_handles(suites, effect, input.depth)?;
        pictures.push(PictureClips {
            input,
            image,
            image_props,
            depth: is_connected(suites, depth_props)?.then_some(depth),
        });
    }
    if pictures.is_empty() {
        return fail("no layer is connected");
    }
    Ok(pictures)
}

/// Returns the region in which any of the `pictures` is defined, in canonical coordinates.
///
/// # Errors
///
/// Fails when there is no picture, or the host does not know the region of one.
pub(super) fn frame_region(
    suites: &HostSuites,
    pictures: &[PictureClips],
    time: OfxTime,
) -> Outcome<[f64; 4]> {
    let mut frame: Option<[f64; 4]> = None;
    for picture in pictures {
        let [x1, y1, x2, y2] = clip_region_of_definition(suites, picture.image, time)?;
        frame = Some(frame.map_or([x1, y1, x2, y2], |all| {
            [
                all[0].min(x1),
                all[1].min(y1),
                all[2].max(x2),
                all[3].max(y2),
            ]
        }));
    }
    frame.map_or_else(|| fail("there is no picture"), Ok)
}

/// Makes `settings` a 2D defocus when no picture can have a depth: nothing is connected to the Depth input of
/// OpenDefocus. The layers of `OpenDefocusLayered` always have a depth of their own.
pub(super) fn defocus_without_depth(settings: &mut Settings, pictures: &[PictureClips]) {
    let has_depth =
        |picture: &PictureClips| picture.depth.is_some() || picture.input.depth_param.is_some();
    if !pictures.iter().any(has_depth) {
        settings.defocus.defocus_mode = DefocusMode::Twod as i32;
    }
}

impl PictureClips {
    /// Returns where the depth comes from. `needed` tells whether the render reads any.
    ///
    /// # Errors
    ///
    /// Fails when the host rejects the parameter with the depth of the picture.
    pub(super) fn depth_input(
        &self,
        suites: &HostSuites,
        effect: OfxImageEffectHandle,
        needed: bool,
        time: OfxTime,
    ) -> Outcome<DepthInput> {
        match (needed, self.depth, self.input.depth_param) {
            (false, _, _) | (true, None, None) => Ok(DepthInput::Unused),
            (true, Some(map), _) => Ok(DepthInput::Map(map)),
            (true, None, Some(param)) => {
                let mut param_set = core::ptr::null_mut();
                // SAFETY: `effect` is the handle of this action; `param_set` is an out pointer.
                crate::suites::check(unsafe {
                    (suites.image_effect.getParamSet)(effect, &raw mut param_set)
                })?;
                // SAFETY: `param_set` was just returned by the host for this effect.
                let param = unsafe { param_handle(suites, param_set, param) }?;
                Ok(DepthInput::Value(param_get_f64(param, time)? as f32))
            }
        }
    }

    /// Asks the host for the image. `map` converts the region of a layer to pixels.
    ///
    /// # Errors
    ///
    /// Fails when the only picture has no image, or the host does not know the region of a layer.
    pub(super) fn fetch(
        self,
        suites: &HostSuites,
        depth: DepthInput,
        time: OfxTime,
        map: PixelMap,
        kind: PluginKind,
    ) -> Outcome<FetchedPicture<'_>> {
        let image = fetch_image(suites, self.image, time, name(self.input.image));
        let (rod, image) = match kind {
            PluginKind::Single => {
                let image = image?;
                (image.region_of_definition, Ok(image))
            }
            PluginKind::Layered => {
                let region = clip_region_of_definition(suites, self.image, time)?;
                (map.to_pixels(region), image)
            }
        };
        Ok(FetchedPicture {
            clips: self,
            depth,
            rod,
            image,
        })
    }
}

impl<'a> FetchedPicture<'a> {
    /// Name of the image input.
    pub(super) fn name(&self) -> &'static str {
        name(self.clips.input.image)
    }

    /// Describes the regions of the picture for messages.
    pub(super) fn regions_text(&self) -> String {
        let (name, rod) = (name(self.clips.input.image), rect_text(self.rod));
        let bounds = self
            .image
            .as_ref()
            .map_or_else(|_| "missing".to_owned(), |image| rect_text(image.bounds));
        format!(", {name} region of definition {rod}, {name} bounds {bounds}")
    }

    /// Checks the image, which must cover its part of `window`, and fetches the depth map.
    ///
    /// # Errors
    ///
    /// Fails when the host has no image or depth map, or one of the wrong format.
    pub(super) fn prepare(
        self,
        suites: &'a HostSuites,
        time: OfxTime,
        window: Rect,
    ) -> Outcome<Picture<'a>> {
        let image = self.image?;
        let input = self.clips.input;
        let seen = intersect(window, self.rod);
        if seen.width() > 0 && seen.height() > 0 {
            check_image(&image, name(input.image), seen, &[COMPONENTS_RGBA])?;
        } else {
            check_format(&image, name(input.image), &[COMPONENTS_RGBA])?;
        }
        let unpremultiplied =
            is_unpremultiplied(&image, self.clips.image_props, name(input.image))?;
        let depth = match self.depth {
            DepthInput::Unused => None,
            DepthInput::Value(value) => Some(PictureDepth::Value(value)),
            DepthInput::Map(clip) => {
                let map = fetch_image(suites, clip, time, name(input.depth))?;
                // The map need not cover the window: pixels outside its bounds read as zero.
                let channels = check_format(
                    &map,
                    name(input.depth),
                    &[COMPONENTS_RGBA, COMPONENTS_ALPHA],
                )?;
                Some(PictureDepth::Map(map, channels))
            }
        };
        Ok(Picture {
            name: name(input.image),
            rod: self.rod,
            image,
            unpremultiplied,
            depth,
        })
    }
}

impl Picture<'_> {
    /// Returns `request` without the sides for which the host delivered less of the picture than it is defined for. The
    /// edge of what arrived is then the edge of the frame; transparent black would draw a dark border instead.
    ///
    /// # Errors
    ///
    /// Fails when `window` needs pixels that did not arrive.
    pub(super) fn limit(&self, request: Rect, window: Rect) -> Outcome<Rect> {
        let (rod, bounds) = (self.rod, self.image.bounds);
        let low =
            |side: i32, bound: i32, rod: i32| if bound > rod { side.max(bound) } else { side };
        let high =
            |side: i32, bound: i32, rod: i32| if bound < rod { side.min(bound) } else { side };
        let limited = Rect {
            x1: low(request.x1, bounds.x1, rod.x1),
            y1: low(request.y1, bounds.y1, rod.y1),
            x2: high(request.x2, bounds.x2, rod.x2),
            y2: high(request.y2, bounds.y2, rod.y2),
        };
        if limited.contains(window) {
            Ok(limited)
        } else {
            fail(format!(
                "{} image bounds do not cover the requested region",
                self.name
            ))
        }
    }

    /// Reads the pixels of `request`, in linear premultiplied light. The picture is empty where it is not defined.
    pub(super) fn read(&self, request: Rect, encoding: InputEncoding) -> Layer {
        // SAFETY: the image was fetched in this action and is RGBA, and only the part of the request inside its bounds is
        // read.
        let mut image = unsafe { read_window_padded(&self.image, request, 4) };
        encoding.decode_image(&mut image, self.unpremultiplied);
        let depth = self.depth.as_ref().map(|depth| match depth {
            // The first channel is used verbatim, like the CLI `--depth` input.
            PictureDepth::Map(map, channels) => {
                // SAFETY: as above, with the channels that the format check returned.
                let values = unsafe { read_window_padded(map, request, *channels) };
                values.slice(s![.., .., 0]).to_owned()
            }
            PictureDepth::Value(value) => {
                Array2::from_elem((request.height(), request.width()), *value)
            }
        });
        Layer { image, depth }
    }
}

/// Returns whether the rectangles share a pixel.
pub(super) fn overlaps(one: Rect, other: Rect) -> bool {
    let shared = intersect(one, other);
    shared.width() > 0 && shared.height() > 0
}

/// Returns the name of an input for messages. The names are ASCII, so none is lost.
fn name(input: &'static core::ffi::CStr) -> &'static str {
    input.to_str().unwrap_or_default()
}
