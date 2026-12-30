//! Tests of the order of the steps, of stopping stale renders and of staying idle after the last step.

use super::*;
use crate::processing::Output;
use std::sync::mpsc::{self, Receiver, Sender};
use web_time::Instant;

/// A viewer with a loaded image, and both ends of its worker.
struct Bench {
    /// The viewer.
    viewer: Viewer,
    /// Jobs that the viewer sent.
    jobs: Receiver<Job>,
    /// Sends results to the viewer.
    results: Sender<Result<Output, String>>,
    /// Context of the textures.
    ctx: egui::Context,
}

impl Bench {
    /// Opens a viewer on a changed 1920x1080 image in `quality`.
    fn new(quality: Quality) -> Self {
        Self::with_size(quality, [1920, 1080])
    }

    /// Opens a viewer on a changed image of `size` in `quality`.
    fn with_size(quality: Quality, size: [usize; 2]) -> Self {
        let (sender, jobs) = mpsc::channel();
        let (results, receiver) = mpsc::channel();
        let ctx = egui::Context::default();
        let mut viewer = Viewer::from_channels(sender, receiver);
        let image = egui::ColorImage::filled(size, egui::Color32::BLACK);
        viewer.original =
            Some(ctx.load_texture("source", image.clone(), egui::TextureOptions::default()));
        viewer.original_pixels = Some(image);
        viewer.visible_region = Some(IVector4 {
            x: 0,
            y: 0,
            z: size[0] as i32,
            w: size[1] as i32,
        });
        viewer.settings.render.set_quality(quality);
        viewer.mark_dirty();
        Self {
            viewer,
            jobs,
            results,
            ctx,
        }
    }

    /// Lets the viewer schedule and returns the pass and quality of the render that it sent, if any.
    fn next(&mut self) -> Option<(Pass, Quality)> {
        self.viewer.schedule_auto_render();
        match self.jobs.try_recv() {
            Ok(Job::Render { settings, pass, .. }) => Some((pass, settings.render.quality())),
            _ => None,
        }
    }

    /// Lets the time pass after which the viewer is at rest.
    fn settle(&mut self) {
        if let Some(earlier) = Instant::now().checked_sub(SETTLE) {
            self.viewer.changed_at = earlier;
        }
    }

    /// Answers the running render with a part of `region`, `progress` of the whole.
    fn answer(&mut self, region: IVector4, progress: f32) {
        let running = self.viewer.refinement.running.as_ref();
        let factor = match running.map(|running| running.step) {
            Some(Step::Draft { factor }) => factor,
            _ => 1,
        };
        let size = [
            (region.z - region.x) as usize / factor,
            (region.w - region.y) as usize / factor,
        ];
        let rendered = Rendered {
            preview: egui::ColorImage::filled(size, egui::Color32::WHITE),
            region,
            requested: self.viewer.visible_region.unwrap_or_default(),
            progress,
            elapsed: Duration::from_millis(20),
            initialization: Duration::ZERO,
            device: "test".into(),
        };
        self.results.send(Ok(Output::Render(rendered))).ok();
        self.viewer.receive(&self.ctx);
    }

    /// Answers the running render with the whole visible region.
    fn finish(&mut self) {
        let region = self.viewer.visible_region.unwrap_or_default();
        self.answer(region, 1.0);
    }
}

/// Returns whether `sent` is a draft.
fn is_draft(sent: Option<(Pass, Quality)>) -> bool {
    matches!(sent, Some((Pass::Draft { .. }, Quality::Unified)))
}

/// Checks the steps of an Accurate picture, that each waits for rest, and that nothing follows the last one.
#[test]
fn accurate_follows_unified_follows_a_draft_and_then_nothing() {
    let mut bench = Bench::new(Quality::Accurate);
    assert!(is_draft(bench.next()));
    bench.finish();
    assert!(bench.viewer.refinement.draft.is_some());
    assert_eq!(bench.next(), None, "refining waits until nothing changes");
    assert!(bench.viewer.schedule_auto_render().is_some());
    bench.settle();
    assert!(matches!(
        bench.next(),
        Some((Pass::Tiles { .. }, Quality::Unified))
    ));
    bench.finish();
    assert!(bench.viewer.refinement.draft.is_none());
    assert!(matches!(
        bench.next(),
        Some((Pass::Tiles { .. }, Quality::Accurate))
    ));
    bench.finish();
    assert!(bench.viewer.refinement.is_final());
    assert_eq!(bench.next(), None);
    assert_eq!(
        bench.viewer.schedule_auto_render(),
        None,
        "no more repaints"
    );
}

/// Checks that Unified is the last step when it is the chosen quality.
#[test]
fn unified_is_final_when_chosen() {
    let mut bench = Bench::new(Quality::Unified);
    assert!(is_draft(bench.next()));
    bench.finish();
    bench.settle();
    assert_eq!(bench.next(), Some((Pass::Interruptible, Quality::Unified)));
    bench.viewer.mark_dirty();
    assert_eq!(bench.next(), None);
    assert!(bench.viewer.refinement.stopped, "a change stops it");
    bench.results.send(Ok(Output::Cancelled)).ok();
    bench.viewer.receive(&bench.ctx);
    assert!(is_draft(bench.next()));
    bench.finish();
    bench.settle();
    assert_eq!(bench.next(), Some((Pass::Interruptible, Quality::Unified)));
    bench.finish();
    assert_eq!(bench.next(), None);
}

