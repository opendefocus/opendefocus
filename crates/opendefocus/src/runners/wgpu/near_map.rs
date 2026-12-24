//! Uploads the near maps of eclipsed bokeh and of the picture layers in front, which the block, Fast and streamed
//! gathers read, and other half-float mip chains.
use super::WgpuRunner;
use crate::convolve_settings::{ConvolveSettings, GlobalFlags};
use crate::error::{Error, Result};
use crate::runners::adaptive::{Fronts, NearMap};
use std::sync::Arc;

/// Returns the texture of `view` as an array of layers, which the shader reads the near map as.
pub(super) fn array_view(view: &wgpu::TextureView) -> wgpu::TextureView {
    view.texture().create_view(&super::gather::APERTURE_VIEW)
}

impl WgpuRunner {
    /// Returns this runner for a picture layer that lies behind `fronts`.
    pub(crate) fn with_fronts(&self, fronts: Fronts) -> Self {
        Self {
            fronts: Some(Arc::new(fronts)),
            ..self.clone()
        }
    }

    /// Returns this runner for a frame at half the size of the picture layers in front of it.
    pub(crate) fn at_half_size(&self) -> Self {
        Self {
            front_scale: 2,
            ..self.clone()
        }
    }

    /// Returns the picture layers in front of the one that is rendered.
    pub(crate) fn fronts(&self) -> Option<&Fronts> {
        self.fronts.as_deref()
    }

    /// Returns the lens flag that lets the layers in front cut into the bokeh, or none without layers.
    pub(crate) fn front_flags(&self) -> u32 {
        self.fronts
            .as_ref()
            .map_or(0, |_| GlobalFlags::LAYERED.bits())
    }

    /// Uploads the near maps of the layers in front for the part of the frame of `size` (width and height) whose
    /// corner `lens` names, or returns `None` when nothing lies in front.
    ///
    /// # Errors
    /// Returns `SizeLimitExceeded` when the maps are larger than the device's textures.
    pub(super) fn upload_front_maps(
        &self,
        size: [usize; 2],
        lens: &ConvolveSettings,
    ) -> Result<Option<wgpu::TextureView>> {
        let Some(fronts) = &self.fronts else {
            return Ok(None);
        };
        let origin = [lens.full_region.x, lens.full_region.y];
        self.upload_near_maps(&fronts.near_maps(size, origin, self.front_scale))
            .map(Some)
    }

    /// Uploads `maps` of one size as the layers of one texture.
    ///
    /// # Errors
    /// Returns `InvalidDimensions` without a map, and `SizeLimitExceeded` when a map is larger than the device's
    /// textures.
    pub(super) fn upload_near_maps(&self, maps: &[NearMap]) -> Result<wgpu::TextureView> {
        let first = maps.first().ok_or(Error::InvalidDimensions)?;
        let levels: Vec<Vec<[u16; 4]>> = (0..first.levels.len())
            .map(|level| {
                maps.iter()
                    .flat_map(|map| map.levels[level].iter().copied())
                    .collect()
            })
            .collect();
        let levels: Vec<&[u8]> = levels
            .iter()
            .map(|texels| bytemuck::cast_slice(texels))
            .collect();
        let view = self.upload_mips(
            "Adaptive near map",
            wgpu::TextureFormat::Rgba16Float,
            [first.width, first.height, maps.len()],
            &levels,
        )?;
        Ok(array_view(&view))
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
