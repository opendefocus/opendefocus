//! Shows every change at once and refines the picture while the viewer is at rest: a draft at reduced size first, then
//! Unified at full size, then Accurate when that is the chosen quality.

/// The draft picture in the place of the last full-size render.
mod draft;
/// Which size a draft gets.
mod pace;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

pub(crate) use draft::DraftPicture;
pub(crate) use pace::Pace;

use crate::{
    Viewer,
    processing::{Job, Pass, Rendered},
};
use eframe::egui;
use opendefocus::datamodel::{
    IVector4, Settings,
    render::{Quality, ResultMode},
};
use std::time::Duration;

/// Quiet time after the last change before the picture is refined.
pub(crate) const SETTLE: Duration = Duration::from_millis(150);

/// A step from the first picture to the final one. Each replaces the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Unified at a `factor` smaller size, which keeps up with the pointer.
    Draft {
        /// How many times smaller each side is.
        factor: usize,
    },
    /// Unified at full size.
    Unified,
    /// Accurate at full size.
    Accurate,
}

impl Step {
    /// Returns the step at full size that renders `quality`.
    fn of(quality: Quality) -> Self {
        match quality {
            Quality::Unified => Self::Unified,
            Quality::Accurate => Self::Accurate,
        }
    }

    /// Returns the step after this one when `quality` is the final one, or `None` when this is the last.
    fn next(self, quality: Quality) -> Option<Self> {
        match self {
            Self::Draft { .. } => Some(Self::Unified),
            Self::Unified if quality == Quality::Accurate => Some(Self::Accurate),
            Self::Unified | Self::Accurate => None,
        }
    }

    /// Returns the name of the step for the status bar.
    fn label(self) -> String {
        match self {
            Self::Draft { factor } => format!("Draft 1/{factor}"),
            Self::Unified => "Unified".into(),
            Self::Accurate => "Accurate".into(),
        }
    }
}

/// When a render that a change made stale stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// Never: it is so short that it finishes, so that a drag keeps moving.
    Never,
    /// Once the pointer is released and nothing changed for [`SETTLE`]. A drag keeps showing pictures, however long
    /// each takes, and the final one does not wait for a stale one.
    AtRest,
    /// At once, as the picture that shows the change is much faster.
    AtOnce,
}

/// The render that the worker is busy with.
#[derive(Clone)]
struct Running {
    /// Step that it renders.
    step: Step,
    /// Settings that it was asked for, before the step changed them.
    settings: Settings,
    /// Part of the image that it renders.
    region: Option<IVector4>,
    /// How it is rendered.
    pass: Pass,
    /// When it stops once it is stale.
    stop: Stop,
}

/// Where the viewer is between the first picture of a change and the final one.
#[derive(Default)]
pub(crate) struct Refinement {
    /// Render that the worker is busy with.
    running: Option<Running>,
    /// Step to render once nothing changed for [`SETTLE`].
    waiting: Option<Step>,
    /// Render that was stopped. It starts again when no change follows, as after a focus pick that failed.
    interrupted: Option<Running>,
    /// Settings and region of the final picture that the result texture holds.
    finished: Option<(Settings, IVector4)>,
    /// Speed of the last short render.
    pace: Pace,
    /// Whether the last render was stopped, so that the time to stop it already counts towards the next picture.
    stopped: bool,
    /// Draft on screen.
    pub(crate) draft: Option<DraftPicture>,
}

impl Refinement {
    /// Forgets the pictures, after an input changed that the settings do not show.
    pub(crate) fn reset(&mut self) {
        self.waiting = None;
        self.interrupted = None;
        self.finished = None;
    }

    /// Returns whether no better picture follows the last one.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn is_final(&self) -> bool {
        self.waiting.is_none() && self.interrupted.is_none()
    }

    /// Returns whether the result texture holds the final picture of `region` with `settings`.
    fn shows(&self, settings: &Settings, region: Option<IVector4>) -> bool {
        let (Some((finished, covered)), Some(region)) = (&self.finished, region) else {
            return false;
        };
        covered.x <= region.x
            && covered.y <= region.y
            && covered.z >= region.z
            && covered.w >= region.w
            && finished == settings
    }
}

