//! Field curvature: the plane of focus is a bowl, which moves the CoC by the square of the distance from the lens centre.
use crate::{
    datamodel::{Settings, defocus::DefocusMode},
    lens_field::LensField,
};
#[cfg(feature = "wgpu")]
use ndarray::Array2;

/// Field curvature planned for a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FieldCurvature {
    /// Lens centre and frame.
    field: LensField,
    /// CoC in render pixels that a frame corner loses with a centred lens, signed.
    corner: f32,
}

impl FieldCurvature {
    /// Plans the effect for `settings`, or `None` when it is off or moves nothing. The amount scales as the size of the
    /// defocus does: with the size multiplier, the proxy and the pixel aspect.
    pub(crate) fn new(settings: &Settings) -> Option<Self> {
        let curvature = &settings.non_uniform.field_curvature;
        let defocus = &settings.defocus;
        let corner = curvature.amount
            * defocus.circle_of_confusion.pixel_aspect
            * defocus.size_multiplier.max(0.0)
            * defocus.proxy_scale();
        (curvature.enable && corner != 0.0).then(|| Self {
            field: LensField::new(settings),
            corner,
        })
    }

    /// Returns the CoC that the pixel at (`x`, `y`) loses, from its position in the full frame.
    #[cfg(feature = "wgpu")]
    fn offset(&self, x: f32, y: f32) -> f32 {
        let LensField { centre, aspect, .. } = self.field;
        let across = (x + 0.5 - centre[0]) * aspect[0];
        let down = (y + 0.5 - centre[1]) * aspect[1];
        self.corner * (across * across + down * down) / self.field.half_diagonal().powi(2)
    }

    /// Bends the focus of `coc`, whose first pixel is at `origin` (x, y) in the full frame.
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
/// limits the bent focus. In 2D mode it is the size, or more where field curvature enlarges the blur.
pub(crate) fn largest_radius(settings: &Settings) -> f32 {
    let size = settings.defocus.get_current_max_size();
    if settings.defocus.defocus_mode() != DefocusMode::Twod {
        return size;
    }
    FieldCurvature::new(settings).map_or(size, |curvature| {
        let farthest = curvature.corner * curvature.field.largest_height().powi(2);
        size.max((size - farthest).abs())
    })
}

#[cfg(all(test, feature = "wgpu"))]
/// Tests of the CoC offset and of the largest radius.
mod tests;
