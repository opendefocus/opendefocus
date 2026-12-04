//! Completion marks that the block gather sets per workgroup, so that GPU work the system aborted is reported as an
//! error instead of read back as a finished frame.
use crate::error::{Error, Result};

/// Side in pixels of a gather workgroup (`@workgroup_size(8, 8, 1)` in the shader).
pub(super) const GROUP_SIDE: u32 = 8;
/// Passes with marks, in buffer order: far occlusion, then the gather (`COMPLETION_PASSES` in the shader).
const PASSES: u64 = 2;
/// Value of a mark that its workgroup set.
const COMPLETED: f32 = 1.0;

/// Returns the number of workgroups of a gather over a `width` by `height` frame.
fn workgroups(width: u32, height: u32) -> u64 {
    u64::from(width.div_ceil(GROUP_SIDE)) * u64::from(height.div_ceil(GROUP_SIDE))
}

/// Returns the bytes of the completion marks at the end of the output buffer of a `width` by `height` gather.
pub(super) fn marks_size(width: u32, height: u32) -> u64 {
    PASSES * workgroups(width, height) * std::mem::size_of::<f32>() as u64
}

/// Checks the marks read back from a gather: every workgroup of the gather, and of the far occlusion pass when
/// `far_occlusion` ran, must have set its mark.
///
/// # Errors
/// Returns `GpuWorkIncomplete` when a mark is missing.
pub(super) fn check(marks: &[f32], far_occlusion: bool) -> Result<()> {
    let (far, gather) = marks.split_at(marks.len() / 2);
    let checked = if far_occlusion { marks } else { gather };
    if far.len() == gather.len() && checked.iter().all(|&mark| mark == COMPLETED) {
        Ok(())
    } else {
        Err(Error::GpuWorkIncomplete)
    }
}

/// Tests for the mark layout and check.
#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies the mark count of frames that do and do not fill their last workgroups.
    #[test]
    fn test_marks_size_counts_partial_workgroups() {
        assert_eq!(marks_size(8, 8), 8);
        assert_eq!(marks_size(203, 171), 2 * 26 * 22 * 4);
    }

    /// Verifies that a missing mark fails, and that far occlusion marks count only when that pass ran.
    #[test]
    fn test_check_reports_unwritten_marks() {
        assert!(check(&[1.0; 6], true).is_ok());
        assert!(check(&[0.0, 0.0, 0.0, 1.0, 1.0, 1.0], false).is_ok());
        assert!(matches!(
            check(&[0.0, 0.0, 0.0, 1.0, 1.0, 1.0], true),
            Err(Error::GpuWorkIncomplete)
        ));
        assert!(matches!(
            check(&[1.0, 1.0, 1.0, 1.0, 0.0, 1.0], false),
            Err(Error::GpuWorkIncomplete)
        ));
        assert!(check(&[0.0; 4], false).is_err());
    }
}
