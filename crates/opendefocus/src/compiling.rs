//! Whether shaders compile, for a front end to say why a first frame takes long.
use std::sync::atomic::{AtomicUsize, Ordering};

/// Compilations that run now, of every renderer of the process.
static RUNNING: AtomicUsize = AtomicUsize::new(0);

/// Returns whether a renderer compiles shaders, which it does when it starts and on the first use of an effect. Drivers keep
/// the result, so it takes longest right after an installation or a driver update.
///
/// Ask it from another thread while a render runs. In a browser compiling goes on in the background without being counted.
#[must_use]
pub fn is_compiling_shaders() -> bool {
    RUNNING.load(Ordering::Relaxed) > 0
}

#[cfg(feature = "wgpu")]
/// A compilation, which ends when it is dropped, also by a panic.
pub(crate) struct Compilation(());

#[cfg(feature = "wgpu")]
impl Compilation {
    /// Counts a compilation until the returned value is dropped.
    pub(crate) fn start() -> Self {
        RUNNING.fetch_add(1, Ordering::Relaxed);
        Self(())
    }

    /// Runs `compile` and returns its result, counted while it runs.
    pub(crate) fn during<T>(compile: impl FnOnce() -> T) -> T {
        let _compilation = Self::start();
        compile()
    }
}

#[cfg(feature = "wgpu")]
impl Drop for Compilation {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::Relaxed);
    }
}

#[cfg(all(test, feature = "wgpu"))]
/// Test of the count.
mod tests {
    use super::*;

    /// A compilation counts while it runs. Other tests may compile at the same time, so its end shows in the count alone.
    #[test]
    fn a_compilation_counts_while_it_runs() {
        assert!(Compilation::during(is_compiling_shaders));
    }
}
