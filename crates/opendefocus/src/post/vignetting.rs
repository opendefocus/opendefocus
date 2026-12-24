//! Vignetting: the finished image darkens towards the corners, by the distance from the lens centre alone.
use ndarray::ArrayViewMut3;

use super::post_applies;
use crate::{datamodel::Settings, lens_field::LensField};

/// Vignetting planned for a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Vignetting {
    /// Share of the light that a frame corner loses.
    amount: f32,
    /// Field height at which the light starts to fall off.
    start: f32,
    /// Exponent of the fall-off.
    falloff: f32,
    /// Lens centre and frame.
    field: LensField,
}

impl Vignetting {
    /// Plans the effect for `settings`, or `None` when it is off, takes no light, or the render is a setup overlay.
    pub(crate) fn new(settings: &Settings) -> Option<Self> {
        let vignetting = &settings.post.vignetting;
        (vignetting.enable && vignetting.amount > 0.0 && post_applies(settings)).then(|| Self {
            amount: vignetting.amount,
            start: vignetting.start,
            falloff: vignetting.falloff,
            field: LensField::new(settings),
        })
    }

    /// Returns the share of the light that is left at the pixel (`x`, `y`) of the full frame.
    fn gain(&self, x: f32, y: f32) -> f32 {
        let LensField { centre, aspect, .. } = self.field;
        let across = (x + 0.5 - centre[0]) * aspect[0];
        let down = (y + 0.5 - centre[1]) * aspect[1];
        let height = (across * across + down * down).sqrt() / self.field.half_diagonal();
        let along = ((height - self.start) / (1.0 - self.start)).clamp(0.0, 1.0);
        1.0 - self.amount * along.powf(self.falloff)
    }

    /// Darkens the colours of `image` (height, width, channels), whose first pixel is at `origin` (x, y) in the full
    /// frame. A fourth channel is alpha and stays.
    pub(crate) fn apply(&self, image: &mut ArrayViewMut3<'_, f32>, origin: [i32; 2]) {
        let rows = crate::parallel::band_rows(image.dim());
        let bands = image
            .axis_chunks_iter_mut(ndarray::Axis(0), rows)
            .enumerate()
            .map(|(band, mut pixels)| {
                move || {
                    for (row, mut line) in pixels.outer_iter_mut().enumerate() {
                        let y = (origin[1] as f32) + (band * rows + row) as f32;
                        for (column, mut pixel) in line.outer_iter_mut().enumerate() {
                            let gain = self.gain(origin[0] as f32 + column as f32, y);
                            pixel.iter_mut().take(3).for_each(|value| *value *= gain);
                        }
                    }
                }
            })
            .collect();
        crate::parallel::run_all(bands);
    }
}

#[cfg(test)]
/// Tests of the gain over the frame, in regions and proxies.
mod tests {
    use super::*;
    use crate::datamodel::{UVector2, Vector2, render::ResultMode};
    use ndarray::{Array3, s};

    /// Settings of a 1920x1080 frame, `proxy` times the full size, with the lens centre at the share `centre` of it.
    fn settings(proxy: f32, centre: [f32; 2]) -> Settings {
        let mut settings = Settings::default();
        let (width, height) = (1920.0 * proxy, 1080.0 * proxy);
        settings.render.resolution = UVector2 {
            x: width as u32,
            y: height as u32,
        };
        settings.render.center = Vector2 {
            x: width * centre[0],
            y: height * centre[1],
        };
        settings.post.vignetting.enable = true;
        settings.post.vignetting.amount = 0.8;
        settings.post.vignetting.start = 0.25;
        settings.post.vignetting.falloff = 1.5;
        settings
    }

    /// Returns a frame of 2 with alpha 0.5 over the region from `origin` with `size` (width, height), darkened.
    fn darkened(settings: &Settings, origin: [i32; 2], size: [usize; 2]) -> Array3<f32> {
        let mut image =
            Array3::from_shape_fn(
                (size[1], size[0], 4),
                |(_, _, channel)| {
                    if channel == 3 { 0.5 } else { 2.0 }
                },
            );
        Vignetting::new(settings)
            .unwrap()
            .apply(&mut image.view_mut(), origin);
        image
    }

    #[test]
    /// Verifies the gain on a flat field: all light up to the start, the formula in between, the amount in the corners
    /// and no less beyond them, with alpha unchanged.
    fn a_flat_field_follows_the_formula() {
        for centre in [[0.5, 0.5], [0.25, 0.6]] {
            let image = darkened(&settings(1.0, centre), [0, 0], [1920, 1080]);
            for (x, y) in [(0, 0), (960, 540), (1100, 600), (1919, 1079), (300, 900)] {
                let across = x as f32 + 0.5 - 1920.0 * centre[0];
                let down = y as f32 + 0.5 - 1080.0 * centre[1];
                let height = across.hypot(down) / (1920.0f32.hypot(1080.0) * 0.5);
                let along = ((height - 0.25) / 0.75).clamp(0.0, 1.0);
                let expected = 2.0 * (1.0 - 0.8 * along.powf(1.5));
                for channel in 0..3 {
                    let value = image[[y, x, channel]];
                    assert!(
                        (value - expected).abs() < 1.0e-5,
                        "{centre:?} at {x}, {y}: {value} for {expected}"
                    );
                }
                assert_eq!(image[[y, x, 3]].to_bits(), 0.5f32.to_bits());
            }
        }
        let image = darkened(&settings(1.0, [0.5, 0.5]), [0, 0], [1920, 1080]);
        assert_eq!(image[[540, 960, 0]], 2.0);
        assert!((image[[0, 0, 0]] - 0.4).abs() < 0.01);
    }

    #[test]
    /// Verifies a region equals the same pixels of the full frame, and a proxy or an anamorphic frame darkens alike.
    fn regions_proxies_and_pixel_aspects_match() {
        let full = darkened(&settings(1.0, [0.4, 0.5]), [0, 0], [1920, 1080]);
        let region = darkened(&settings(1.0, [0.4, 0.5]), [1500, 700], [300, 200]);
        assert_eq!(region, full.slice(s![700..900, 1500..1800, ..]));
        let proxy = darkened(&settings(0.5, [0.4, 0.5]), [0, 0], [960, 540]);
        let mut anamorphic = settings(1.0, [0.4, 0.5]);
        anamorphic.render.resolution.x = 960;
        anamorphic.render.center.x *= 0.5;
        anamorphic.defocus.circle_of_confusion.pixel_aspect = 2.0;
        let squeezed = darkened(&anamorphic, [0, 0], [960, 1080]);
        for (x, y) in [(10, 10), (300, 500), (900, 200)] {
            let expected = full[[2 * y, 2 * x, 0]];
            assert!((proxy[[y, x, 0]] - expected).abs() < 5.0e-3);
            assert!((squeezed[[2 * y, x, 0]] - expected).abs() < 5.0e-3);
        }
    }

    #[test]
    /// Verifies nothing is planned when the effect is off, takes no light, or the render is a setup overlay.
    fn nothing_is_planned_without_an_effect() {
        let on = settings(1.0, [0.5, 0.5]);
        let mut off = on.clone();
        off.post.vignetting.enable = false;
        let mut none = on.clone();
        none.post.vignetting.amount = 0.0;
        let mut overlay = on;
        overlay.render.set_result_mode(ResultMode::FocalPlaneSetup);
        for settings in [off, none, overlay] {
            assert!(Vignetting::new(&settings).is_none());
        }
    }
}
