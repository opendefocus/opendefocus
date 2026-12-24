//! Tells the user that shaders compile, which can hold up the first frame for seconds.

use super::{HostSuites, OfxImageEffectHandle};
use crate::ofx_sys::OFX_MESSAGE_MESSAGE;
use crate::suites::{clear_persistent_message, host_is_background, set_persistent_message};
use std::cell::Cell;
use std::time::{Duration, Instant};

/// Time that shaders compile before the user is told, so that shaders that the driver kept show nothing.
const PATIENCE: Duration = Duration::from_millis(250);

/// The line on the node while shaders compile. It goes away when this is dropped, also after a failed render.
pub(super) struct CompileNotice<T: Fn(bool)> {
    /// Shows the line, or removes it.
    tell: T,
    /// Since when shaders compile, or `None` when none did at the last look.
    since: Cell<Option<Instant>>,
    /// Whether the line shows.
    shown: Cell<bool>,
}

/// Returns the notice of one render of `effect`. A host without a user or without such messages shows nothing.
pub(super) fn compile_notice(
    suites: &HostSuites,
    effect: OfxImageEffectHandle,
) -> CompileNotice<impl Fn(bool)> {
    CompileNotice::new(move |show| {
        // The render does not depend on a host that refuses the line.
        if !show {
            clear_persistent_message(suites, effect).ok();
        } else if !host_is_background(suites) {
            let text = c"OpenDefocus is compiling shaders. The first render takes longer.";
            set_persistent_message(suites, effect, OFX_MESSAGE_MESSAGE, text).ok();
        }
    })
}

impl<T: Fn(bool)> CompileNotice<T> {
    /// Prepares the notice, which shows and removes its line with `tell`.
    fn new(tell: T) -> Self {
        Self {
            tell,
            since: Cell::new(None),
            shown: Cell::new(false),
        }
    }

    /// Shows the line once `compiling` holds for [`PATIENCE`], and removes it when it no longer does. Call it on the
    /// thread that the host called.
    pub(super) fn update(&self, compiling: bool) {
        if !compiling {
            self.since.set(None);
            self.clear();
            return;
        }
        let since = self.since.get().unwrap_or_else(Instant::now);
        self.since.set(Some(since));
        if since.elapsed() >= PATIENCE && !self.shown.replace(true) {
            (self.tell)(true);
        }
    }

    /// Removes the line if it shows.
    fn clear(&self) {
        if self.shown.replace(false) {
            (self.tell)(false);
        }
    }
}

impl<T: Fn(bool)> Drop for CompileNotice<T> {
    fn drop(&mut self) {
        self.clear();
    }
}

/// Tests of when the line shows.
#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// The line shows once for a long compilation, not for a short one, and never outlives the render.
    #[test]
    fn a_long_compilation_shows_one_line_until_the_render_ends() {
        let told = RefCell::new(Vec::new());
        let notice = CompileNotice::new(|show| told.borrow_mut().push(show));
        notice.update(true);
        notice.update(false);
        assert!(told.borrow().is_empty());
        for _ in 0..2 {
            notice.update(true);
            std::thread::sleep(PATIENCE);
            notice.update(true);
            notice.update(true);
            assert_eq!(told.borrow_mut().pop(), Some(true));
            assert!(told.borrow().is_empty());
            notice.update(false);
            assert_eq!(told.borrow_mut().pop(), Some(false));
        }
        notice.update(true);
        std::thread::sleep(PATIENCE);
        notice.update(true);
        drop(notice);
        assert_eq!(told.into_inner(), [true, false]);
    }
}