impl Viewer {
    /// Returns whether the picture is refined in steps. The views of the lens and the focus are drawn in one go, because
    /// they do not show the shot.
    fn refines(&self) -> bool {
        let render = &self.settings.render;
        render.result_mode() == ResultMode::Result && !render.filter.preview
    }

    /// Returns the step that shows a change first: a draft, or a render at full size when that is fast enough.
    fn first_step(&self) -> Step {
        let quality = self.settings.render.quality();
        let Some(region) = self.visible_region.filter(|_| self.refines()) else {
            return Step::of(quality);
        };
        match self
            .refinement
            .pace
            .factor(&region, self.refinement.stopped)
        {
            1 => Step::Unified,
            factor => Step::Draft { factor },
        }
    }

    /// Renders the visible region once in the chosen quality, as a whole, so that its time can be compared.
    pub(crate) fn render(&mut self) {
        let step = Step::of(self.settings.render.quality());
        self.start(step, Pass::Whole, Stop::AtOnce);
    }

    /// Sends the render of `step` in `pass` with the current settings, which gives way to the next change as `stop` says.
    ///
    /// Clears the abort flag first, so a cancellation meant for the previous render cannot stop
    /// this one. Does nothing unless a filter preview is active or a visible region is known.
    fn start(&mut self, step: Step, pass: Pass, stop: Stop) {
        if !self.filter_preview_only() && self.visible_region.is_none() {
            return;
        }
        self.dirty = false;
        self.viewport_dirty = false;
        opendefocus::abort::set_aborted(false);
        let mut settings = self.settings.clone();
        if step != Step::Accurate {
            settings.render.set_quality(Quality::Unified);
        }
        self.send(Job::Render {
            settings,
            region: self.visible_region,
            pass,
        });
        self.rendering = self.busy;
        if !matches!(step, Step::Draft { .. }) {
            // The render replaces the picture that was finished, from its first tile on.
            self.refinement.finished = None;
        }
        self.refinement.stopped = false;
        self.refinement.waiting = None;
        self.refinement.interrupted = None;
        self.refinement.running = self.busy.then(|| Running {
            step,
            settings: self.settings.clone(),
            region: self.visible_region,
            pass,
            stop,
        });
    }

    /// Starts the render that is due: the first picture of a change at once, and the next step when the viewer is at
    /// rest. Stops a render that a change made stale, unless it is short. `dragging` tells whether a pointer button is
    /// held.
    ///
    /// Returns how long to wait before checking again, or `None` when nothing waits on time.
    pub(crate) fn schedule_auto_render(&mut self, dragging: bool) -> Option<Duration> {
        let automatic = self.auto_render || self.viewport_dirty;
        if self.busy {
            let stale = self.focus_pending || self.render_requested || (self.dirty && automatic);
            let stop = self.refinement.running.as_ref().map(|running| running.stop);
            let wait = match stop.filter(|_| stale && !self.refinement.stopped)? {
                Stop::Never => return None,
                Stop::AtRest if dragging => return None,
                Stop::AtRest => SETTLE.saturating_sub(self.changed_at.elapsed()),
                Stop::AtOnce => Duration::ZERO,
            };
            if !wait.is_zero() {
                return Some(wait);
            }
            self.refinement.stopped = true;
            opendefocus::abort::set_aborted(true);
            return None;
        }
        if !self.can_render() || (self.visible_region.is_none() && !self.filter_preview_only()) {
            return None;
        }
        if self.dirty {
            if !automatic {
                return None;
            }
            if self.refinement.shows(&self.settings, self.visible_region) {
                // Moving over a finished picture, or back to its settings, needs no render.
                self.dirty = false;
                self.viewport_dirty = false;
                self.refinement.waiting = None;
                self.refinement.interrupted = None;
                self.refinement.draft = None;
                return None;
            }
            let step = self.first_step();
            let pass = match step {
                Step::Draft { factor } => Pass::Draft { factor },
                Step::Unified | Step::Accurate => Pass::Whole,
            };
            let stop = if self.refines() {
                Stop::Never
            } else {
                Stop::AtRest
            };
            self.start(step, pass, stop);
            return None;
        }
        if let Some(Running {
            step, pass, stop, ..
        }) = self.refinement.interrupted.take()
        {
            self.go_on(step, pass, stop);
            return None;
        }
        let step = self.refinement.waiting?;
        let quiet = self.changed_at.elapsed();
        if quiet < SETTLE {
            return Some(SETTLE.saturating_sub(quiet));
        }
        // Tiles of Unified differ slightly from the whole render, so the final picture is rendered as a whole.
        let is_final = step.next(self.settings.render.quality()).is_none();
        let pass = if step == Step::Unified && is_final {
            Pass::Interruptible
        } else {
            Pass::Tiles {
                from: self.refine_from(),
            }
        };
        self.go_on(step, pass, Stop::AtOnce);
        None
    }

