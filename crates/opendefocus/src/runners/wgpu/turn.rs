//! Order of the GPU stages of two renders that run at the same time.
use crate::abort::stop_if_aborted;
use crate::error::Result;
use std::sync::{
    Mutex, PoisonError,
    mpsc::{Receiver, Sender, channel},
};

/// When a render may submit its next stage. The GPU works on submissions roughly in their order, and of two renders the
/// one with the most host work after its gather has to get its results first.
#[derive(Debug)]
pub(crate) enum Turn {
    /// The render runs by itself.
    Alone,
    /// The render goes first and tells the other one about every stage it submitted.
    First(Sender<()>),
    /// The render submits each stage after the other render submitted the same one, or ended.
    Second(Mutex<Receiver<()>>),
}

impl Turn {
    /// Returns the turns of the render that goes first and of the one that goes second. The second one waits until the
    /// first one submits or is dropped, so they must run on different threads or one after the other.
    pub(crate) fn pair() -> (Self, Self) {
        let (sender, receiver) = channel();
        (Self::First(sender), Self::Second(Mutex::new(receiver)))
    }

    /// Runs `submit`, which submits one stage, when it is this render's turn.
    ///
    /// # Errors
    /// Returns `AdaptiveCancelled` when the caller asked to stop while this render waited for its turn, or the error of
    /// `submit`.
    pub(super) fn take(&self, submit: impl FnOnce() -> Result<()>) -> Result<()> {
        if let Self::Second(submitted) = self {
            // An error means that the first render ended, and nobody is left to wait for.
            submitted
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv()
                .ok();
            stop_if_aborted()?;
        }
        submit()?;
        if let Self::First(submitted) = self {
            // An error means that the second render ended, and nobody is left to tell.
            submitted.send(()).ok();
        }
        Ok(())
    }
}

/// Tests of the order.
#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies that the second render submits each stage after the first one did, and goes on once that has ended.
    #[test]
    fn test_second_render_follows_the_first() {
        let order = Mutex::new(Vec::new());
        let (first, second) = Turn::pair();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for stage in ["first 1", "first 2"] {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    first
                        .take(|| {
                            order.lock().unwrap().push(stage);
                            Ok(())
                        })
                        .unwrap();
                }
                drop(first);
            });
            for stage in ["second 1", "second 2", "second 3"] {
                second
                    .take(|| {
                        order.lock().unwrap().push(stage);
                        Ok(())
                    })
                    .unwrap();
            }
        });
        let order = order.into_inner().unwrap();
        let position = |stage| order.iter().position(|found| *found == stage).unwrap();
        assert!(position("first 1") < position("second 1"));
        assert!(position("first 2") < position("second 2"));
        assert!(position("second 2") < position("second 3"));
    }
}
