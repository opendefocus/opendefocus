//! Pixel geometry for the render path: integer rectangles, the padded source request, the mapping
//! between canonical and pixel coordinates, and the renderer's frame coordinates.

use super::{
    HostSuites, IVector4, OFX_IMAGE_CLIP_PROP_FORMAT, OFX_IMAGE_EFFECT_PROP_PROJECT_OFFSET,
    OFX_IMAGE_EFFECT_PROP_PROJECT_SIZE, OFX_IMAGE_EFFECT_PROP_RENDER_SCALE,
    OFX_IMAGE_PROP_PIXEL_ASPECT_RATIO, OfxImageEffectHandle, OfxPropertySetHandle, Props, Settings,
    UVector2, Vector2, effect_props,
};

/// Inclusive-exclusive pixel rectangle in OFX coordinates (x1, y1, x2, y2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rect {
    /// Left edge, inclusive.
    pub(super) x1: i32,
    /// Bottom edge, inclusive; OFX rows run bottom-up.
    pub(super) y1: i32,
    /// Right edge, exclusive.
    pub(super) x2: i32,
    /// Top edge, exclusive.
    pub(super) y2: i32,
}

impl Rect {
    /// Builds a rectangle from `[x1, y1, x2, y2]`, the order the OFX properties use.
    pub(super) fn from_ints(values: [i32; 4]) -> Self {
        Self {
            x1: values[0],
            y1: values[1],
            x2: values[2],
            y2: values[3],
        }
    }

    /// Width in pixels; `0` for an empty or inverted rectangle.
    pub(super) fn width(self) -> usize {
        (self.x2 - self.x1).max(0) as usize
    }

    /// Height in pixels; `0` for an empty or inverted rectangle.
    pub(super) fn height(self) -> usize {
        (self.y2 - self.y1).max(0) as usize
    }

    /// True when `other` lies entirely inside `self`, edges included.
    pub(super) fn contains(self, other: Rect) -> bool {
        self.x1 <= other.x1 && self.y1 <= other.y1 && self.x2 >= other.x2 && self.y2 >= other.y2
    }
}

/// True when the settings can read Source pixels beyond the padded window. Astigmatism folds
/// remote aperture coordinates back into the support, and a radius halo cannot bound that warp
/// (`adaptive_source_padding` in crates/opendefocus/src/lib.rs; ARCHITECTURE.md,
/// "Astigmatic support can reach remote source chunks"). Such requests cover the whole region.
pub(super) fn reads_remote_source(settings: &Settings) -> bool {
    settings.non_uniform.astigmatism.enable
}

/// The Source rectangle a window needs: the window grown by the renderer's `padding` on every
/// side, clamped to the region of definition `rod`. With `remote` (see [`reads_remote_source`])
/// the whole `rod` is needed, so the support is never cropped.
///
/// A host may deliver less than this. Render then intersects the request with the Source bounds: the
/// edge of what arrived is treated as the edge of the frame, while the lens centre and the frame
/// coordinates stay those of the full frame. Padding with transparent black instead would draw a dark
/// border inside the image. A window that the Source does not cover fails.
pub(super) fn source_request(window: Rect, rod: Rect, padding: u32, remote: bool) -> Rect {
    if remote {
        return rod;
    }
    let padding = i32::try_from(padding).unwrap_or(i32::MAX);
    Rect {
        x1: window.x1.saturating_sub(padding).max(rod.x1),
        y1: window.y1.saturating_sub(padding).max(rod.y1),
        x2: window.x2.saturating_add(padding).min(rod.x2),
        y2: window.y2.saturating_add(padding).min(rod.y2),
    }
}

/// The padding in pixels for [`source_request`]: the renderer's own, and with astigmatism, which
/// can fold support from anywhere in the Source, the larger side of the Source region of
/// definition. The renderer sizes its padding by the frame, which a larger Source exceeds.
pub(super) fn source_padding(renderer_padding: u32, settings: &Settings, rod: Rect) -> u32 {
    let astigmatism = &settings.non_uniform.astigmatism;
    if astigmatism.enable && astigmatism.amount != 0.0 {
        let side = u32::try_from(rod.width().max(rod.height())).unwrap_or(u32::MAX);
        renderer_padding.max(side)
    } else {
        renderer_padding
    }
}

/// An OFX rectangle in the renderer's frame coordinates: the origin is the top-left corner of
/// `rod` and y grows downwards (OFX row `rod.y2 - 1` is the top row).
pub(super) fn top_down(rect: Rect, rod: Rect) -> IVector4 {
    IVector4 {
        x: rect.x1 - rod.x1,
        y: rod.y2 - rect.y2,
        z: rect.x2 - rod.x1,
        w: rod.y2 - rect.y1,
    }
}
/// Maps canonical coordinates to pixels for one action (ofxImageEffect.h, "`CanonicalCoordinates`"
/// and kOfxImageEffectPropRenderScale). The render scale excludes the pixel aspect ratio, so
/// `pixel_x = canonical_x * scale_x / par` and `pixel_y = canonical_y * scale_y`. Image bounds,
/// regions of definition of images, and render windows are already in pixels; only the canonical
/// values from `GetRegionsOfInterest`, clipGetRegionOfDefinition and the `RoI` out-args go through here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PixelMap {
    /// Horizontal render scale from the host.
    pub(super) scale_x: f64,
    /// Vertical render scale from the host.
    pub(super) scale_y: f64,
    /// Pixel aspect ratio of the clip; it divides the horizontal scale only.
    pub(super) par: f64,
}

