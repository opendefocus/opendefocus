//! Uploads the near map of eclipsed bokeh, which the block, Fast and streamed gathers read.
use super::WgpuRunner;
use crate::error::{Error, Result};
use crate::runners::adaptive::{NEAR_MAP_LEVELS, NearMap};

/// Bytes of one half-float texel of the map.
const TEXEL_BYTES: u32 = 8;

impl WgpuRunner {
    /// Uploads the levels of `map` as one texture.
    ///
    /// # Errors
    /// Returns `SizeLimitExceeded` when the map is larger than the device's textures.
    pub(super) fn upload_near_map(&self, map: &NearMap) -> Result<wgpu::TextureView> {
        let limit = self.device.limits().max_texture_dimension_2d as usize;
        if map.width > limit || map.height > limit {
            return Err(Error::SizeLimitExceeded);
        }
        let (width, height) = (map.width as u32, map.height as u32);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Adaptive near map"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: NEAR_MAP_LEVELS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (mip_level, texels) in (0..).zip(&map.levels) {
            let (width, height) = (width >> mip_level, height >> mip_level);
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    mip_level,
                    ..texture.as_image_copy()
                },
                bytemuck::cast_slice(texels),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * TEXEL_BYTES),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
        Ok(texture.create_view(&wgpu::TextureViewDescriptor::default()))
    }
}
