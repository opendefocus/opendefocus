//! The shimmer pattern as a texture that the gather samples.
use super::WgpuRunner;
use crate::convolve_settings::{ConvolveSettings, NonUniformFlags};
use crate::error::Result;
use crate::shimmer::{LAYERS, Pattern, TILE_SIZE};

/// The pattern and the sampler that repeats it.
#[derive(Debug, Clone)]
pub(super) struct ShimmerPattern {
    /// Mip chains of the pattern, a layer per size of disc.
    pub(super) view: wgpu::TextureView,
    /// Repeating trilinear sampler.
    pub(super) sampler: wgpu::Sampler,
}

impl WgpuRunner {
    /// Returns the pattern when `lens` shows shimmer. It is kept with the runner until its look changes.
    ///
    /// # Errors
    /// Returns `SizeLimitExceeded` when the pattern is larger than the device's textures.
    pub(super) fn shimmer_pattern(
        &self,
        lens: &ConvolveSettings,
    ) -> Result<Option<ShimmerPattern>> {
        if lens.non_uniform_flags & NonUniformFlags::SHIMMER_ENABLED.bits() == 0 {
            return Ok(None);
        }
        let look = [lens.shimmer_softness, lens.shimmer_rainbow];
        let mut cache = self
            .shimmer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, pattern)) = cache
            .as_ref()
            .filter(|(cached, _)| cached.map(f32::to_bits) == look.map(f32::to_bits))
        {
            return Ok(Some(pattern.clone()));
        }
        let shared = Pattern::shared(look);
        let levels: Vec<&[u8]> = shared
            .levels
            .iter()
            .map(|level| bytemuck::cast_slice(level))
            .collect();
        let view = self.upload_mips(
            "Shimmer pattern",
            wgpu::TextureFormat::Rgb9e5Ufloat,
            [TILE_SIZE, TILE_SIZE, LAYERS],
            &levels,
        )?;
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Shimmer pattern sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let pattern = ShimmerPattern { view, sampler };
        *cache = Some((look, pattern.clone()));
        Ok(Some(pattern))
    }
}
