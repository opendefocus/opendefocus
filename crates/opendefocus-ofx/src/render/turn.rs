//! Order and cancellation of renders: instances render one after the other, and a render that the host no longer wants
//! stops, also while it waits for its turn.

use super::Outcome;
use opendefocus::abort::set_aborted;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::Duration;

/// Time between two questions to the host whether to go on.
const ABORT_INTERVAL: Duration = Duration::from_millis(10);
/// Whether an instance renders.
static RENDERING: Mutex<bool> = Mutex::new(false);
/// Wakes the instances that wait when a render ends.
static TURN_ENDED: Condvar = Condvar::new();

/// The right to render, which passes to the next instance when dropped.
pub(super) struct Turn(());

impl Drop for Turn {
    fn drop(&mut self) {
        *rendering() = false;
        TURN_ENDED.notify_one();
    }
}

/// Locks the flag of the current render. A panic cannot leave a flag half written.
fn rendering() -> MutexGuard<'static, bool> {
    RENDERING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Waits until no other instance renders. Every render at the same time needs its own graphics memory: four 1080p nodes
/// took two to three times as much as one after the other, for at most 10% less time.
///
/// # Errors
/// Returns the error of `check_abort`, which is asked while the instance waits.
pub(super) fn take_turn(check_abort: impl Fn() -> Outcome<()>) -> Outcome<Turn> {
    loop {
        // The lock is released before the host is asked, so a host that blocks there cannot keep the turn from passing.
        {
            let (mut rendering, _) = TURN_ENDED
                .wait_timeout_while(rendering(), ABORT_INTERVAL, |rendering| *rendering)
                .unwrap_or_else(PoisonError::into_inner);
            if !*rendering {
                *rendering = true;
                return Ok(Turn(()));
            }
        }
        check_abort()?;
    }
}

/// Runs `render` on another thread and returns what it returns. This thread, which the host called, asks `check_abort`
/// meanwhile, because a host may only answer on its own threads. When it says to stop, the renderer is told.
///
/// The renderer is told through a flag of the whole process, so `_turn` proves that no other instance renders.
///
/// # Errors
/// Returns the error of `check_abort` once the render has stopped.
///
/// # Panics
/// Passes on a panic of `render`.
pub(super) fn run_until_aborted<R: Send>(
    _turn: &Turn,
    check_abort: impl Fn() -> Outcome<()>,
    render: impl FnOnce() -> R + Send,
) -> Outcome<R> {
    let (result, asked) = std::thread::scope(|scope| {
        let (done, rendered) = mpsc::channel::<()>();
        let worker = scope.spawn(move || {
            // Dropped when the render ends, also by a panic, which wakes the thread below.
            let _done = done;
            render()
        });
        let mut asked = Ok(());
        while asked.is_ok()
            && rendered.recv_timeout(ABORT_INTERVAL) == Err(mpsc::RecvTimeoutError::Timeout)
        {
            asked = check_abort();
            if asked.is_err() {
                set_aborted(true);
            }
        }
        (worker.join(), asked)
    });
    set_aborted(false);
    let result = result.unwrap_or_else(|panic| std::panic::resume_unwind(panic));
    asked.map(|()| result)
}

/// Tests of the order and the cancellation, without a renderer.
#[cfg(test)]
mod tests {
    use super::super::Failure;
    use super::*;
    use opendefocus::abort::get_aborted;

    /// Serializes the tests, which share the turn and the abort flag of the process.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// Verifies that a waiting instance gives up when the host asks, and that the turn passes on afterwards.
    #[test]
    fn waiting_for_a_turn_stops_when_the_host_aborts() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let Ok(turn) = take_turn(|| Ok(())) else {
            panic!("nobody renders")
        };
        let waited = take_turn(|| Err(Failure::Aborted));
        assert!(matches!(waited, Err(Failure::Aborted)));
        std::thread::scope(|scope| {
            let next = scope.spawn(|| take_turn(|| Ok(())).is_ok());
            drop(turn);
            assert!(next.join().unwrap());
        });
    }

    /// Verifies that an abort reaches a running render, and that neither it nor a panic affects the next render.
    #[test]
    fn a_running_render_learns_of_an_abort() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let Ok(turn) = take_turn(|| Ok(())) else {
            panic!("nobody renders")
        };
        let stopped = run_until_aborted(
            &turn,
            || Err(Failure::Aborted),
            || {
                while !get_aborted() {
                    std::thread::yield_now();
                }
            },
        );
        assert!(matches!(stopped, Err(Failure::Aborted)));
        assert!(matches!(
            run_until_aborted(&turn, || Ok(()), get_aborted),
            Ok(false)
        ));
        let panicked = std::panic::catch_unwind(|| {
            run_until_aborted(&turn, || Ok(()), || panic!("render")).is_ok()
        });
        assert!(panicked.is_err());
        assert!(!get_aborted());
    }
}