/// Checks that an image that is fast enough at full size has no draft.
#[test]
fn a_small_image_starts_at_full_size() {
    let mut bench = Bench::with_size(Quality::Unified, [256, 256]);
    assert_eq!(bench.next(), Some((Pass::Whole, Quality::Unified)));
    bench.finish();
    bench.settle();
    assert_eq!(bench.next(), None);
}

/// Checks that a draft ends before the next change renders, so that a drag keeps showing pictures.
#[test]
fn a_draft_is_not_stopped() {
    let mut bench = Bench::new(Quality::Unified);
    assert!(is_draft(bench.next()));
    bench.viewer.mark_dirty();
    assert_eq!(bench.next(), None);
    assert!(!bench.viewer.refinement.stopped);
    bench.finish();
    assert!(is_draft(bench.next()), "the change that came meanwhile");
}

/// Checks that a change stops a refining render, that the picture stays, and that the next draft makes up for the time.
#[test]
fn a_change_stops_refining_and_starts_again() {
    let mut bench = Bench::new(Quality::Accurate);
    bench.next();
    bench.finish();
    bench.settle();
    assert!(bench.next().is_some());
    let left = IVector4 {
        x: 0,
        y: 0,
        z: 960,
        w: 1080,
    };
    bench.answer(left, 0.5);
    assert!(bench.viewer.busy && bench.viewer.refinement.draft.is_some());
    bench.viewer.mark_dirty();
    assert_eq!(bench.next(), None);
    assert!(bench.viewer.refinement.stopped);
    bench.results.send(Ok(Output::Cancelled)).ok();
    bench.viewer.receive(&bench.ctx);
    assert!(bench.viewer.refinement.draft.is_some());
    assert_eq!(
        bench.next(),
        Some((Pass::Draft { factor: 4 }, Quality::Unified))
    );
    bench.finish();
    bench.viewer.mark_dirty();
    assert!(!bench.viewer.refinement.stopped);
}

/// Checks that zooming into a finished picture renders nothing, and that a new part of the image or other inputs do.
#[test]
fn a_finished_picture_is_not_rendered_again() {
    let mut bench = Bench::with_size(Quality::Unified, [256, 256]);
    let whole = bench.viewer.visible_region.expect("a region");
    let part = IVector4 { z: 100, ..whole };
    bench.viewer.visible_region = Some(part);
    assert!(bench.next().is_some());
    bench.finish();
    bench.viewer.visible_region = Some(IVector4 { x: 20, ..part });
    bench.viewer.viewport_dirty = true;
    bench.viewer.mark_dirty();
    assert_eq!(bench.next(), None);
    assert!(!bench.viewer.dirty);
    bench.viewer.visible_region = Some(whole);
    bench.viewer.mark_dirty();
    assert!(bench.next().is_some());
    bench.finish();
    bench.results.send(Ok(Output::Depth("new".into()))).ok();
    bench.viewer.receive(&bench.ctx);
    assert!(bench.next().is_some(), "the depth changed");
}

/// Checks that nothing renders by itself when automatic renders are off, and that the button renders once, as a whole.
#[test]
fn the_button_renders_the_chosen_quality_once() {
    let mut bench = Bench::new(Quality::Accurate);
    bench.viewer.auto_render = false;
    assert_eq!(bench.next(), None);
    assert!(bench.viewer.dirty);
    bench.viewer.render();
    assert!(matches!(
        bench.jobs.try_recv(),
        Ok(Job::Render {
            pass: Pass::Whole,
            ..
        })
    ));
    bench.finish();
    bench.settle();
    assert_eq!(bench.next(), None);
}

/// Checks that the views of the lens and the focus render once, in the chosen quality.
#[test]
fn views_of_the_lens_have_one_step() {
    let mut bench = Bench::new(Quality::Accurate);
    bench
        .viewer
        .settings
        .render
        .set_result_mode(ResultMode::BokehGrid);
    assert_eq!(bench.next(), Some((Pass::Whole, Quality::Accurate)));
    bench.finish();
    bench.settle();
    assert_eq!(bench.next(), None);
}

/// Checks that refining starts under the pointer, else at the focus point, else in the middle.
#[test]
fn refining_starts_where_the_user_looks() {
    let mut bench = Bench::new(Quality::Unified);
    assert_eq!(bench.viewer.refine_from(), [960, 540]);
    bench.viewer.focus_position = Some([10, 20]);
    assert_eq!(bench.viewer.refine_from(), [10, 20]);
    bench.viewer.pointer_pixel = Some([30, 40]);
    assert_eq!(bench.viewer.refine_from(), [30, 40]);
}
