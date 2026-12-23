//! Uploads the aperture mip chain and its integral bounds for the adaptive gather.
use super::super::WgpuRunner;
use crate::convolve_settings::{ConvolveSettings, GlobalFlags};
use crate::error::{Error, Result};
use crate::kernel::{APERTURE_GROUP_LEVELS, ApertureMip, build_aperture_groups};
use crate::renders::resize::MipmapBuffer;
use ndarray::ArrayView3;
use wgpu::util::DeviceExt;

/// Bytes of one RGBA32F aperture texel.
const APERTURE_TEXEL_BYTES: u32 = 16;
/// View of an aperture, whose groups are the layers after the first.
pub(in crate::runners::wgpu) const APERTURE_VIEW: wgpu::TextureViewDescriptor<'static> =
    wgpu::TextureViewDescriptor {
        label: None,
        format: None,
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        usage: None,
        aspect: wgpu::TextureAspect::All,
        base_mip_level: 0,
        mip_level_count: None,
        base_array_layer: 0,
        array_layer_count: None,
        swizzle: wgpu::TextureComponentSwizzle {
            r: wgpu::ComponentSwizzle::R,
            g: wgpu::ComponentSwizzle::G,
            b: wgpu::ComponentSwizzle::B,
            a: wgpu::ComponentSwizzle::A,
        },
    };
/// Largest side of an aperture that gets group layers, which take eleven times its memory. Larger ones are integrated
/// pixel by pixel.
const MAX_GROUPED_SIDE: usize = 512;
/// Layers of an aperture with groups: the aperture, and the means and deviations of every group size.
const GROUPED_LAYERS: u32 = 1 + 2 * APERTURE_GROUP_LEVELS;
/// Channels of an aperture mip.
const APERTURE_CHANNELS: usize = 4;

