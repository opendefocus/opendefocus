//! The draft on screen: a small picture stretched over its region, which tiles of the full-size render replace.

use eframe::egui::{self, TextureHandle};
use opendefocus::datamodel::IVector4;

/// A draft, shown over the result until the full-size render is complete.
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

    /// Paints the draft over `result`, which fills `rect`, and the finished parts of the result over the draft.
    pub(crate) fn paint(&self, ui: &egui::Ui, result: &TextureHandle, rect: egui::Rect) {
        let size = result.resolution_vec2();
        let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
        let on_screen = |share: egui::Rect| {
            egui::Rect::from_min_max(
                rect.min + share.min.to_vec2() * rect.size(),
                rect.min + share.max.to_vec2() * rect.size(),
            )
        };
        painter.image(
            self.texture.id(),
            on_screen(share_of(&self.region, size)),
            whole,
            egui::Color32::WHITE,
        );
        for region in &self.replaced {
            let share = share_of(region, size);
            painter.image(result.id(), on_screen(share), share, egui::Color32::WHITE);
        }
    }
}

/// Returns the place of `region` in an image of `size`, as shares of its sides.
fn share_of(region: &IVector4, size: egui::Vec2) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(region.x as f32 / size.x, region.y as f32 / size.y),
        egui::pos2(region.z as f32 / size.x, region.w as f32 / size.y),
    )
}