impl PixelMap {
    /// Rounds canonical (x1, y1, x2, y2) outwards to whole pixels.
    pub(super) fn to_pixels(self, values: [f64; 4]) -> Rect {
        let (x, y) = (self.scale_x / self.par, self.scale_y);
        Rect {
            x1: (values[0] * x).floor() as i32,
            y1: (values[1] * y).floor() as i32,
            x2: (values[2] * x).ceil() as i32,
            y2: (values[3] * y).ceil() as i32,
        }
    }

    /// The canonical (x1, y1, x2, y2) of a pixel rectangle.
    pub(super) fn to_canonical(self, rect: Rect) -> [f64; 4] {
        let (x, y) = (self.par / self.scale_x, 1.0 / self.scale_y);
        [
            f64::from(rect.x1) * x,
            f64::from(rect.y1) * y,
            f64::from(rect.x2) * x,
            f64::from(rect.y2) * y,
        ]
    }
}

/// The host's render scale (kOfxImageEffectPropRenderScale), `(1, 1)` when the host omits it.
pub(super) fn render_scale(in_props: &Props<'_>) -> (f64, f64) {
    // Hosts that do not implement the property render at full scale.
    let scale = |index| {
        in_props
            .get_double(OFX_IMAGE_EFFECT_PROP_RENDER_SCALE, index)
            .unwrap_or(1.0)
    };
    (scale(0), scale(1))
}

/// The pixel aspect ratio of a clip, `1` when the host omits it.
pub(super) fn clip_pixel_aspect(clip_props: OfxPropertySetHandle, suites: &HostSuites) -> f64 {
    Props::new(clip_props, suites.property)
        .get_double(OFX_IMAGE_PROP_PIXEL_ASPECT_RATIO, 0)
        .unwrap_or(1.0)
}
/// The frame the lens effects belong to, in pixels: the Output format where the host reports one
/// (Natron), else the project extent. `None` when the host reports neither.
///
/// The Output format is the frame the viewer shows. The Source format and the project size are not
/// reliable in Natron: behind a Reformat that moves no pixels, both can still report the format
/// from before the Reformat.
pub(super) fn lens_frame(
    suites: &HostSuites,
    effect: OfxImageEffectHandle,
    output_props: OfxPropertySetHandle,
    map: PixelMap,
) -> Option<Rect> {
    format_frame(suites, output_props, map).or_else(|| project_frame(suites, effect, map))
}

/// The clip's format scaled to the render scale. Formats are in pixels, so the pixel aspect ratio
/// does not apply.
fn format_frame(
    suites: &HostSuites,
    clip_props: OfxPropertySetHandle,
    map: PixelMap,
) -> Option<Rect> {
    let props = Props::new(clip_props, suites.property);
    let mut format = [0.0; 4];
    for (index, value) in format.iter_mut().enumerate() {
        let index = i32::try_from(index).ok()?;
        *value = f64::from(props.get_int(OFX_IMAGE_CLIP_PROP_FORMAT, index).ok()?);
    }
    let frame = PixelMap { par: 1.0, ..map }.to_pixels(format);
    (frame.width() > 0 && frame.height() > 0).then_some(frame)
}

/// The project extent in pixels, `None` when the host does not report a usable project size.
fn project_frame(suites: &HostSuites, effect: OfxImageEffectHandle, map: PixelMap) -> Option<Rect> {
    let props = effect_props(suites, effect).ok()?;
    let size = [
        props
            .get_double(OFX_IMAGE_EFFECT_PROP_PROJECT_SIZE, 0)
            .ok()?,
        props
            .get_double(OFX_IMAGE_EFFECT_PROP_PROJECT_SIZE, 1)
            .ok()?,
    ];
    let offset = [
        props
            .get_double(OFX_IMAGE_EFFECT_PROP_PROJECT_OFFSET, 0)
            .ok()?,
        props
            .get_double(OFX_IMAGE_EFFECT_PROP_PROJECT_OFFSET, 1)
            .ok()?,
    ];
    let frame = map.to_pixels([
        offset[0],
        offset[1],
        offset[0] + size[0],
        offset[1] + size[1],
    ]);
    (frame.width() > 0 && frame.height() > 0).then_some(frame)
}

/// Sets the renderer's `resolution` and lens `center` for the frame the lens effects are centred
/// on and scaled to (see `lens_frame`), or the Source region of definition when the host reports
/// none. Returns that frame. The renderer's frame coordinates must be relative to it (see
/// `top_down`), so the centre is always its middle: the renderer also divides screen positions by
/// the centre. A Source larger than the frame therefore has negative coordinates outside it.
pub(super) fn set_frame(settings: &mut Settings, rod: Rect, lens: Option<Rect>) -> Rect {
    let frame = lens.unwrap_or(rod);
    settings.render.resolution = UVector2 {
        x: frame.width() as u32,
        y: frame.height() as u32,
    };
    settings.render.center = Vector2 {
        x: frame.width() as f32 * 0.5,
        y: frame.height() as f32 * 0.5,
    };
    frame
}
/// Formats a rectangle for diagnostics, as `[x1 y1 x2 y2]`.
pub(super) fn rect_text(rect: Rect) -> String {
    format!("[{} {} {} {}]", rect.x1, rect.y1, rect.x2, rect.y2)
}

/// Intersection of two rectangles (possibly empty).
pub(super) fn intersect(a: Rect, b: Rect) -> Rect {
    Rect {
        x1: a.x1.max(b.x1),
        y1: a.y1.max(b.y1),
        x2: a.x2.min(b.x2),
        y2: a.y2.min(b.y2),
    }
}

/// Smallest rectangle around two rectangles.
pub(super) fn cover(a: Rect, b: Rect) -> Rect {
    Rect {
        x1: a.x1.min(b.x1),
        y1: a.y1.min(b.y1),
        x2: a.x2.max(b.x2),
        y2: a.y2.max(b.y2),
    }
}
