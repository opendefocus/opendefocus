//! Position in the image field of the lens: distances from the lens centre in physical (pixel aspect corrected) pixels,
//! which the effects that grow towards the corners share.
use crate::datamodel::Settings;

/// Lens centre and frame that distances in the image field are measured in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LensField {
    /// Lens centre in full-frame pixels, where the pixel centre of column `x` is `x + 0.5`.
    pub(crate) centre: [f32; 2],
    /// Frame size in pixels.
    resolution: [f32; 2],
    /// Factors from pixel offsets (x, y) to physical offsets, at least 1.
    pub(crate) aspect: [f32; 2],
}

impl LensField {
    /// Returns the field of the frame that `settings` describe.
    pub(crate) fn new(settings: &Settings) -> Self {
        let resolution = &settings.render.resolution;
        let (width, height) = (resolution.x as f32, resolution.y as f32);
        let centre = &settings.render.center;
        let pixel_aspect = settings.defocus.circle_of_confusion.pixel_aspect;
        Self {
            // A zero centre means the frame centre, as the hosts and the CLI default it.
            centre: if centre.x == 0.0 && centre.y == 0.0 {
                [width * 0.5, height * 0.5]
            } else {
                [centre.x, centre.y]
            },
            resolution: [width, height],
            aspect: [pixel_aspect.max(1.0), (1.0 / pixel_aspect).max(1.0)],
        }
    }

    /// Half the physical frame diagonal: the field height of 1. At least one pixel, also for an empty frame.
    pub(crate) fn half_diagonal(&self) -> f32 {
        let diagonal =
            (self.resolution[0] * self.aspect[0]).hypot(self.resolution[1] * self.aspect[1]);
        (diagonal * 0.5).max(1.0)
    }

    /// Field height of the farthest frame corner: 1 for a centred lens, up to 2 for a centre inside the frame.
    pub(crate) fn largest_height(&self) -> f32 {
        let far = |axis: usize| {
            self.centre[axis].max(self.resolution[axis] - self.centre[axis]) * self.aspect[axis]
        };
        far(0).hypot(far(1)) / self.half_diagonal()
    }

    /// Physical distances from the lens centre to the two ends of the frame along x and y, over the half diagonal.
    pub(crate) fn edges(&self) -> [[f32; 2]; 2] {
        std::array::from_fn(|axis| {
            [0.0, self.resolution[axis]]
                .map(|end| (end - self.centre[axis]) * self.aspect[axis] / self.half_diagonal())
        })
    }
}
