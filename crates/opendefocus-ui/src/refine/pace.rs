//! Picks the size of a draft from the time that the last short render took, so that drafts keep up with the pointer.

use opendefocus::datamodel::IVector4;
use std::time::Duration;

/// Time that a draft may take. With showing it, the picture then follows a change within 50 ms.
const DRAFT_TIME: Duration = Duration::from_millis(35);
/// Part of a render's time that does not depend on its size.
const FIXED_TIME: Duration = Duration::from_millis(5);
/// Pixels of the first draft, before any time is known: 1920x1080 at half size.
const FIRST_DRAFT_PIXELS: usize = 960 * 540;
/// How many times smaller each side of a draft can be, from the best looking to the fastest.
const FACTORS: [usize; 4] = [1, 2, 4, 8];

/// Speed of the last short render.
#[derive(Default)]
pub(crate) struct Pace {
    /// Pixels and time of that render, or `None` before the first.
    last: Option<(usize, Duration)>,
}

impl Pace {
    /// Notes that a render of `pixels` took `elapsed`.
    pub(crate) fn note(&mut self, pixels: usize, elapsed: Duration) {
        self.last = Some((pixels.max(1), elapsed));
    }

    /// Returns how many times smaller a draft of `region` has to be to take at most [`DRAFT_TIME`]. After a render was
    /// `stopped` it is one size smaller, as stopping took a part of that time.
    pub(crate) fn factor(&self, region: &IVector4, stopped: bool) -> usize {
        let side = |start: i32, end: i32| usize::try_from(end - start).unwrap_or(0);
        let pixels = side(region.x, region.z) * side(region.y, region.w);
        let fits = |factor: usize| {
            let pixels = pixels / (factor * factor);
            self.last.map_or(pixels <= FIRST_DRAFT_PIXELS, |last| {
                expected(last, pixels) <= DRAFT_TIME
            })
        };
        let fastest = FACTORS[FACTORS.len() - 1];
        let factor = FACTORS.into_iter().find(|&factor| fits(factor));
        let factor = factor.unwrap_or(fastest);
        if stopped {
            (factor * 2).min(fastest)
        } else {
            factor
        }
    }
}

/// Returns the time that a render of `pixels` is expected to take after one of `last` pixels and time.
fn expected((last_pixels, elapsed): (usize, Duration), pixels: usize) -> Duration {
    let share = pixels as f32 / last_pixels as f32;
    FIXED_TIME + elapsed.saturating_sub(FIXED_TIME).mul_f32(share)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Region of a whole frame.
    fn frame(width: i32, height: i32) -> IVector4 {
        IVector4 {
            x: 0,
            y: 0,
            z: width,
            w: height,
        }
    }

    /// Checks that the first draft of a small image is the whole image, and that larger frames start smaller.
    #[test]
    fn first_draft_follows_the_size_of_the_frame() {
        let pace = Pace::default();
        assert_eq!(pace.factor(&frame(512, 512), false), 1);
        assert_eq!(pace.factor(&frame(1920, 1080), false), 2);
        assert_eq!(pace.factor(&frame(3840, 2160), false), 4);
    }

    /// Checks that a slow draft makes the next one smaller, and that a fast one makes it larger again.
    #[test]
    fn drafts_follow_the_time_of_the_last_one() {
        let (hd, half) = (frame(1920, 1080), 960 * 540);
        let mut pace = Pace::default();
        pace.note(half, Duration::from_millis(30));
        assert_eq!(pace.factor(&hd, false), 2);
        pace.note(half, Duration::from_millis(60));
        assert_eq!(pace.factor(&hd, false), 4);
        pace.note(half / 4, Duration::from_millis(12));
        assert_eq!(pace.factor(&hd, false), 2);
        pace.note(half, Duration::from_millis(10));
        assert_eq!(pace.factor(&hd, false), 1);
    }

    /// Checks that a compile of shaders in the first draft does not keep the next ones small for good.
    #[test]
    fn one_slow_render_is_forgotten() {
        let hd = frame(1920, 1080);
        let mut pace = Pace::default();
        pace.note(960 * 540, Duration::from_secs(3));
        assert_eq!(pace.factor(&hd, false), 8);
        pace.note(240 * 135, Duration::from_millis(7));
        assert_eq!(pace.factor(&hd, false), 4);
        pace.note(480 * 270, Duration::from_millis(12));
        assert_eq!(pace.factor(&hd, false), 2);
    }

    /// Checks that the draft after a stopped render is one size smaller, down to the smallest.
    #[test]
    fn a_stopped_render_makes_the_next_draft_smaller() {
        let mut pace = Pace::default();
        assert_eq!(pace.factor(&frame(1920, 1080), true), 4);
        pace.note(960 * 540, Duration::from_secs(3));
        assert_eq!(pace.factor(&frame(1920, 1080), true), 8);
    }
}
