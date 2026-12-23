//! Keeps the last built apertures and their GPU resources on the runner, so frames whose aperture inputs did not
//! change skip rebuilding and uploading them.
use super::WgpuRunner;
use crate::error::Result;
use crate::renders::{filter::ApertureKey, resize::MipmapBuffer};
use std::sync::{Arc, PoisonError};

/// Number of apertures kept. A Fast frame renders its half-size gather and its exact regions with apertures of two
/// sizes; with one entry they evicted each other, and an image aperture was rebuilt twice per frame.
pub(super) const CACHED_APERTURES: usize = 2;

/// A built aperture, the inputs it was built from, and the GPU resources the gather made from it.
#[derive(Debug)]
pub(super) struct CachedAperture {
    /// Inputs the aperture was built from.
    key: ApertureKey,
    /// The aperture mip chain.
    aperture: Arc<MipmapBuffer>,
    /// Aperture textures, indexed by whether they hold the group layers.
    pub(super) textures: [Option<wgpu::Texture>; 2],
}

impl WgpuRunner {
    /// Returns the aperture built from `key`'s inputs: a cached one with the same inputs, otherwise the result of
    /// `build`, which then replaces the least recently used of the [`CACHED_APERTURES`].
    ///
    /// # Errors
    /// Returns the error of `build`.
    pub(crate) fn cached_aperture(
        &self,
        key: ApertureKey,
        build: impl FnOnce() -> Result<MipmapBuffer>,
    ) -> Result<Arc<MipmapBuffer>> {
        // A panic while the lock was held cannot leave a half-written entry: entries are inserted as a whole.
        let mut cached = self
            .aperture_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(index) = cached.iter().position(|entry| entry.key == key) {
            let entry = cached.remove(index);
            let aperture = Arc::clone(&entry.aperture);
            cached.insert(0, entry);
            return Ok(aperture);
        }
        let aperture = Arc::new(build()?);
        cached.insert(
            0,
            CachedAperture {
                key,
                aperture: Arc::clone(&aperture),
                textures: [None, None],
            },
        );
        cached.truncate(CACHED_APERTURES);
        Ok(aperture)
    }

    /// Returns the GPU resource of `aperture` that `slot` selects in its cache entry, created by `upload` when the
    /// entry has none yet. An aperture that is not cached is uploaded every time.
    ///
    /// # Errors
    /// Returns the error of `upload`.
    pub(super) fn resident_aperture<T: Clone>(
        &self,
        aperture: &MipmapBuffer,
        slot: impl FnOnce(&mut CachedAperture) -> &mut Option<T>,
        upload: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let mut cached = self
            .aperture_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // Each entry holds its aperture alive, so no other aperture can share its address.
        let Some(entry) = cached
            .iter_mut()
            .find(|entry| std::ptr::eq(Arc::as_ptr(&entry.aperture), aperture))
        else {
            return upload();
        };
        let slot = slot(entry);
        if let Some(resource) = slot {
            return Ok(resource.clone());
        }
        let resource = upload()?;
        *slot = Some(resource.clone());
        Ok(resource)
    }
}

#[cfg(test)]
/// Tests for the GPU resources kept with the cached aperture.
mod tests {
    use super::*;
    use crate::datamodel::Settings;
    use ndarray::Array3;
    use std::cell::Cell;

    #[tokio::test]
    #[ignore = "requires an available hardware GPU"]
    /// The cached aperture uploads each resource once; any other aperture uploads it every time.
    async fn hardware_resident_aperture_uploads_once_per_cached_aperture() {
        let runner = WgpuRunner::new_adaptive().await.unwrap();
        let mip = || MipmapBuffer::from_vec(vec![Array3::zeros((1, 1, 4))]);
        let key = ApertureKey::new(None, &Settings::default(), 16, false);
        let cached = runner.cached_aperture(key, mip).unwrap();
        let other = mip().unwrap();
        let uploads = Cell::new(0);
        let upload = || {
            uploads.set(uploads.get() + 1);
            Ok(runner.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Test aperture"),
                size: wgpu::Extent3d::default(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }))
        };
        for _ in 0..2 {
            runner
                .resident_aperture(&cached, |entry| &mut entry.textures[0], upload)
                .unwrap();
        }
        assert_eq!(uploads.get(), 1);
        for _ in 0..2 {
            runner
                .resident_aperture(&other, |entry| &mut entry.textures[0], upload)
                .unwrap();
        }
        assert_eq!(uploads.get(), 3);
    }

    #[tokio::test]
    #[ignore = "requires an available hardware GPU"]
    /// Two apertures used in turn, as a Fast frame's half-size gather and exact regions use them, are built once each.
    async fn hardware_two_apertures_in_turn_are_built_once_each() {
        let runner = WgpuRunner::new_adaptive().await.unwrap();
        let builds = Cell::new(0);
        let mip = || {
            builds.set(builds.get() + 1);
            MipmapBuffer::from_vec(vec![Array3::zeros((1, 1, 4))])
        };
        for _ in 0..3 {
            for size in [16, 32] {
                let key = ApertureKey::new(None, &Settings::default(), size, false);
                runner.cached_aperture(key, mip).unwrap();
            }
        }
        assert_eq!(builds.get(), 2);
        let third = ApertureKey::new(None, &Settings::default(), 64, false);
        runner.cached_aperture(third, mip).unwrap();
        let first = ApertureKey::new(None, &Settings::default(), 16, false);
        runner.cached_aperture(first, mip).unwrap();
        assert_eq!(
            builds.get(),
            4,
            "the least recently used aperture is evicted"
        );
    }
}
