//! Large copies between the host and the GPU. Their host-visible buffers are kept for the next frame, because creating
//! one took two to three times as long as the copy itself.
use super::{PassRecorder, WgpuRunner, complete_readback};
use crate::error::Result;
use std::sync::{Arc, Mutex, PoisonError};

/// Smallest buffer in bytes worth keeping. Creating a smaller one costs next to nothing.
const MIN_KEPT_BYTES: u64 = 1 << 20;
/// Most bytes kept in each direction, enough for a UHD frame.
const MAX_KEPT_BYTES: u64 = 256 << 20;
/// Step in bytes that sizes are rounded up to, so that a region that changes a little per frame reuses its buffer.
const SIZE_STEP: u64 = 1 << 20;

/// Buffers with the same usage that nothing uses now, oldest first and at most `LIMIT` bytes.
#[derive(Debug, Default)]
pub(super) struct KeptBuffers<const LIMIT: u64>(Mutex<Vec<wgpu::Buffer>>);

impl<const LIMIT: u64> KeptBuffers<LIMIT> {
    /// Takes out the smallest buffer of at least `size` bytes that is not more than twice as large as needed.
    pub(super) fn take(&self, size: u64) -> Option<wgpu::Buffer> {
        // A poisoned lock still holds a valid list: every change to it is complete.
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (index, _) = kept
            .iter()
            .enumerate()
            .filter(|(_, buffer)| fits(buffer.size(), size))
            .min_by_key(|(_, buffer)| buffer.size())?;
        Some(kept.remove(index))
    }

    /// Keeps `buffer` for later and drops the oldest ones over the limit.
    pub(super) fn keep(&self, buffer: wgpu::Buffer) {
        if buffer.size() < MIN_KEPT_BYTES {
            return;
        }
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.push(buffer);
        while kept.iter().map(wgpu::Buffer::size).sum::<u64>() > LIMIT {
            kept.remove(0);
        }
    }
}

/// Returns whether a kept buffer of `kept` bytes serves a transfer of `size` bytes.
fn fits(kept: u64, size: u64) -> bool {
    (size..=buffer_size(size).saturating_mul(2)).contains(&kept)
}

/// Returns the size in bytes of the buffer created for a transfer of `size` bytes.
pub(super) fn buffer_size(size: u64) -> u64 {
    if size < MIN_KEPT_BYTES {
        size
    } else {
        size.next_multiple_of(SIZE_STEP)
    }
}

/// The kept buffers of both directions.
#[derive(Debug, Default)]
pub(super) struct Transfers {
    /// Upload buffers, mapped for writing.
    uploads: Arc<KeptBuffers<MAX_KEPT_BYTES>>,
    /// Readback buffers, unmapped.
    readbacks: KeptBuffers<MAX_KEPT_BYTES>,
}

/// Bytes that a recorded copy brings back to the host, available once its submission completes.
pub(crate) struct PendingReadback {
    /// Mappable copy, which may be larger than the copied bytes.
    staging: wgpu::Buffer,
    /// Bytes copied.
    size: u64,
    /// Completes when the copy is mapped.
    receiver: futures_channel::oneshot::Receiver<std::result::Result<(), wgpu::BufferAsyncError>>,
    /// Where the buffer goes afterwards.
    transfers: Arc<Transfers>,
}

impl PendingReadback {
    /// Waits for the mapping and returns what `read` makes of the bytes. The submission that copies them must have been
    /// made.
    ///
    /// # Errors
    /// Returns an error when the mapping fails.
    pub(crate) async fn read<R>(self, read: impl FnOnce(&[u8]) -> R) -> Result<R> {
        self.receiver.await??;
        let view = self.staging.slice(..self.size).get_mapped_range()?;
        let result = read(&view);
        drop(view);
        self.staging.unmap();
        self.transfers.readbacks.keep(self.staging);
        Ok(result)
    }
}

