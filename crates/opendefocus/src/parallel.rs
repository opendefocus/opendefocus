//! Runs independent host work on several threads, or on the calling thread where the platform has none.

/// Smallest number of items worth a thread of its own.
const MIN_BAND: usize = 4096;

/// Returns how many tasks to split work into: the available threads, or one on the web.
pub(crate) fn thread_count() -> usize {
    if cfg!(target_arch = "wasm32") {
        1
    } else {
        std::thread::available_parallelism().map_or(1, usize::from)
    }
}

/// Runs `tasks` at the same time and returns their results in order. The web has no threads and runs them one after
/// the other. A panic of a task is resumed on the calling thread.
pub(crate) fn run_all<R: Send, F: FnOnce() -> R + Send>(tasks: Vec<F>) -> Vec<R> {
    if cfg!(target_arch = "wasm32") || tasks.len() < 2 {
        return tasks.into_iter().map(|task| task()).collect();
    }
    std::thread::scope(|scope| {
        let handles: Vec<_> = tasks.into_iter().map(|task| scope.spawn(task)).collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}

#[cfg(feature = "wgpu")]
/// Runs `tasks` on all threads and returns their results in order. A thread that is done takes the next task, so tasks
/// of uneven length, and cores of uneven speed, do not keep the others waiting.
pub(crate) fn run_queue<R: Send, F: FnOnce() -> R + Send>(tasks: Vec<F>) -> Vec<R> {
    let threads = thread_count().min(tasks.len());
    let queue = std::sync::Mutex::new(tasks.into_iter().enumerate());
    let next = || {
        let mut queue = queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        queue.next()
    };
    let next = &next;
    let mut results: Vec<(usize, R)> = run_all(
        (0..threads)
            .map(|_| {
                move || {
                    std::iter::from_fn(next)
                        .map(|(index, task)| (index, task()))
                        .collect::<Vec<_>>()
                }
            })
            .collect(),
    )
    .into_iter()
    .flatten()
    .collect();
    results.sort_unstable_by_key(|&(index, _)| index);
    results.into_iter().map(|(_, result)| result).collect()
}

#[cfg(feature = "wgpu")]
/// Splits `0..count` into one range per thread, each a multiple of `unit` items long except the last, runs `work` on
/// them at the same time and returns the results in order.
pub(crate) fn map_bands<R: Send>(
    count: usize,
    unit: usize,
    work: impl Fn(std::ops::Range<usize>) -> R + Sync,
) -> Vec<R> {
    let band = band_length(count, unit);
    let work = &work;
    run_all(
        (0..count)
            .step_by(band)
            .map(|start| move || work(start..(start + band).min(count)))
            .collect(),
    )
}

/// Fills `output` in bands of whole `unit`s at the same time. `work` gets the index of the first item and the band.
pub(crate) fn fill_bands<T: Send>(
    output: &mut [T],
    unit: usize,
    work: impl Fn(usize, &mut [T]) + Sync,
) {
    let band = band_length(output.len(), unit);
    let work = &work;
    run_all(
        output
            .chunks_mut(band)
            .enumerate()
            .map(|(index, chunk)| move || work(index * band, chunk))
            .collect(),
    );
}

#[cfg(feature = "wgpu")]
/// Returns a copy of `values`, made in bands at the same time. A GPU readback is copied into fresh memory, and one
/// thread copying a full frame spends most of its time faulting that memory in.
pub(crate) fn copied<T: bytemuck::Pod + Send + Sync>(values: &[T]) -> Vec<T> {
    let mut copy: Vec<T> = bytemuck::zeroed_vec(values.len());
    fill_bands(&mut copy, 1, |start, band| {
        band.copy_from_slice(&values[start..start + band.len()]);
    });
    copy
}

#[cfg(feature = "wgpu")]
/// Rows per thread of an array of `dim`, which has at least one.
pub(crate) fn band_rows((rows, columns, channels): (usize, usize, usize)) -> usize {
    let row = (columns * channels).max(1);
    (band_length(rows * row, row) / row).max(1)
}

/// Length of a band of `count` items: whole `unit`s, at least [`MIN_BAND`] items.
fn band_length(count: usize, unit: usize) -> usize {
    count
        .div_ceil(thread_count())
        .max(MIN_BAND)
        .next_multiple_of(unit.max(1))
}

#[cfg(test)]
/// Tests for the band helpers.
mod tests {
    use super::*;

    #[cfg(feature = "wgpu")]
    #[test]
    /// Verifies that a queue runs every task once and returns the results in order.
    fn a_queue_keeps_the_order_of_its_results() {
        for count in [0, 1, 100] {
            let results = run_queue((0..count).map(|index| move || index * 2).collect());
            assert!(results.into_iter().eq((0..count).map(|index| index * 2)));
        }
    }

    #[test]
    /// Verifies that bands cover every item once, in order and in whole units.
    fn bands_cover_every_item_in_order() {
        for count in [0, 1, MIN_BAND, 10 * MIN_BAND + 7] {
            let ranges = map_bands(count, 10, |range| range);
            assert!(ranges.iter().all(|range| range.start % 10 == 0));
            let covered: Vec<usize> = ranges.into_iter().flatten().collect();
            assert!(covered.into_iter().eq(0..count));
            let mut output = vec![0; count];
            fill_bands(&mut output, 10, |first, band| {
                for (offset, value) in band.iter_mut().enumerate() {
                    *value = first + offset;
                }
            });
            assert!(output.into_iter().eq(0..count));
            let values: Vec<u32> = (0..count as u32).collect();
            assert_eq!(copied(&values), values);
        }
    }
}
