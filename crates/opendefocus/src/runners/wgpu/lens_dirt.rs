//! The dirt on the front glass as a texture that the gather samples.
use super::WgpuRunner;
use crate::error::Result;
use crate::lens_dirt::DirtLevels;
use crate::runners::adaptive::to_half;
use ndarray::Array3;

/// The dirt image and the sampler that mirrors it at its edges.
#[derive(Debug, Clone)]
pub(super) struct DirtTexture {
    /// Half-float mip chain of the transmission and its variation.
    pub(super) view: wgpu::TextureView,
    /// Mirroring trilinear sampler.
    pub(super) sampler: wgpu::Sampler,
}

impl WgpuRunner {
    /// Returns this runner with `image` as the dirt on its lens. The texture is kept until another image comes.
    ///
    /// # Errors
    /// Returns `InvalidDimensions` for an image without pixels, and `SizeLimitExceeded` when it is larger than the
    /// device's textures.
    pub(crate) fn with_lens_dirt(&self, image: &Array3<f32>) -> Result<Self> {
        let mut kept = self
            .kept_dirt
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let last = kept.as_ref().filter(|(last, _)| last == image);
        let texture = if let Some((_, texture)) = last {
            texture.clone()
        } else {
            let texture = self.upload_dirt(&DirtLevels::new(&image.view())?)?;
            *kept = Some((image.clone(), texture.clone()));
            texture
        };
        Ok(Self {
            dirt: Some(texture),
            ..self.clone()
        })
    }

    /// Returns whether the lens of this runner has dirt.
    pub(crate) fn has_lens_dirt(&self) -> bool {
        self.dirt.is_some()
    }

    /// Uploads the chain of the dirt image.
    ///
    /// # Errors
    /// Returns `SizeLimitExceeded` when it is larger than the device's textures.
    fn upload_dirt(&self, dirt: &DirtLevels) -> Result<DirtTexture> {
        let levels: Vec<Vec<u16>> = dirt
            .levels
            .iter()
            .map(|level| {
                level
                    .iter()
                    .flatten()
                    .map(|value| to_half(*value))
                    .collect()
            })
            .collect();
        let levels: Vec<&[u8]> = levels
            .iter()
            .map(|level| bytemuck::cast_slice(level))
            .collect();
        let [width, height] = dirt.size;
        let view = self.upload_mips(
            "Lens dirt",
            wgpu::TextureFormat::Rgba16Float,
            [width, height, 1],
            &levels,
        )?;
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Lens dirt sampler"),
            address_mode_u: wgpu::AddressMode::MirrorRepeat,
            address_mode_v: wgpu::AddressMode::MirrorRepeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        Ok(DirtTexture { view, sampler })
    }
}
