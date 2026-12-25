//! Compiles the shaders that a render needs at the same time, so that the first frame does not wait for one after the
//! other.
use super::WgpuRunner;
use crate::datamodel::Settings;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex, PoisonError};
#[cfg(not(target_arch = "wasm32"))]
use std::thread::JoinHandle;

/// Threads that compile a shader before a render asks for it. Whoever drops the last renderer of a device waits for them,
/// as a host may unload the plugin next.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Default)]
pub(super) struct Ahead(Mutex<Vec<JoinHandle<()>>>);

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Ahead {
    fn drop(&mut self) {
        let threads = self.0.get_mut().unwrap_or_else(PoisonError::into_inner);
        for thread in threads.drain(..) {
            // The render that needs the shader compiles it again and reports what is wrong with it.
            thread.join().ok();
        }
    }
}

impl WgpuRunner {
    /// Starts `compile` on a thread of its own. A render that needs its shader before it is done waits for it. A
    /// software adapter leaves `compile` to the render, as its shaders run on the same cores and not every render needs all
    /// that is compiled ahead: a first frame took up to three times as long.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn compile_ahead(&self, compile: impl FnOnce(&Self) + Send + 'static) {
        if self.device.adapter_info().device_type == wgpu::DeviceType::Cpu {
            return;
        }
        // A thread that kept its own handle alive would wait for itself.
        let runner = Self {
            ahead: Arc::default(),
            ..self.clone()
        };
        let thread = std::thread::Builder::new().spawn(move || compile(&runner));
        // Without a thread the render compiles it.
        if let Ok(thread) = thread {
            let mut threads = self.ahead.0.lock().unwrap_or_else(PoisonError::into_inner);
            threads.push(thread);
        }
    }

    /// Leaves `compile` to the render that needs its shader, as the web has no threads. The browser compiles in the
    /// background.
    #[cfg(target_arch = "wasm32")]
    #[allow(
        clippy::unused_self,
        reason = "the callers are the same as with threads"
    )]
    pub(super) fn compile_ahead(&self, compile: impl FnOnce(&Self) + 'static) {
        drop(compile);
    }

    /// Starts compiling the shaders of the effects after the gather that `settings` turn on.
    pub(crate) fn compile_effects_ahead(&self, settings: &Settings) {
        let post = &settings.post;
        if post.water_drops.enable && self.water.get().is_none() {
            self.compile_ahead(|runner| {
                runner.water_pipelines();
            });
        }
        if post.wet_lens.enable && self.wet_lens.get().is_none() {
            self.compile_ahead(|runner| {
                runner.wet_lens_pipelines();
            });
        }
        if !crate::post::scatter_passes(settings).is_empty() && self.post.get().is_none() {
            self.compile_ahead(|runner| {
                runner.post_pipelines();
            });
        }
    }
}
