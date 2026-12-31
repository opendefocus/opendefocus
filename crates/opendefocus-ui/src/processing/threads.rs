//! Spreads work on the rows of a picture over the available threads.

/// Bands per thread. Cores differ in speed, and the others would wait for the slowest one with one band each.
const BANDS_PER_THREAD: usize = 4;

/// Fills `output`, made of rows of `length` items, on the available threads: `fill` gets the index of a row and the
/// row. The web has no threads and fills them one after the other.
pub(super) fn fill_rows<T: Send>(
    output: &mut [T],
    length: usize,
    fill: impl Fn(usize, &mut [T]) + Sync,
) {
    let length = length.max(1);
    let threads = if cfg!(target_arch = "wasm32") {
        1
    } else {
        std::thread::available_parallelism().map_or(1, usize::from)
    };
    let rows = output.len().div_ceil(length);
    let band = rows.div_ceil(threads * BANDS_PER_THREAD).max(1);
    let fill_band = |(index, rows): (usize, &mut [T])| {
        for (row, items) in rows.chunks_mut(length).enumerate() {
            fill(index * band + row, items);
        }
    };
    let bands = output.chunks_mut(band * length).enumerate();
    if threads == 1 {
        bands.for_each(fill_band);
        return;
    }
    // A poisoned lock means that a band panicked, which the scope passes on.
    let left = std::sync::Mutex::new(bands);
    let next = || left.lock().ok()?.next();
    std::thread::scope(|scope| {
        for _ in 0..threads.min(rows) {
            scope.spawn(|| std::iter::from_fn(next).for_each(fill_band));
        }
    });
}
