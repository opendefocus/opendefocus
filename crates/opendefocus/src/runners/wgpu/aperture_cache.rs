//! Keeps the last built aperture and its GPU resources on the runner, so frames whose aperture inputs did not change
//! skip rebuilding and uploading it.
use super::WgpuRunner;
use crate::error::Result;
use crate::renders::{filter::ApertureKey, resize::MipmapBuffer};
use std::sync::{Arc, PoisonError};

/// The last built aperture, the inputs it was built from, and the GPU resources the gather made from it.
#[derive(Debug)]
pub(super) struct CachedAperture {
    /// Inputs the aperture was built from.
    key: ApertureKey,
    /// The aperture mip chain.
    aperture: Arc<MipmapBuffer>,
    /// Aperture textures, indexed by whether they hold the group layers.
    pub(super) textures: [Option<wgpu::Texture>; 2],
    /// Packed aperture bounds of the integral traversal.
    pub(super) bounds: Option<wgpu::Buffer>,
}

impl WgpuRunner {
    /// Returns the aperture built from `key`'s inputs: the cached one when the last aperture had the same inputs,
    /// otherwise the result of `build`, which then replaces the cached one.
    ///
    /// # Errors
    /// Returns the error of `build`.
    pub(crate) fn cached_aperture(
        &self,
        key: ApertureKey,
        build: impl FnOnce() -> Result<MipmapBuffer>,
    ) -> Result<Arc<MipmapBuffer>> {
        // A panic while the lock was held cannot leave a half-written entry: it is replaced as a whole.
        let mut cached = self
            .aperture_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = cached.as_ref()
            && entry.key == key
        {
            return Ok(Arc::clone(&entry.aperture));
        }
        let aperture = Arc::new(build()?);
        *cached = Some(CachedAperture {
            key,
            aperture: Arc::clone(&aperture),
            textures: [None, None],
            bounds: None,
        });
        Ok(aperture)
    }

    /// Returns the GPU resource of `aperture` that `slot` selects in the cache entry, created by `upload` when the
    /// entry has none yet. An aperture that is not the cached one is uploaded every time.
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
        // The entry holds its aperture alive, so no other aperture can share its address.
        let Some(entry) = cached
            .as_mut()
            .filter(|entry| std::ptr::eq(Arc::as_ptr(&entry.aperture), aperture))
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
            Ok(runner.storage_buffer("Test aperture bounds", &[0; 16]))
        };
        for _ in 0..2 {
            runner
                .resident_aperture(&cached, |entry| &mut entry.bounds, upload)
                .unwrap();
        }
        assert_eq!(uploads.get(), 1);
        for _ in 0..2 {
            runner
                .resident_aperture(&other, |entry| &mut entry.bounds, upload)
                .unwrap();
        }
        assert_eq!(uploads.get(), 3);
    }
}