    /// Starts a render that follows from an earlier change, so an error since then stays on screen.
    fn go_on(&mut self, step: Step, pass: Pass, stop: Stop) {
        let error = self.error.take();
        self.start(step, pass, stop);
        self.error = self.error.take().or(error);
    }

    /// Returns the pixel around which the picture is refined first: under the pointer, else the focus point, else the
    /// middle of what is visible.
    fn refine_from(&self) -> [i32; 2] {
        let point = self.pointer_pixel.or(self.focus_position);
        if let Some([x, y]) = point {
            return [x as i32, y as i32];
        }
        let region = self.visible_region.unwrap_or_default();
        [
            i32::midpoint(region.x, region.z),
            i32::midpoint(region.y, region.w),
        ]
    }

    /// Notes that the running render ended, and which step follows when it was `completed`.
    pub(crate) fn end_render(&mut self, completed: bool) {
        let Some(running) = self.refinement.running.take() else {
            return;
        };
        if !completed {
            self.refinement.interrupted = self.refinement.stopped.then_some(running);
            return;
        }
        let quality = running.settings.render.quality();
        // A view of the lens or the focus has a single step.
        self.refinement.waiting = running.step.next(quality).filter(|_| self.refines());
        if self.refinement.waiting.is_none()
            && self.refines()
            && let Some(region) = running.region
        {
            self.refinement.finished = Some((running.settings, region));
        }
    }

    /// Shows a rendered region and updates the status line. A draft takes the place of the result until the full-size
    /// render that follows is complete.
    pub(crate) fn apply_render(&mut self, ctx: &egui::Context, rendered: Rendered) {
        let refines = self.refines();
        let running = self.refinement.running.as_ref();
        let step = running.map(|running| running.step);
        self.status = status(step, &rendered);
        // Tiles and Accurate take another time per pixel than a draft.
        let short = running.is_some_and(|running| running.stop == Stop::Never && refines);
        if short && step != Some(Step::Accurate) {
            self.refinement
                .pace
                .note(rendered.preview.pixels().len(), rendered.elapsed);
        }
        let Some(original) = &self.original_pixels else {
            return;
        };
        if let Some(Step::Draft { .. }) = step {
            self.refinement.draft = Some(DraftPicture::new(
                ctx,
                self.refinement.draft.take(),
                rendered.preview,
                rendered.region,
            ));
            return;
        }
        let texture = self.rendered.get_or_insert_with(|| {
            ctx.load_texture("result", original.clone(), egui::TextureOptions::default())
        });
        texture.set_partial(
            [rendered.region.x as usize, rendered.region.y as usize],
            rendered.preview,
            egui::TextureOptions::default(),
        );
        if rendered.progress >= 1.0 {
            self.refinement.draft = None;
        } else if let Some(draft) = &mut self.refinement.draft {
            draft.replace(rendered.region);
        }
    }
}

/// Returns the status line for `rendered`, which shows `step`.
fn status(step: Option<Step>, rendered: &Rendered) -> String {
    let requested = rendered.requested;
    let (width, height) = (requested.z - requested.x, requested.w - requested.y);
    let megapixels = f64::from(width) * f64::from(height) * f64::from(rendered.progress) / 1e6;
    let label = step.map_or_else(|| "Adaptive renderer".into(), Step::label);
    format!(
        "{label} | {width} × {height} | {:.0}% | {:.1} ms | {:.2} MP/s | {:.1} ms init | WGPU: {}",
        rendered.progress * 100.0,
        rendered.elapsed.as_secs_f64() * 1000.0,
        megapixels / rendered.elapsed.as_secs_f64().max(f64::EPSILON),
        rendered.initialization.as_secs_f64() * 1000.0,
        rendered.device
    )
}
