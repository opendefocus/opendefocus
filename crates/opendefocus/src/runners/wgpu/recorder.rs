//! Records compute passes that each count themselves when they reach their end, so that GPU work the system aborted is
//! reported as an error instead of being used as finished work.
use super::{Result, WgpuRunner};
use crate::error::Error;
use std::sync::{Mutex, PoisonError};

/// Bytes of the count of finished passes: one `u32`.
const COUNT_BYTES: u64 = std::mem::size_of::<u32>() as u64;

/// Result of mapping a buffer for reading.
type Mapped = std::result::Result<(), wgpu::BufferAsyncError>;

/// The count of finished passes of one submission, mapped once the submission completes.
#[derive(Debug)]
struct SubmittedPasses {
    /// Passes the submission recorded.
    recorded: u32,
    /// Mappable copy of the count of passes that finished.
    count: wgpu::Buffer,
    /// Completes when the copy is mapped.
    receiver: futures_channel::oneshot::Receiver<Mapped>,
}

impl SubmittedPasses {
    /// Returns whether every recorded pass finished, or `None` when the submission has not completed.
    ///
    /// # Errors
    /// Returns an error when the count cannot be mapped.
    fn all_finished(&mut self) -> Result<Option<bool>> {
        let Some(mapped) = self.receiver.try_recv()? else {
            return Ok(None);
        };
        mapped?;
        let view = self.count.slice(..).get_mapped_range()?;
        Ok(Some(
            bytemuck::cast_slice::<u8, u32>(&view) == [self.recorded],
        ))
    }
}

/// Submissions whose passes were not checked yet.
#[derive(Debug, Default)]
pub(super) struct UncheckedPasses(Mutex<Vec<SubmittedPasses>>);

impl UncheckedPasses {
    /// Checks and forgets the submissions that completed.
    ///
    /// The two parts of a Fast frame share this list, so either may report the other's aborted pass; both fail the frame.
    ///
    /// shortcut: separate renders that share a runner at the same time also share the list, so the error can go to the
    /// wrong one; give each render its own list if such renders become common.
    ///
    /// # Errors
    /// Returns `GpuWorkIncomplete` when a pass did not finish, or an error when a count cannot be mapped.
    pub(super) fn check(&self) -> Result<()> {
        // A poisoned lock still holds a valid list: entries are pushed whole.
        let mut submissions = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut result = Ok(());
        submissions.retain_mut(|submission| match submission.all_finished() {
            Ok(None) => true,
            Ok(Some(true)) => false,
            Ok(Some(false)) => {
                result = Err(Error::GpuWorkIncomplete);
                false
            }
            Err(error) => {
                result = Err(error);
                false
            }
        });
        result
    }
}

/// A command encoder whose compute passes are counted. All GPU work of a render is recorded and submitted through it;
/// [`WgpuRunner::wait_for_gpu`] then reports passes that did not finish. Copies are recorded on it like on the encoder
/// it wraps.
pub(crate) struct PassRecorder<'a> {
    /// Runner that submits the work.
    runner: &'a WgpuRunner,
    /// Encoder of the submission.
    encoder: wgpu::CommandEncoder,
    /// Count of the passes that finished.
    count: wgpu::Buffer,
    /// Pipeline that raises the count.
    mark: &'a wgpu::ComputePipeline,
    /// Binds the count to the pipeline.
    mark_bindings: wgpu::BindGroup,
    /// Passes recorded so far.
    recorded: u32,
}

impl std::ops::Deref for PassRecorder<'_> {
    type Target = wgpu::CommandEncoder;

    fn deref(&self) -> &Self::Target {
        &self.encoder
    }
}

impl std::ops::DerefMut for PassRecorder<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.encoder
    }
}

impl WgpuRunner {
    /// Starts recording a submission named `label`.
    pub(crate) fn recorder(&self, label: &str) -> PassRecorder<'_> {
        let count = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Finished passes"),
            size: COUNT_BYTES,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mark = self
            .pass_mark
            .get_or_init(|| Self::create_pass_mark(&self.device));
        PassRecorder {
            runner: self,
            encoder: self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) }),
            mark_bindings: self.buffer_bind_group("Finished passes", mark, &[(0, &count)]),
            count,
            mark,
            recorded: 0,
        }
    }
}

impl PassRecorder<'_> {
    /// Records one compute pass with the dispatches that `record` adds, followed by its mark.
    pub(super) fn pass(&mut self, label: &str, record: impl FnOnce(&mut wgpu::ComputePass<'_>)) {
        let mut pass = self
            .encoder
            .begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(label),
                timestamp_writes: None,
            });
        record(&mut pass);
        pass.set_pipeline(self.mark);
        pass.set_bind_group(0, &self.mark_bindings, &[]);
        pass.dispatch_workgroups(1, 1, 1);
        self.recorded += 1;
    }

    /// Records one compute pass that runs `pipeline` with `bind_group` over `workgroups` groups.
    pub(crate) fn dispatch(
        &mut self,
        label: &str,
        pipeline: &wgpu::ComputePipeline,
        bind_group: &wgpu::BindGroup,
        workgroups: [u32; 2],
    ) {
        self.pass(label, |pass| {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind_group, &[]);
            pass.dispatch_workgroups(workgroups[0], workgroups[1], 1);
        });
    }

    /// Submits the recorded work. [`WgpuRunner::wait_for_gpu`] checks it.
    pub(crate) fn submit(mut self) {
        let count = self.runner.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Finished passes readback"),
            size: COUNT_BYTES,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        self.encoder
            .copy_buffer_to_buffer(&self.count, 0, &count, 0, COUNT_BYTES);
        let (sender, receiver) = futures_channel::oneshot::channel();
        self.encoder
            .map_buffer_on_submit(&count, wgpu::MapMode::Read, .., |result| {
                super::complete_readback(sender, result);
            });
        self.runner.queue.submit([self.encoder.finish()]);
        self.runner
            .unchecked_passes
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(SubmittedPasses {
                recorded: self.recorded,
                count,
                receiver,
            });
    }
}

/// Hardware tests of the pass count.
#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies that a pass that did not reach its mark is an error once, and that finished passes are not.
    #[tokio::test]
    #[ignore = "requires an available hardware GPU"]
    async fn hardware_a_pass_without_its_mark_is_an_error() {
        let runner = WgpuRunner::new().await.expect("hardware GPU");
        let mut recorder = runner.recorder("Finished");
        recorder.pass("First", |_| {});
        recorder.pass("Second", |_| {});
        recorder.submit();
        runner.wait_for_gpu().expect("both passes finished");

        let mut recorder = runner.recorder("Aborted");
        recorder.pass("Finished", |_| {});
        // An aborted pass is one that was recorded and never raised the count.
        recorder.recorded += 1;
        recorder.submit();
        runner.recorder("Later work").submit();
        assert!(matches!(
            runner.wait_for_gpu(),
            Err(Error::GpuWorkIncomplete)
        ));
        runner.wait_for_gpu().expect("the error is reported once");
    }
}
