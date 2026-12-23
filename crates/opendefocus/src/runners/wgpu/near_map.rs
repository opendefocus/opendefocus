//! Uploads the near map of eclipsed bokeh, which the block, Fast and streamed gathers read, and other half-float mip
//! chains.
use super::WgpuRunner;
use crate::error::{Error, Result};
use crate::runners::adaptive::NearMap;

impl WgpuRunner {
    /// Uploads the levels of `map` as one texture.
    ///
    /// # Errors
    /// Returns `SizeLimitExceeded` when the map is larger than the device's textures.
    pub(super) fn upload_near_map(&self, map: &NearMap) -> Result<wgpu::TextureView> {
        let levels: Vec<&[u8]> = map
            .levels
            .iter()
            .map(|texels| bytemuck::cast_slice(texels))
            .collect();
        self.upload_mips(
            "Adaptive near map",
            wgpu::TextureFormat::Rgba16Float,
            [map.width, map.height, 1],
            &levels,
        )
    }

    /// Uploads the mip chain `levels`, tightly packed texels of `format`, whose first level has `size` (width, height,
    /// layers) texels. Every level holds its layers one after the other.
    ///
    /// # Errors
    /// Returns `SizeLimitExceeded` when the first level is larger than the device's textures.
    pub(super) fn upload_mips(
        &self,
        label: &str,
        format: wgpu::TextureFormat,
        size: [usize; 3],
        levels: &[&[u8]],
    ) -> Result<wgpu::TextureView> {
        let limit = self.device.limits().max_texture_dimension_2d as usize;
        if size[..2].iter().any(|side| *side > limit) {
            return Err(Error::SizeLimitExceeded);
        }
        let extent = |level: u32| wgpu::Extent3d {
            width: size[0] as u32 >> level,
            height: size[1] as u32 >> level,
            depth_or_array_layers: size[2] as u32,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: extent(0),
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for (mip_level, texels) in (0..).zip(levels) {
            let extent = extent(mip_level);
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    mip_level,
                    ..texture.as_image_copy()
                },
                texels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some((texels.len() / size[2]) as u32 / extent.height),
                    rows_per_image: Some(extent.height),
                },
                extent,
            );
        }
        Ok(texture.create_view(&wgpu::TextureViewDescriptor::default()))
    }
}
