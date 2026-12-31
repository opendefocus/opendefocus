//! The draft on screen: a small picture stretched over its region, until tiles of the full-size render replace it.

use eframe::egui::{self, TextureHandle};
use opendefocus::datamodel::IVector4;

/// A draft, shown in the place of the result until the full-size render is complete.
pub(crate) struct DraftPicture {
    /// The picture at its reduced size.
    texture: TextureHandle,
    /// Part of the image that it covers. It can end a few pixels outside the image.
    region: IVector4,
    /// Parts for which the result already holds the full-size render.
    replaced: Vec<IVector4>,
}

impl DraftPicture {
    /// Shows `preview` over `region`, in the texture of the `previous` draft when there is one.
    pub(crate) fn new(
        ctx: &egui::Context,
        previous: Option<Self>,
        preview: egui::ColorImage,
        region: IVector4,
    ) -> Self {
        let options = egui::TextureOptions::LINEAR;
        let texture = if let Some(Self { mut texture, .. }) = previous {
            texture.set(preview, options);
            texture
        } else {
            ctx.load_texture("draft", preview, options)
        };
        Self {
            texture,
            region,
            replaced: Vec::new(),
        }
    }

    /// Notes that the result holds the full-size render of `region`.
    pub(crate) fn replace(&mut self, region: IVector4) {
        self.replaced.push(region);
    }

    /// Paints `result`, which fills `rect`, with the draft in the place of what it does not hold yet.
    ///
    /// Every pixel shows one of the two: where a picture is transparent, the other would shine through it.
    pub(crate) fn paint(&self, ui: &egui::Ui, result: &TextureHandle, rect: egui::Rect) {
        let [width, height] = result.resolution();
        let image = IVector4 {
            x: 0,
            y: 0,
            z: width as i32,
            w: height as i32,
        };
        let on_screen = |region: &IVector4| {
            let scale = rect.size() / result.resolution_vec2();
            egui::Rect::from_min_max(
                rect.min + egui::vec2(region.x as f32, region.y as f32) * scale,
                rect.min + egui::vec2(region.z as f32, region.w as f32) * scale,
            )
        };
        // Pictures are painted whole and clipped, as clips that share an edge neither overlap nor leave a gap.
        let paint = |texture: &TextureHandle, place: egui::Rect, parts: &[IVector4]| {
            let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            for part in parts {
                let clip = ui.clip_rect().intersect(on_screen(part));
                if clip.is_positive() {
                    let painter = ui.painter().with_clip_rect(clip);
                    painter.image(texture.id(), place, whole, egui::Color32::WHITE);
                }
            }
        };
        let draft = without(vec![overlap(&self.region, &image)], &self.replaced);
        paint(result, rect, &without(vec![image], &draft));
        paint(&self.texture, on_screen(&self.region), &draft);
    }
}

/// Returns the part that `a` and `b` share, which is empty when they lie apart.
fn overlap(a: &IVector4, b: &IVector4) -> IVector4 {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    IVector4 {
        x,
        y,
        z: a.z.min(b.z).max(x),
        w: a.w.min(b.w).max(y),
    }
}

/// Returns what is left of `parts` without `holes`, as rectangles that do not overlap when `parts` do not.
fn without(parts: Vec<IVector4>, holes: &[IVector4]) -> Vec<IVector4> {
    holes.iter().fold(parts, |parts, hole| {
        parts
            .iter()
            .flat_map(|part| {
                let hole = overlap(hole, part);
                if hole.x >= hole.z || hole.y >= hole.w {
                    return vec![*part];
                }
                let beside = IVector4 {
                    y: hole.y,
                    w: hole.w,
                    ..*part
                };
                let around = [
                    IVector4 { w: hole.y, ..*part },
                    IVector4 { y: hole.w, ..*part },
                    IVector4 {
                        z: hole.x,
                        ..beside
                    },
                    IVector4 {
                        x: hole.z,
                        ..beside
                    },
                ];
                around
                    .into_iter()
                    .filter(|part| part.x < part.z && part.y < part.w)
                    .collect()
            })
            .collect()
    })
}
