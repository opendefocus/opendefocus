//! Keeps the last built aperture on the runner, so frames whose aperture inputs did not change skip rebuilding it.
use super::WgpuRunner;
use crate::error::Result;
use crate::renders::{filter::ApertureKey, resize::MipmapBuffer};
use std::sync::{Arc, PoisonError};

/// The inputs of the last built aperture and the aperture itself.
pub(super) type CachedAperture = (ApertureKey, Arc<MipmapBuffer>);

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
        if let Some((cached_key, aperture)) = cached.as_ref()
            && *cached_key == key
        {
            return Ok(Arc::clone(aperture));
        }
        let aperture = Arc::new(build()?);
        *cached = Some((key, Arc::clone(&aperture)));
        Ok(aperture)
    }
}
