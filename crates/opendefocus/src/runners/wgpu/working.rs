//! Buffers that only the GPU uses while it renders. They are kept for the next render, because creating and filling new
//! ones took about 4% of a frame.
use super::{PassRecorder, WgpuRunner, transfer::KeptBuffers, transfer::buffer_size};
use std::sync::Arc;

/// Most bytes kept, enough for a 1080p frame. Larger frames keep a part.
const MAX_KEPT_BYTES: u64 = 512 << 20;
/// All uses of working buffers, so that any render step can take a buffer of another.
const USAGE: wgpu::BufferUsages = wgpu::BufferUsages::STORAGE
    .union(wgpu::BufferUsages::COPY_SRC)
    .union(wgpu::BufferUsages::COPY_DST);

/// Working buffers that no render uses.
pub(super) type KeptWorkingBuffers = KeptBuffers<MAX_KEPT_BYTES>;

/// A buffer of a render, given back for the next one when its last clone is dropped.
#[derive(Debug, Clone)]
pub(crate) struct WorkingBuffer(Arc<Taken>);

/// A buffer taken out of the kept ones.
#[derive(Debug)]
struct Taken {
    /// The buffer, which may be larger than the render asked for.
    buffer: wgpu::Buffer,
    /// Bytes the render asked for.
    size: u64,
    /// Where the buffer goes afterwards.
    kept: Arc<KeptWorkingBuffers>,
}

impl Drop for Taken {
    fn drop(&mut self) {
        self.kept.keep(self.buffer.clone());
    }
}

impl WorkingBuffer {
    /// Returns the bytes the render asked for. Bytes beyond them belong to an earlier render.
    pub(crate) fn size(&self) -> u64 {
        self.0.size
    }

    /// Returns the buffer for copies, which must stay within [`Self::size`].
    pub(crate) fn raw(&self) -> &wgpu::Buffer {
        &self.0.buffer
    }
}

/// A buffer that a shader can bind.
pub(crate) trait Bindable {
    /// Returns the part of the buffer that the shader sees.
    fn binding(&self) -> wgpu::BindingResource<'_>;
}

impl Bindable for wgpu::Buffer {
    fn binding(&self) -> wgpu::BindingResource<'_> {
        self.as_entire_binding()
    }
}

impl Bindable for WorkingBuffer {
    fn binding(&self) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer: &self.0.buffer,
            offset: 0,
            size: wgpu::BufferSize::new(self.0.size),
        })
    }
}

impl WgpuRunner {
    /// Takes a kept buffer of at least `size` bytes, or creates one. Also returns whether it holds an earlier render.
    fn take_working_buffer(&self, label: &'static str, size: u64) -> (WorkingBuffer, bool) {
        let kept = self.working_buffers.take(size);
        let used = kept.is_some();
        let buffer = kept.unwrap_or_else(|| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: buffer_size(size),
                usage: USAGE,
                mapped_at_creation: false,
            })
        });
        let kept = Arc::clone(&self.working_buffers);
        let taken = Taken { buffer, size, kept };
        (WorkingBuffer(Arc::new(taken)), used)
    }

    /// Returns a working buffer that holds `contents`, whose length is a multiple of four. Keep it until the work that
    /// reads it is submitted; see [`PassRecorder::working_buffer`].
    pub(crate) fn uploaded_buffer(&self, label: &'static str, contents: &[u8]) -> WorkingBuffer {
        let (buffer, _) = self.take_working_buffer(label, contents.len() as u64);
        self.upload(buffer.raw(), contents);
        buffer
    }
}

impl PassRecorder<'_> {
    /// Returns a working buffer of `size` bytes, a multiple of four, that holds zeros when the recorded work starts.
    ///
    /// The recorder holds it until the work is submitted. Another render could otherwise take it once the caller dropped
    /// it, and have its contents overwritten by the work that is submitted after its own.
    pub(crate) fn working_buffer(&mut self, label: &'static str, size: u64) -> WorkingBuffer {
        let (buffer, used) = self.runner.take_working_buffer(label, size);
        if used {
            self.encoder.clear_buffer(buffer.raw(), 0, Some(size));
        }
        self.held.push(buffer.clone());
        buffer
    }
}

/// Hardware tests of the working buffers.
#[cfg(test)]
mod tests {
    use super::*;

    /// Bytes of the test buffers, large enough to be kept.
    const SIZE: u64 = 3 << 20;

    /// Verifies that a used buffer comes back, holds zeros, and shows shaders no more than was asked for.
    #[tokio::test]
    #[ignore = "requires an available hardware GPU"]
    async fn hardware_a_used_buffer_is_zeroed_and_bound_to_its_size() {
        let runner = WgpuRunner::new().await.expect("hardware GPU");
        let used = runner.uploaded_buffer("Earlier frame", &vec![0xAB; SIZE as usize]);
        let earlier = used.raw().clone();
        drop(used);
        let size = SIZE - 4096;
        let mut recorder = runner.recorder("Reuse");
        let buffer = recorder.working_buffer("Next frame", size);
        assert_eq!(*buffer.raw(), earlier);
        let wgpu::BindingResource::Buffer(binding) = buffer.binding() else {
            panic!("a buffer binding");
        };
        assert_eq!(binding.size.map(wgpu::BufferSize::get), Some(size));
        let parts = [(buffer.raw(), 0, size)];
        let pending = runner.encode_readback(&mut recorder, "Working buffer test", &parts);
        recorder.submit();
        runner.wait_for_gpu().unwrap();
        let zero = pending.read(|bytes| bytes.iter().all(|byte| *byte == 0));
        assert!(zero.await.unwrap());
    }

    /// Verifies that a dropped buffer is not handed out while the work that writes it is not submitted.
    #[tokio::test]
    #[ignore = "requires an available hardware GPU"]
    async fn hardware_a_buffer_returns_after_its_work_is_submitted() {
        let runner = WgpuRunner::new().await.expect("hardware GPU");
        let mut first = runner.recorder("First");
        let written = first.working_buffer("First", SIZE).raw().clone();
        let mut second = runner.recorder("Second");
        assert_ne!(*second.working_buffer("Second", SIZE).raw(), written);
        first.submit();
        assert_eq!(*second.working_buffer("Third", SIZE).raw(), written);
    }
}