/// Checks that the mips form a halving chain of finite RGBA images whose base matches the lens filter resolution
/// and fits the texture limit.
///
/// # Errors
/// Returns `InvalidDimensions` when the chain is empty, mismatched or contains non-finite values.
fn validate_aperture_mips(
    mips: &[ArrayView3<'_, f32>],
    lens: &ConvolveSettings,
    max_texture_dimension: usize,
) -> Result<()> {
    let Some(base) = mips.first() else {
        return Err(Error::InvalidDimensions);
    };
    let (base_height, base_width, _) = base.dim();
    if base_height > max_texture_dimension
        || base_width > max_texture_dimension
        || base_width != lens.filter_resolution.x as usize
        || base_height != lens.filter_resolution.y as usize
        || mips.iter().any(|mip| {
            mip.dim().2 != APERTURE_CHANNELS || mip.iter().any(|value| !value.is_finite())
        })
    {
        return Err(Error::InvalidDimensions);
    }
    let (mut expected_width, mut expected_height) = (base_width, base_height);
    for mip in &mips[1..] {
        expected_width = (expected_width / 2).max(1);
        expected_height = (expected_height / 2).max(1);
        if mip.dim() != (expected_height, expected_width, APERTURE_CHANNELS) {
            return Err(Error::InvalidDimensions);
        }
    }
    Ok(())
}

/// Whether the exact gather aggregates nodes through `aperture`: square apertures with a mip chain, without the lens
/// effects that weigh a group differently at every position. Axial aberration only scales each channel's aperture.
pub(super) fn aperture_is_grouped(
    aperture: &MipmapBuffer,
    lens: Option<&ConvolveSettings>,
) -> bool {
    let resolution = aperture.get_resolution();
    let flags = GlobalFlags::from_bits_retain(lens.map_or(0, |lens| lens.flags));
    resolution.x == resolution.y
        && resolution.x <= MAX_GROUPED_SIDE
        && aperture.get_images_view().len() > 1
        && !flags.contains(GlobalFlags::USE_NON_UNIFORM)
}

/// Reads the RGBA texels of an aperture mip.
///
/// # Errors
/// Returns `NonContiguousArray` when the mip cannot be read directly.
fn mip_texels(mip: &ArrayView3<'_, f32>) -> Result<Vec<glam::Vec4>> {
    let values = mip.as_slice().ok_or(Error::NonContiguousArray)?;
    Ok(values
        .as_chunks::<APERTURE_CHANNELS>()
        .0
        .iter()
        .map(|texel| glam::Vec4::from_array(*texel))
        .collect())
}

/// Resolution of an aperture mip as (width, height).
fn mip_resolution(mip: &ArrayView3<'_, f32>) -> glam::UVec2 {
    glam::UVec2::new(mip.dim().1 as u32, mip.dim().0 as u32)
}

impl WgpuRunner {
    /// Uploads every mip of `aperture` into one RGBA32F texture. With `grouped` its further layers hold the means and
    /// then the deviations of the aperture weights over groups of pixels. The texture of the runner's cached aperture
    /// is uploaded once and reused.
    ///
    /// # Errors
    /// Returns `MissingLensSettings` without a lens, `InvalidDimensions` for a malformed mip chain,
    /// and `NonContiguousArray` when a mip cannot be uploaded directly.
    pub(super) fn upload_aperture_texture(
        &self,
        aperture: &MipmapBuffer,
        lens: Option<&ConvolveSettings>,
        grouped: bool,
    ) -> Result<wgpu::Texture> {
        let lens_settings = lens.ok_or(Error::MissingLensSettings)?;
        let mip_views = aperture.get_images_view();
        validate_aperture_mips(
            &mip_views,
            lens_settings,
            self.device.limits().max_texture_dimension_2d as usize,
        )?;
        self.resident_aperture(
            aperture,
            |entry| &mut entry.textures[usize::from(grouped)],
            || self.build_aperture_texture(&mip_views, grouped),
        )
    }

    /// Creates the aperture texture of the validated `mip_views` and writes every mip, with the group layers when
    /// `grouped`.
    ///
    /// # Errors
    /// Returns `NonContiguousArray` when a mip cannot be uploaded directly.
    fn build_aperture_texture(
        &self,
        mip_views: &[ArrayView3<'_, f32>],
        grouped: bool,
    ) -> Result<wgpu::Texture> {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Adaptive aperture/filter mip chain"),
            size: wgpu::Extent3d {
                width: mip_views[0].dim().1 as u32,
                height: mip_views[0].dim().0 as u32,
                depth_or_array_layers: if grouped { GROUPED_LAYERS } else { 1 },
            },
            mip_level_count: mip_views.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for (mip_level, mip) in (0..).zip(mip_views) {
            let texels = mip_texels(mip)?;
            let resolution = mip_resolution(mip);
            let write = |layer, texels: &[glam::Vec4]| {
                self.write_aperture_layer(&texture, mip_level, layer, resolution, texels);
            };
            write(0, &texels);
            if grouped {
                let groups = build_aperture_groups(&ApertureMip {
                    resolution,
                    pixels: &texels,
                });
                for (layer, means) in (1..).zip(&groups.means) {
                    write(layer, means);
                }
                for (layer, deviations) in (1 + APERTURE_GROUP_LEVELS..).zip(&groups.deviations) {
                    let texels: Vec<_> = deviations
                        .iter()
                        .map(|value| glam::Vec4::splat(*value))
                        .collect();
                    write(layer, &texels);
                }
            }
        }
        Ok(texture)
    }

    /// Writes the `texels` of one mip of one layer of an aperture texture.
    fn write_aperture_layer(
        &self,
        texture: &wgpu::Texture,
        mip_level: u32,
        layer: u32,
        resolution: glam::UVec2,
        texels: &[glam::Vec4],
    ) {
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(texels),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(resolution.x * APERTURE_TEXEL_BYTES),
                rows_per_image: Some(resolution.y),
            },
            wgpu::Extent3d {
                width: resolution.x,
                height: resolution.y,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Returns the min/max bounds of the aperture mips that the integral traversal uses to skip empty regions, as a
    /// storage buffer. The bounds of the runner's cached aperture are built once and reused.
    ///
    /// # Errors
    /// Returns `NonContiguousArray` when a mip cannot be read directly, and `SizeLimitExceeded` when the
    /// bounds exceed `max_storage` bytes.
    pub(super) fn upload_aperture_bounds(
        &self,
        aperture: &MipmapBuffer,
        max_storage: u64,
    ) -> Result<wgpu::Buffer> {
        let bounds = self.resident_aperture(
            aperture,
            |entry| &mut entry.bounds,
            || self.build_aperture_bounds(aperture, max_storage),
        )?;
        if bounds.size() > max_storage {
            return Err(Error::SizeLimitExceeded);
        }
        Ok(bounds)
    }

    /// Builds the aperture bounds of [`Self::upload_aperture_bounds`] and uploads them.
    ///
    /// # Errors
    /// Returns `NonContiguousArray` when a mip cannot be read directly, and `SizeLimitExceeded` when the
    /// bounds exceed `max_storage` bytes.
    fn build_aperture_bounds(
        &self,
        aperture: &MipmapBuffer,
        max_storage: u64,
    ) -> Result<wgpu::Buffer> {
        let mip_views = aperture.get_images_view();
        let aperture_pixels = mip_views
            .iter()
            .map(mip_texels)
            .collect::<Result<Vec<_>>>()?;
        let aperture_mips: Vec<_> = aperture_pixels
            .iter()
            .zip(&mip_views)
            .map(|(pixels, mip)| ApertureMip {
                resolution: mip_resolution(mip),
                pixels,
            })
            .collect();
        let mut bounds = crate::kernel::build_aperture_bounds(&aperture_mips);
        bounds.extend(crate::kernel::build_aperture_bounds_layout(&aperture_mips));
        let packed_bounds: Vec<f32> = bounds
            .iter()
            .flat_map(|bound| {
                [
                    bound.min.x,
                    bound.min.y,
                    bound.min.z,
                    bound.min.w,
                    bound.max.x,
                    bound.max.y,
                    bound.max.z,
                    bound.max.w,
                ]
            })
            .collect();
        let bounds_bytes = (packed_bounds.len() as u64) * 4;
        if bounds_bytes == 0 || bounds_bytes > max_storage {
            return Err(Error::SizeLimitExceeded);
        }
        Ok(self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Adaptive aperture integral bounds"),
                contents: bytemuck::cast_slice(&packed_bounds),
                usage: wgpu::BufferUsages::STORAGE,
            }))
    }
}
