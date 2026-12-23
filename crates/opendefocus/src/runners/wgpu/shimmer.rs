//! The shimmer pattern as a texture that the gather samples.
use super::WgpuRunner;
use crate::convolve_settings::{ConvolveSettings, NonUniformFlags};
use crate::error::Result;
use crate::runners::adaptive::to_half;
use crate::shimmer::{LAYERS, Pattern, TILE_SIZE};

/// The pattern and the sampler that repeats it.
#[derive(Debug, Clone)]
pub(super) struct ShimmerPattern {
    /// Half-float mip chains of the pattern, a layer per size of disc.
    pub(super) view: wgpu::TextureView,
    /// Repeating trilinear sampler.
    pub(super) sampler: wgpu::Sampler,
}

impl WgpuRunner {
    /// Returns the pattern when `lens` shows shimmer. It is kept with the runner until the softness changes.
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
        let softness = lens.shimmer_softness;
        let mut cache = self
            .shimmer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, pattern)) = cache
            .as_ref()
            .filter(|(cached, _)| cached.total_cmp(&softness).is_eq())
        {
            return Ok(Some(pattern.clone()));
        }
        let half = |value: f32| to_half(value.abs()) | (u16::from(value < 0.0) << 15);
        let levels: Vec<Vec<u16>> = Pattern::shared(softness)
            .levels
            .iter()
            .map(|level| level.iter().flatten().map(|value| half(*value)).collect())
            .collect();
        let levels: Vec<&[u8]> = levels
            .iter()
            .map(|level| bytemuck::cast_slice(level))
            .collect();
        let view = self.upload_mips(
            "Shimmer pattern",
            wgpu::TextureFormat::Rg16Float,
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
        *cache = Some((softness, pattern.clone()));
        Ok(Some(pattern))
    }
}
