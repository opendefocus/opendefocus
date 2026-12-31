//! Smaller copies of the inputs, and the settings that render the same picture from them.

use ndarray::{Array2, Array3};
use opendefocus::datamodel::{Settings, UVector2};

/// The image and depth at a reduced size.
pub(super) struct Level {
    /// Image as height x width x 4 RGBA.
    pub(super) image: Array3<f32>,
    /// Depth map of the same size, in the units of the original.
    pub(super) depth: Option<Array2<f32>>,
}

/// Copies of the inputs at 1/2, 1/4 and so on, made when a draft first needs them.
#[derive(Default)]
pub(super) struct Drafts {
    /// The copies, each half the size of the one before.
    levels: Vec<Level>,
}

impl Drafts {
    /// Drops the copies, after the image or the depth changed.
    pub(super) fn clear(&mut self) {
        self.levels.clear();
    }

    /// Returns the inputs at a `factor` smaller size, a power of two of at least 2.
    pub(super) fn level(
        &mut self,
        image: &Array3<f32>,
        depth: Option<&Array2<f32>>,
        factor: usize,
    ) -> &Level {
        let index = factor.max(2).ilog2() as usize - 1;
        while self.levels.len() <= index {
            let next = match self.levels.last() {
                Some(level) => halve(&level.image, level.depth.as_ref()),
                None => halve(image, depth),
            };
            self.levels.push(next);
        }
        &self.levels[index]
    }
}

/// Averages each 2x2 block of `image`. An odd last row or column repeats.
///
/// The depth of a block is that of its brightest pixel: a light keeps its own blur, and the edge of an object gets no
/// depth in between, where there is nothing.
fn halve(image: &Array3<f32>, depth: Option<&Array2<f32>>) -> Level {
    let (height, width, channels) = image.dim();
    let size = (height.div_ceil(2), width.div_ceil(2));
    let mut half = Array3::zeros((size.0, size.1, channels));
    let mut half_depth = depth.map(|_| Array2::zeros(size));
    for y in 0..size.0 {
        for x in 0..size.1 {
            let mut brightest = (f32::NEG_INFINITY, (0, 0));
            for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let source = ((2 * y + dy).min(height - 1), (2 * x + dx).min(width - 1));
                let mut light = 0.0;
                for channel in 0..channels {
                    let value = image[[source.0, source.1, channel]];
                    half[[y, x, channel]] += 0.25 * value;
                    light += if channel < 3 { value } else { 0.0 };
                }
                if light > brightest.0 {
                    brightest = (light, source);
                }
            }
            if let (Some(half_depth), Some(depth)) = (&mut half_depth, depth) {
                half_depth[[y, x]] = depth[brightest.1];
            }
        }
    }
    Level {
        image: half,
        depth: half_depth,
    }
}

/// Returns `settings` for a frame of `width` by `height` pixels that is `factor` times smaller than the original.
pub(super) fn draft_settings(
    settings: &Settings,
    factor: usize,
    (width, height): (usize, usize),
) -> Settings {
    let scale = 1.0 / factor as f32;
    let mut draft = settings.clone();
    draft.defocus.proxy_scale = Some(settings.defocus.proxy_scale.unwrap_or(1.0) * scale);
    draft.render.resolution = UVector2 {
        x: width as u32,
        y: height as u32,
    };
    draft.render.center.x *= scale;
    draft.render.center.y *= scale;
    // A camera with a resolution of its own gives its blur in pixels of that resolution.
    if !settings.defocus.use_camera_focal
        && let Some(camera) = &mut draft.defocus.circle_of_confusion.camera_data
    {
        camera.resolution.width = camera.resolution.width.div_ceil(factor as u32);
        camera.resolution.height = camera.resolution.height.div_ceil(factor as u32);
    }
    draft
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that colours are averaged while the depth stays one that exists, from the brightest pixel.
    #[test]
    fn halving_averages_colour_and_keeps_the_depth_of_the_light() {
        let mut image = Array3::zeros((2, 3, 4));
        image[[1, 0, 0]] = 8.0;
        image[[0, 2, 1]] = 1.0;
        let depth =
            Array2::from_shape_vec((2, 3), vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).expect("six values");
        let half = halve(&image, Some(&depth));
        assert_eq!(half.image.dim(), (1, 2, 4));
        assert_eq!(half.image[[0, 0, 0]], 2.0);
        // The last column has no neighbour, so it counts twice.
        assert_eq!(half.image[[0, 1, 1]], 0.5);
        assert_eq!(
            half.depth.expect("a depth").as_slice(),
            Some(&[4.0, 3.0][..])
        );
    }

    /// Checks that every level is half the size of the one before, and that a cleared one is made again.
    #[test]
    fn levels_halve_and_follow_new_inputs() {
        let mut drafts = Drafts::default();
        let image = Array3::ones((9, 16, 4));
        assert_eq!(drafts.level(&image, None, 4).image.dim(), (3, 4, 4));
        assert_eq!(drafts.level(&image, None, 2).image.dim(), (5, 8, 4));
        assert_eq!(drafts.levels.len(), 2);
        drafts.clear();
        let image = Array3::zeros((4, 4, 4));
        assert_eq!(
            drafts.level(&image, None, 2).image,
            Array3::<f32>::zeros((2, 2, 4))
        );
    }

    /// Checks that everything measured in pixels shrinks with the frame.
    #[test]
    fn draft_settings_shrink_the_blur_and_the_lens_centre() {
        let mut settings = Settings::default();
        settings.defocus.circle_of_confusion.size = 40.0;
        settings.render.center.x = 960.0;
        settings.render.center.y = 540.0;
        let draft = draft_settings(&settings, 4, (480, 270));
        assert_eq!(draft.defocus.get_size(), 10.0);
        assert_eq!(
            (draft.render.center.x, draft.render.center.y),
            (240.0, 135.0)
        );
        assert_eq!(
            (draft.render.resolution.x, draft.render.resolution.y),
            (480, 270)
        );
    }
}
