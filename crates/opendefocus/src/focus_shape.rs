//! Shape of the plane of focus: field curvature bends it into a bowl and focus tilt lets it lean, which move the CoC by the
//! square of the distance from the lens centre and by the distance along one direction.
use crate::{
    datamodel::{Settings, defocus::DefocusMode},
    lens_field::LensField,
};
#[cfg(feature = "wgpu")]
use ndarray::Array2;

/// Plane of focus planned for a frame that is not flat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FocusShape {
    /// Lens centre and frame.
    field: LensField,
    /// CoC in render pixels that a frame corner loses to field curvature with a centred lens, signed.
    corner: f32,
    /// CoC in render pixels that focus tilt takes per half frame diagonal to the right and down, signed.
    tilt: [f32; 2],
}

impl FocusShape {
    /// Plans the effects for `settings`, or `None` when they are off or move nothing. The amounts scale as the size of the
    /// defocus does: with the size multiplier, the proxy and the pixel aspect.
    pub(crate) fn new(settings: &Settings) -> Option<Self> {
        let defocus = &settings.defocus;
        let scale = defocus.circle_of_confusion.pixel_aspect
            * defocus.size_multiplier.max(0.0)
            * defocus.proxy_scale();
        let curvature = &settings.non_uniform.field_curvature;
        let corner = if curvature.enable {
            curvature.amount * scale
        } else {
            0.0
        };
        let tilt = &settings.non_uniform.focus_tilt;
        let lean = if tilt.enable {
            tilt.amount * scale
        } else {
            0.0
        };
        let (sine, cosine) = tilt.angle.to_radians().sin_cos();
        (corner != 0.0 || lean != 0.0).then(|| Self {
            field: LensField::new(settings),
            corner,
            // Rows run down, and the angle turns counterclockwise.
            tilt: [lean * cosine, -lean * sine],
        })
    }

    /// Returns the CoC that the pixel at (`x`, `y`) loses, from its position in the full frame.
    #[cfg(feature = "wgpu")]
    fn offset(&self, x: f32, y: f32) -> f32 {
        let LensField { centre, aspect, .. } = self.field;
        let across = (x + 0.5 - centre[0]) * aspect[0];
        let down = (y + 0.5 - centre[1]) * aspect[1];
        let half = self.field.half_diagonal();
        self.corner * (across * across + down * down) / half.powi(2)
            + (self.tilt[0] * across + self.tilt[1] * down) / half
    }

    /// Returns the least and the most CoC that a pixel of the frame loses. The two axes add up, so each is bounded by its
    /// ends and, between them, by the point where curvature and tilt balance.
    fn extremes(&self) -> [f32; 2] {
        let mut total = [0.0_f32; 2];
        for (axis, ends) in self.field.edges().into_iter().enumerate() {
            let lost = |at: f32| (self.corner * at + self.tilt[axis]) * at;
            let balance = if self.corner == 0.0 {
                ends[0]
            } else {
                (-0.5 * self.tilt[axis] / self.corner).clamp(ends[0], ends[1])
            };
            let values = [lost(ends[0]), lost(ends[1]), lost(balance)];
            total[0] += values.into_iter().fold(f32::INFINITY, f32::min);
            total[1] += values.into_iter().fold(f32::NEG_INFINITY, f32::max);
        }
        total
    }

    /// Returns the largest change of the CoC in the frame, without its sign.
    #[cfg(feature = "wgpu")]
    pub(crate) fn largest_change(&self) -> f32 {
        self.extremes()
            .into_iter()
            .fold(0.0, |most, lost| most.max(lost.abs()))
    }

    /// Shapes the focus of `coc`, whose first pixel is at `origin` (x, y) in the full frame.
    #[cfg(feature = "wgpu")]
    pub(crate) fn apply(&self, coc: &mut Array2<f32>, origin: [i32; 2]) {
        let width = coc.ncols();
        let bend = |index: usize, value: &mut f32| {
            let (row, column) = (index / width, index % width);
            *value -= self.offset(
                (origin[0] + column as i32) as f32,
                (origin[1] + row as i32) as f32,
            );
        };
        match coc.as_slice_mut() {
            Some(values) => crate::parallel::fill_bands(values, width.max(1), |start, band| {
                for (index, value) in band.iter_mut().enumerate() {
                    bend(start + index, value);
                }
            }),
            None => coc
                .iter_mut()
                .enumerate()
                .for_each(|(index, value)| bend(index, value)),
        }
    }
}

/// Returns the largest CoC radius in pixels that `settings` allow. In Depth mode it is the maximum size, which also
/// limits the shaped focus. In 2D mode it is the size, or more where the shape of the focus enlarges the blur.
pub(crate) fn largest_radius(settings: &Settings) -> f32 {
    let size = settings.defocus.get_current_max_size();
    if settings.defocus.defocus_mode() != DefocusMode::Twod {
        return size;
    }
    FocusShape::new(settings).map_or(size, |shape| {
        shape
            .extremes()
            .into_iter()
            .fold(size, |largest, lost| largest.max((size - lost).abs()))
    })
}

#[cfg(all(test, feature = "wgpu"))]
/// Tests of the CoC offset and of the largest radius.
mod tests;
