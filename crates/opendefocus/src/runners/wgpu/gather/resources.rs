//! Small GPU resources shared by the adaptive gather: the sampler and the lens uniform.
use super::super::WgpuRunner;
use crate::convolve_settings::{ConvolveSettings, GlobalFlags};
use crate::renders::resize::MipmapBuffer;

/// Builds the lens settings the shader reads: the caller's lens, or a neutral one covering the frame.
/// Without an aperture texture the shader gathers a simple disc.
pub(in crate::runners::wgpu) fn native_lens(
    lens: Option<&ConvolveSettings>,
    width: u32,
    height: u32,
    max_radius_px: f32,
    aperture: Option<&MipmapBuffer>,
) -> ConvolveSettings {
    let mut native = lens.copied().unwrap_or_else(|| ConvolveSettings {
        full_region: glam::IVec4::new(0, 0, width as i32, height as i32),
        process_region: glam::IVec4::new(0, 0, width as i32, height as i32),
        resolution: glam::UVec2::new(width, height),
        pixel_aspect: 1.0,
        pixel_aspect_normalizer: 1.0,
        filter_aspect_ratio: 1.0,
        filter_aspect_ratio_normalizer: 1.0,
        max_size: max_radius_px,
        ..Default::default()
    });
    match aperture {
        None => native.flags |= GlobalFlags::SIMPLE_DISC.bits(),
        Some(aperture) if aperture.is_monochrome() => {
            native.flags |= GlobalFlags::MONOCHROME_APERTURE.bits();
        }
        Some(_) => {}
    }
    native
}

impl WgpuRunner {
    /// Creates the clamped linear sampler of the gather. Aperture lookups filter between mips; layer lookups do not.
    pub(in crate::runners::wgpu) fn gather_sampler(
        &self,
        use_aperture: bool,
        max_lod: f32,
    ) -> wgpu::Sampler {
        self.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Adaptive gather linear sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: if use_aperture {
                wgpu::MipmapFilterMode::Linear
            } else {
                wgpu::MipmapFilterMode::Nearest
            },
            lod_min_clamp: 0.0,
            lod_max_clamp: max_lod,
            compare: None,
            anisotropy_clamp: 1,
            border_color: None,
        })
    }
}
