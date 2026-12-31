//! State of the viewer that follows from the depth of the image: where it comes from and the settings that use it.

use opendefocus::datamodel::defocus::DefocusMode;

use crate::{Viewer, processing::ImageDepth};

impl Viewer {
    /// Uses the loaded depth map called `name`: turns Depth mode on, with 1/Z math and without a focus point.
    pub(crate) fn set_depth(&mut self, name: String) {
        self.depth_name = Some(name);
        self.depth_problem = None;
        self.settings.defocus.set_defocus_mode(DefocusMode::Depth);
        self.settings.defocus.use_direct_math = false;
        self.settings.defocus.circle_of_confusion.math = 1;
        self.focus_position = None;
        self.focus_pending = false;
        self.mark_dirty();
    }

    /// Uses the depth that came with a new image, or keeps the reason why it cannot be used.
    pub(crate) fn set_image_depth(&mut self, depth: ImageDepth) {
        match depth {
            ImageDepth::Absent => {}
            ImageDepth::Loaded(channel) => self.set_depth(format!("{channel} in the image")),
            ImageDepth::Unusable(reason) => {
                self.depth_problem = Some(format!("Opened without its depth: {reason}"));
            }
        }
    }

    /// Returns the message for the status bar: what went wrong last, or else, when nothing runs, why the depth of the
    /// image is not used.
    pub(crate) fn problem(&self) -> Option<&str> {
        let depth = self.depth_problem.as_deref().filter(|_| !self.busy);
        self.error.as_deref().or(depth)
    }
}
