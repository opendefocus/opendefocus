//! The map of the water drops as a texture, and its place in the frame.
use super::WgpuRunner;
use crate::datamodel::IVector4;
use crate::error::{Error, Result};
use crate::post::water::map;
use ndarray::Array3;

/// The uploaded map.
#[derive(Debug, Clone)]
pub(super) struct WaterMapTexture {
    /// Half-float texels of [`map::texels`].
    pub(super) view: wgpu::TextureView,
    /// Region of the frame that the map covers, or `None` for the whole frame.
    pub(super) region: Option<IVector4>,
}

impl WgpuRunner {
    /// Returns this runner with `image` as the map of its water drops, which covers `region` of the frame, or all of it.
    /// The texture is kept until another image comes.
    ///
    /// # Errors
    /// Returns `InvalidDimensions` for an image or region without pixels, and `SizeLimitExceeded` when the image is
    /// larger than the device's textures.
    pub(crate) fn with_water_map(
        &self,
        image: &Array3<f32>,
        region: Option<IVector4>,
    ) -> Result<Self> {
        if region.is_some_and(|region| region.z <= region.x || region.w <= region.y) {
            return Err(Error::InvalidDimensions);
        }
        let mut kept = self
            .kept_water_map
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let last = kept.as_ref().filter(|(last, _)| last == image);
        let view = if let Some((_, view)) = last {
            view.clone()
        } else {
            let texels = map::texels(&image.view())?;
            let (height, width, _) = image.dim();
            let view = self.upload_mips(
                "Water map",
                wgpu::TextureFormat::Rgba16Float,
                [width, height, 1],
                &[bytemuck::cast_slice(&texels)],
            )?;
            *kept = Some((image.clone(), view.clone()));
            view
        };
        Ok(Self {
            water_map: Some(WaterMapTexture { view, region }),
            ..self.clone()
        })
    }

    /// Returns whether this runner has a map of the water drops.
    pub(crate) fn has_water_map(&self) -> bool {
        self.water_map.is_some()
    }
}
