//! Lets several users of one device render at the same time: what they may share, what each keeps for itself, and
//! whether the device still works.
use super::WgpuRunner;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Whether the device was lost, set by the device itself.
#[derive(Debug, Clone, Default)]
pub(super) struct DeviceState(Arc<AtomicBool>);

impl DeviceState {
    /// Returns the state of `device`, which reports its loss to it from now on.
    pub(super) fn watch(device: &wgpu::Device) -> Self {
        let state = Self::default();
        let lost = Arc::clone(&state.0);
        device.set_device_lost_callback(move |_, _| lost.store(true, Ordering::Release));
        state
    }
}

impl WgpuRunner {
    /// Returns a runner on the same device, with the same pipelines and kept transfer buffers.
    ///
    /// What a render works out stays separate: runners with other settings would replace each other's apertures,
    /// shimmer pattern, lens dirt, water map and topology on every frame, and an unfinished pass must fail the render that submitted it.
    pub(crate) fn share(&self) -> Self {
        Self {
            integral_topology_cache: Arc::default(),
            aperture_cache: Arc::default(),
            shimmer: Arc::default(),
            dirt: None,
            water_map: None,
            fronts: None,
            kept_dirt: Arc::default(),
            kept_water_map: Arc::default(),
            ..self.with_own_checks()
        }
    }

    /// Returns this runner for another thread. Each waits for its own work and learns of its own unfinished passes.
    pub(crate) fn with_own_checks(&self) -> Self {
        Self {
            unchecked_passes: Arc::default(),
            ..self.clone()
        }
    }

    /// Returns whether the device was lost. Nothing can be rendered on it any more.
    pub(crate) fn is_lost(&self) -> bool {
        self.device_state.0.load(Ordering::Acquire)
    }
}

/// Hardware tests of shared runners.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    /// An unfinished pass fails the runner that submitted it, also when another one waits for the GPU first.
    #[tokio::test]
    #[ignore = "requires an available hardware GPU"]
    async fn hardware_an_unfinished_pass_fails_only_its_own_runner() {
        let first = WgpuRunner::new().await.expect("hardware GPU");
        let second = first.share();
        let mut recorder = first.recorder("Aborted");
        recorder.pass_without_mark();
        recorder.submit();
        second.wait_for_gpu().expect("its own passes finished");
        assert!(matches!(
            first.wait_for_gpu(),
            Err(Error::GpuWorkIncomplete)
        ));
    }

    /// Every runner on a device learns that it was lost.
    #[tokio::test]
    #[ignore = "requires an available hardware GPU"]
    async fn hardware_a_lost_device_is_lost_for_every_runner_on_it() {
        let first = WgpuRunner::new().await.expect("hardware GPU");
        let second = first.share();
        assert!(!first.is_lost() && !second.is_lost());
        first.device.destroy();
        // A lost device may refuse the poll that reports the loss.
        first.device.poll(wgpu::PollType::Poll).ok();
        assert!(first.is_lost() && second.is_lost());
    }
}