impl WgpuRunner {
    /// Records the copies of `parts`, each a buffer, an offset and a size in bytes, one after the other for reading back.
    pub(crate) fn encode_readback(
        &self,
        encoder: &mut PassRecorder<'_>,
        label: &'static str,
        parts: &[(&wgpu::Buffer, u64, u64)],
    ) -> PendingReadback {
        let size = parts.iter().map(|(_, _, size)| size).sum();
        let staging = self.transfers.readbacks.take(size).unwrap_or_else(|| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: buffer_size(size),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });
        let mut end = 0;
        for &(buffer, offset, size) in parts {
            encoder.copy_buffer_to_buffer(buffer, offset, &staging, end, size);
            end += size;
        }
        let (sender, receiver) = futures_channel::oneshot::channel();
        encoder.map_buffer_on_submit(&staging, wgpu::MapMode::Read, ..size, |result| {
            complete_readback(sender, result);
        });
        PendingReadback {
            staging,
            size,
            receiver,
            transfers: Arc::clone(&self.transfers),
        }
    }

    /// Copies `contents` to the start of `target` before any work submitted later.
    pub(crate) fn upload(&self, target: &wgpu::Buffer, contents: &[u8]) {
        let size = contents.len() as u64;
        // The web copies a mapped buffer once more, so keeping one gains nothing there.
        if size < MIN_KEPT_BYTES || cfg!(target_arch = "wasm32") {
            self.queue.write_buffer(target, 0, contents);
            return;
        }
        let uploads = &self.transfers.uploads;
        let staging = uploads.take(size).unwrap_or_else(|| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Upload"),
                size: buffer_size(size),
                usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::MAP_WRITE,
                mapped_at_creation: true,
            })
        });
        let Ok(mut view) = staging.slice(..size).get_mapped_range_mut() else {
            self.queue.write_buffer(target, 0, contents);
            return;
        };
        view.slice(..).copy_from_slice(contents);
        drop(view);
        staging.unmap();
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Upload"),
            });
        encoder.copy_buffer_to_buffer(&staging, 0, target, 0, size);
        let (uploads, written) = (Arc::clone(uploads), staging.clone());
        encoder.map_buffer_on_submit(&staging, wgpu::MapMode::Write, .., move |result| {
            // A buffer that cannot be mapped again is dropped, and the next upload creates its own.
            if result.is_ok() {
                uploads.keep(written);
            }
        });
        self.queue.submit([encoder.finish()]);
    }
}

/// Tests of the kept buffers.
#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies that a kept buffer serves a transfer of its own size and a little less, never more or far less.
    #[test]
    fn test_kept_buffers_fit_transfers_of_about_their_size() {
        let kept = buffer_size(10 * SIZE_STEP - 4);
        assert_eq!(kept, 10 * SIZE_STEP);
        for (size, expected) in [
            (kept, true),
            (kept - 4, true),
            (kept / 2, true),
            (kept + 4, false),
            (kept / 2 - SIZE_STEP, false),
        ] {
            assert_eq!(fits(kept, size), expected, "{size} bytes");
        }
    }

    /// Verifies that transfers bring every byte over and back, also in kept buffers that held a larger frame before,
    /// and that the kept buffers stay under their limit.
    #[tokio::test]
    #[ignore = "requires an available hardware GPU"]
    async fn hardware_transfers_reuse_their_buffers() {
        let runner = WgpuRunner::new().await.expect("hardware GPU");
        for words in [1_000_000_u32, 700_000, 1_000_000, 16] {
            let contents: Vec<u32> = (0..words).map(|word| word ^ words).collect();
            let buffer = runner.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Target"),
                size: u64::from(words) * 4,
                usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            runner.upload(&buffer, bytemuck::cast_slice(&contents));
            let mut encoder = runner.recorder("Transfer");
            let half = u64::from(words) * 2;
            let parts = [(&buffer, half, half), (&buffer, 0, half)];
            let pending = runner.encode_readback(&mut encoder, "Readback", &parts);
            encoder.submit();
            runner.wait_for_gpu().unwrap();
            let read: Vec<u32> = pending
                .read(|bytes| bytemuck::cast_slice(bytes).to_vec())
                .await
                .unwrap();
            let (first, second) = contents.split_at(words as usize / 2);
            assert!(read == [second, first].concat(), "{words} words");
        }
        let count = |kept: &KeptBuffers<MAX_KEPT_BYTES>| kept.0.lock().unwrap().len();
        assert_eq!(count(&runner.transfers.uploads), 1);
        assert_eq!(count(&runner.transfers.readbacks), 1);
        for _ in 0..3 {
            runner
                .transfers
                .readbacks
                .keep(runner.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Large"),
                    size: MAX_KEPT_BYTES / 2,
                    usage: wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
        }
        assert_eq!(count(&runner.transfers.readbacks), 2);
    }
}
