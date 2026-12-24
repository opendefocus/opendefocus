//! The OpenDefocus viewer: an egui application that loads images and depth maps,
//! runs renders on a background worker, and shows the results. It builds for native
//! windows and for the browser through wasm.

/// Settings panels for the viewer controls.
mod controls;
/// Zoom, pan and pixel mapping for the displayed image.
mod image_view;
/// Background job processing: file loading, focus sampling and renders.
mod processing;
/// Built-in sample scenes.
mod samples;
/// Start screen shown before an image is loaded.
mod start_screen;
/// Bottom status panel.
mod status_bar;
/// Palette, spacing and text sizes of the viewer.
mod theme;
/// Top toolbar with the input slots, and the floating view controls.
mod toolbar;
/// Styled widgets shared by the panels.
mod widgets;

/// Layout and interaction tests for the viewer.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod layout_tests;

/// State and availability tests for the viewer.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod state_tests;

use eframe::egui::{self, TextureHandle};
use image_view::{ImageView, viewer_image_at};
#[cfg(test)]
use image_view::{image_pixel, image_region, viewer_image};
use opendefocus::datamodel::{
    IVector4, Settings,
    bokeh_creator::FilterType,
    defocus::DefocusMode,
    render::{FilterMode, Quality, ResultMode},
};
use processing::{InputFile, Job, Output, Processor};
use status_bar::status_bar;
use std::{
    sync::{
        Arc, OnceLock,
        mpsc::{self, Receiver, TryRecvError},
    },
    time::Duration,
};

use web_time::Instant;

/// Time between two looks at what a render does, for the status bar.
const ACTIVITY_INTERVAL: Duration = Duration::from_millis(100);
/// Quiet time after a keyboard or typed edit before it renders automatically or cancels a stale render.
const EDIT_DEBOUNCE: Duration = Duration::from_millis(150);

#[cfg(target_arch = "wasm32")]
use futures_channel::mpsc::UnboundedSender as Sender;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::Sender;

/// Starts the viewer on an HTML canvas in the browser.
///
/// # Errors
///
/// Returns a JavaScript error if the web runner cannot start on `canvas`.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub async fn start(
    canvas: eframe::web_sys::HtmlCanvasElement,
) -> Result<(), wasm_bindgen::JsValue> {
    eframe::WebRunner::new()
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(|cc| Ok(Box::new(Viewer::new(cc)))),
        )
        .await
}

/// Runs the viewer in a native window until it is closed.
///
/// # Errors
///
/// Returns an error when the native window or graphics context cannot be created.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_native() -> eframe::Result {
    eframe::run_native(
        "OpenDefocus",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1200.0, 800.0]),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(Viewer::new(cc)))),
    )
}

/// Root element of the page. `cargo xtask --browser-viewer` picks a scene and waits for its render with attributes on it.
#[cfg(target_arch = "wasm32")]
fn page() -> Option<eframe::web_sys::Element> {
    eframe::web_sys::window()?.document()?.document_element()
}

/// Returns the scene whose name starts with the `data-sample` of the page, or else the first one.
#[cfg(target_arch = "wasm32")]
fn first_sample() -> &'static samples::Sample {
    page()
        .and_then(|page| page.get_attribute("data-sample"))
        .and_then(|name| {
            let mut samples = samples::SAMPLES.iter();
            samples.find(|sample| sample.name.starts_with(&name))
        })
        .unwrap_or(&samples::SAMPLES[0])
}

/// Notes a finished or failed render as `data-render` on the page.
#[cfg(target_arch = "wasm32")]
fn mark_page(result: &Result<Output, String>) {
    let state = match result {
        Ok(Output::Render { complete: true, .. }) => "complete",
        Err(error) => error,
        Ok(_) => return,
    };
    if let Some(page) = page() {
        // The mark is for the check only: the viewer works without it.
        page.set_attribute("data-render", state).ok();
    }
}

/// Application state of the viewer: textures, the channel to the worker, UI flags, and the settings being edited.
#[allow(
    clippy::struct_excessive_bools,
    reason = "the viewer tracks independent UI state flags"
)]
struct Viewer {
    /// Sends jobs to the background worker.
    jobs: Sender<Job>,
    /// Receives outputs and errors from the background worker.
    results: Receiver<Result<Output, String>>,
    /// Render settings the user is editing.
    settings: Settings,
    /// Texture of the loaded source image.
    original: Option<TextureHandle>,
    /// Pixels of the source image, used as the base for progressive render updates.
    original_pixels: Option<egui::ColorImage>,
    /// Texture of the latest render result.
    rendered: Option<TextureHandle>,
    /// Texture of the latest bokeh filter preview.
    filter_preview: Option<TextureHandle>,
    /// Display name of the source image.
    image_name: String,
    /// Display name of the loaded depth map, if any.
    depth_name: Option<String>,
    /// Display name of the loaded bokeh filter image, if any.
    filter_name: Option<String>,
    /// Display name of the loaded image of the dirt on the lens, if any.
    lens_dirt_name: Option<String>,
    /// Status line text.
    status: String,
    /// Last error message, shown in red.
    error: Option<String>,
    /// True while the worker is processing a job.
    busy: bool,
    /// True while the job being processed is a render, which settings changes may cancel.
    rendering: bool,
    /// True when settings changed and the result needs rendering.
    dirty: bool,
    /// Time of the last settings change, used to debounce automatic renders.
    changed_at: Instant,
    /// Whether settings changes render automatically.
    auto_render: bool,
    /// Whether the original image is shown instead of the render.
    show_original: bool,
    /// Whether the controls sheet is open in the compact (phone) layout.
    controls_open: bool,
    /// Zoom and pan state of the image view.
    image_view: ImageView,
    /// Index of the selected control tab.
    tab: u8,
    /// Pixel the user picked as the focus point, if any.
    focus_position: Option<[usize; 2]>,
    /// True when a focus pick still has to be sent to the worker.
    focus_pending: bool,
    /// Part of the image visible in the viewport, which is what gets rendered.
    visible_region: Option<IVector4>,
    /// True when the visible region changed and needs a render.
    viewport_dirty: bool,
    /// True when a render was requested while the worker was busy.
    render_requested: bool,
    /// Row boundary of an in-progress striped render, drawn as a line.
    stripe_boundary: Option<IVector4>,
    /// Version of a newer release, once the check found one. The web viewer never looks for one.
    newer: Arc<OnceLock<String>>,
}

/// Returns the default evaluation settings: depth mode off, reciprocal depth and disc bokeh.
fn evaluation_settings() -> Settings {
    let mut settings = Settings::default();
    settings.defocus.use_direct_math = false;
    settings.defocus.circle_of_confusion.math = 1;
    settings.bokeh.set_filter_type(FilterType::Disc);
    settings
}

/// Draws a labelled combo box over `choices` and updates `value` when the user picks an entry.
///
/// `choices` pairs each value with its display name. Returns true if the selection changed.
fn choose<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut T,
    choices: &[(T, &str)],
) -> bool {
    let mut changed = false;
    egui::ComboBox::from_label(label)
        .selected_text(
            choices
                .iter()
                .find(|(v, _)| v == value)
                .map_or("", |(_, name)| *name),
        )
        .show_ui(ui, |ui| {
            for &(option, name) in choices {
                changed |= ui.selectable_value(value, option, name).changed();
            }
        });
    changed
}

impl Viewer {
    /// Creates the viewer and starts the background worker that runs jobs with a [`Processor`].
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        #[cfg(not(target_arch = "wasm32"))]
        let (jobs, input) = mpsc::channel();
        #[cfg(target_arch = "wasm32")]
        let (jobs, mut input) = futures_channel::mpsc::unbounded();
        let (output, results) = mpsc::channel();
        let context = cc.egui_ctx.clone();
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || {
            let runtime = match tokio::runtime::Runtime::new() {
                Ok(runtime) => runtime,
                Err(error) => {
                    // The receiver is gone when the window closed, so there is nobody to tell.
                    output.send(Err(error.to_string())).ok();
                    context.request_repaint();
                    return;
                }
            };
            let mut processor = Processor::default();
            while let Ok(job) = input.recv() {
                let result = runtime
                    .block_on(processor.process_with_updates(job, |update| {
                        output
                            .send(Ok(update))
                            .map_err(|_| anyhow::anyhow!("Viewer closed"))?;
                        context.request_repaint();
                        Ok(())
                    }))
                    .map_err(|error| format!("{error:#}"));
                if output.send(result).is_err() {
                    break;
                }
                context.request_repaint();
            }
        });
        // shortcut: decoding/preparation share the UI thread; use a Web Worker if large inputs stall it.
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move {
            use futures_util::StreamExt;
            let mut processor = Processor::default();
            while let Some(job) = input.next().await {
                let result = processor
                    .process_with_updates(job, |update| {
                        output
                            .send(Ok(update))
                            .map_err(|_| anyhow::anyhow!("Viewer closed"))?;
                        context.request_repaint();
                        Ok(())
                    })
                    .await
                    .map_err(|error| format!("{error:#}"));
                if output.send(result).is_err() {
                    break;
                }
                context.request_repaint();
            }
        });
        #[cfg_attr(
            not(target_arch = "wasm32"),
            expect(unused_mut, reason = "only the web viewer opens with a scene")
        )]
        let mut viewer = Self::from_channels(jobs, results);
        #[cfg(target_arch = "wasm32")]
        viewer.send(Job::Sample(first_sample()));
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (newer, context) = (Arc::clone(&viewer.newer), cc.egui_ctx.clone());
            opendefocus_update::start_daily("opendefocus-ui", move |version| {
                // Only this call sets the value, so it cannot be set already.
                newer.set(version).ok();
                context.request_repaint();
            });
        }
        viewer
    }

    /// Builds a viewer with default state around the given job sender and result receiver.
    fn from_channels(jobs: Sender<Job>, results: Receiver<Result<Output, String>>) -> Self {
        Self {
            jobs,
            results,
            settings: evaluation_settings(),
            original: None,
            original_pixels: None,
            rendered: None,
            filter_preview: None,
            image_name: String::new(),
            depth_name: None,
            filter_name: None,
            lens_dirt_name: None,
            status: "Load an image to begin".into(),
            error: None,
            busy: false,
            rendering: false,
            dirty: false,
            changed_at: Instant::now(),
            auto_render: true,
            show_original: false,
            controls_open: true,
            image_view: ImageView::default(),
            tab: 0,
            focus_position: None,
            focus_pending: false,
            visible_region: None,
            viewport_dirty: false,
            render_requested: false,
            stripe_boundary: None,
            newer: Arc::default(),
        }
    }

    /// Sends `job` to the worker and marks it busy.
    ///
    /// If the worker has stopped, the error is recorded in the UI instead.
    fn send(&mut self, job: Job) {
        #[cfg(not(target_arch = "wasm32"))]
        let sent = self.jobs.send(job);
        #[cfg(target_arch = "wasm32")]
        let sent = self.jobs.unbounded_send(job);
        match sent {
            Ok(()) => {
                self.busy = true;
                self.stripe_boundary = None;
                self.error = None;
            }
            Err(_) => self.error = Some("Rendering worker stopped; restart the application".into()),
        }
    }

    /// Opens a file dialog and sends `job` with the chosen path.
    ///
    /// Nothing is sent if the dialog is cancelled. In the browser, the job is sent without a path
    /// and the worker opens its own picker.
    fn pick_file(&mut self, job: fn(InputFile) -> Job) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = rfd::FileDialog::new().pick_file() {
            self.send(job(path));
        }
        #[cfg(target_arch = "wasm32")]
        self.send(job(()));
    }

    /// Marks the settings as changed and records the time, so automatic rendering can wait
    /// until the user stops editing.
    fn mark_dirty(&mut self) {
        self.dirty = true;
        self.changed_at = Instant::now();
    }

    /// Sends a render of the visible region with the current settings.
    ///
    /// Clears the abort flag first, so a cancellation meant for the previous render cannot stop
    /// this one. Does nothing unless a filter preview is active or a visible region is known.
    fn render(&mut self) {
        if !self.filter_preview_only() && self.visible_region.is_none() {
            return;
        }
        self.dirty = false;
        self.viewport_dirty = false;
        opendefocus::abort::set_aborted(false);
        self.send(Job::Render {
            settings: self.settings.clone(),
            region: self.visible_region,
        });
        self.rendering = self.busy;
    }

    /// Starts an automatic render of changed settings, or cancels a render they made stale.
    ///
    /// While `dragging`, a render starts as soon as the worker is free and running renders finish,
    /// so the image follows the drag with the latest settings. Other edits wait for
    /// [`EDIT_DEBOUNCE`]; once it passes, a stale render still running is aborted so the final
    /// settings render next.
    ///
    /// Returns how long to wait before checking again, or `None` when nothing waits on time.
    fn schedule_auto_render(&mut self, dragging: bool) -> Option<Duration> {
        if !(self.auto_render || self.viewport_dirty)
            || !self.dirty
            || !self.can_render()
            || (self.visible_region.is_none() && !self.filter_preview_only())
        {
            return None;
        }
        let quiet = self.changed_at.elapsed();
        if !dragging && quiet < EDIT_DEBOUNCE {
            return Some(EDIT_DEBOUNCE.saturating_sub(quiet));
        }
        if !self.busy {
            self.render();
        } else if self.rendering && !dragging {
            opendefocus::abort::set_aborted(true);
        }
        None
    }

    /// Applies all pending worker results to the viewer state without blocking.
    fn receive(&mut self, ctx: &egui::Context) {
        loop {
            match self.results.try_recv() {
                Ok(result) => {
                    self.busy = matches!(
                        &result,
                        Ok(Output::Render {
                            complete: false,
                            ..
                        })
                    );
                    if !self.busy {
                        self.rendering = false;
                        self.stripe_boundary = None;
                    }
                    #[cfg(target_arch = "wasm32")]
                    mark_page(&result);
                    self.apply_result(ctx, result);
                }
                Err(TryRecvError::Disconnected) => {
                    self.busy = false;
                    self.rendering = false;
                    self.stripe_boundary = None;
                    self.error = Some("Rendering worker stopped; restart the application".into());
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
    }

    /// Applies one worker result to the viewer state.
    fn apply_result(&mut self, ctx: &egui::Context, result: Result<Output, String>) {
        match result {
            Ok(Output::Cancelled) => {}
            Ok(Output::Focus { x, y, value }) => {
                self.settings.defocus.circle_of_confusion.focal_plane = value;
                self.status = format!("Focus at ({x}, {y}): {value}");
                self.mark_dirty();
            }
            Ok(Output::Sample {
                sample,
                preview,
                maximum,
            }) => {
                self.apply_sample(ctx, sample, preview, maximum);
            }
            Ok(Output::Image { name, preview }) => {
                self.set_image(ctx, name, preview);
            }
            Ok(Output::Depth(name)) => {
                self.depth_name = Some(name);
                self.settings.defocus.set_defocus_mode(DefocusMode::Depth);
                self.settings.defocus.use_direct_math = false;
                self.settings.defocus.circle_of_confusion.math = 1;
                self.focus_position = None;
                self.focus_pending = false;
                self.mark_dirty();
            }
            Ok(Output::DepthCleared) => {
                self.depth_name = None;
                self.settings.defocus.set_defocus_mode(DefocusMode::Twod);
                self.settings.render.set_result_mode(ResultMode::Result);
                self.mark_dirty();
            }
            Ok(Output::Filter(name)) => {
                self.filter_name = Some(name);
                self.settings.render.filter.set_mode(FilterMode::Image);
                self.settings.render.filter.preview = false;
                self.mark_dirty();
            }
            Ok(Output::FilterCleared) => {
                self.filter_name = None;
                self.settings.render.filter.set_mode(FilterMode::Simple);
                self.settings.render.filter.preview = false;
                self.mark_dirty();
            }
            Ok(Output::LensDirt(name)) => {
                self.lens_dirt_name = Some(name);
                self.settings.non_uniform.lens_dirt.enable = true;
                self.mark_dirty();
            }
            Ok(Output::LensDirtCleared) => {
                self.lens_dirt_name = None;
                self.settings.non_uniform.lens_dirt.enable = false;
                self.mark_dirty();
            }
            Ok(Output::FilterPreview {
                preview,
                elapsed,
                device,
            }) => {
                self.apply_filter_preview(ctx, preview, elapsed, &device);
            }
            Ok(Output::Render {
                preview,
                region,
                requested,
                complete,
                elapsed,
                initialization,
                device,
            }) => {
                self.apply_render(
                    ctx,
                    preview,
                    (region, requested),
                    complete,
                    (elapsed, initialization),
                    &device,
                );
            }
            Err(error) => self.error = Some(error),
        }
    }

    /// Replaces the state with a bundled sample scene and its evaluation settings.
    fn apply_sample(
        &mut self,
        ctx: &egui::Context,
        sample: &'static samples::Sample,
        preview: egui::ColorImage,
        maximum: f32,
    ) {
        self.settings = evaluation_settings();
        self.settings.defocus.circle_of_confusion.size = 10.0;
        self.settings.defocus.circle_of_confusion.max_size = maximum;
        self.filter_name = None;
        self.lens_dirt_name = None;
        self.set_image(ctx, sample.name.to_owned(), preview);
        if sample.depth.is_some() {
            self.depth_name = Some(if sample.direct_coc {
                format!("{} (bundled direct CoC)", sample.name)
            } else {
                format!("{} (bundled depth)", sample.name)
            });
            self.settings.defocus.set_defocus_mode(DefocusMode::Depth);
            if sample.direct_coc {
                self.settings.defocus.use_direct_math = true;
                self.settings.defocus.circle_of_confusion.max_size = maximum;
                self.settings.defocus.camera_max_size = maximum;
            }
            if let Some(set_up) = sample.lens {
                set_up(&mut self.settings);
            }
        }
    }

    /// Shows the rendered bokeh filter preview and reports its render time.
    fn apply_filter_preview(
        &mut self,
        ctx: &egui::Context,
        preview: egui::ColorImage,
        elapsed: Duration,
        device: &str,
    ) {
        self.status = format!(
            "Filter {} × {} | {:.1} ms | {}: {}",
            preview.resolution()[0],
            preview.resolution()[1],
            elapsed.as_secs_f64() * 1000.0,
            "WGPU",
            device
        );
        if self
            .filter_preview
            .as_ref()
            .is_none_or(|texture| texture.resolution() != preview.resolution())
        {
            self.image_view = ImageView::default();
        }
        self.filter_preview =
            Some(ctx.load_texture("filter-preview", preview, egui::TextureOptions::default()));
    }

    /// Merges a rendered region into the result texture and updates the status line.
    fn apply_render(
        &mut self,
        ctx: &egui::Context,
        preview: egui::ColorImage,
        (region, requested): (IVector4, IVector4),
        complete: bool,
        (elapsed, initialization): (Duration, Duration),
        device: &str,
    ) {
        self.stripe_boundary = (!complete).then_some(region);
        let megapixels =
            ((requested.z - requested.x) as f64 * (region.w - requested.y) as f64) / 1e6;
        let progress = (region.w - requested.y) as f64 / (requested.w - requested.y) as f64 * 100.0;
        self.status = format!(
            "Adaptive renderer | {} × {} | {:.0}% | {:.1} ms | {:.2} MP/s | {:.1} ms init | {}: {}",
            requested.z - requested.x,
            requested.w - requested.y,
            progress,
            elapsed.as_secs_f64() * 1000.0,
            megapixels / elapsed.as_secs_f64().max(f64::EPSILON),
            initialization.as_secs_f64() * 1000.0,
            "WGPU",
            device
        );
        if let Some(original) = &self.original_pixels {
            let texture = self.rendered.get_or_insert_with(|| {
                ctx.load_texture("result", original.clone(), egui::TextureOptions::default())
            });
            texture.set_partial(
                [region.x as usize, region.y as usize],
                preview,
                egui::TextureOptions::default(),
            );
        }
    }

    /// Shows `preview` as the new source image.
    ///
    /// Resets the view, render output, focus and depth link, and sets the evaluation defaults.
    fn set_image(&mut self, ctx: &egui::Context, name: String, preview: egui::ColorImage) {
        self.focus_position = None;
        self.focus_pending = false;
        self.image_view = ImageView::default();
        self.visible_region = None;
        self.status = format!("{} × {}", preview.resolution()[0], preview.resolution()[1]);
        self.settings.render.center.x = preview.resolution()[0] as f32 * 0.5;
        self.settings.render.center.y = preview.resolution()[1] as f32 * 0.5;
        self.original =
            Some(ctx.load_texture("original", preview.clone(), egui::TextureOptions::default()));
        self.original_pixels = Some(preview);
        self.rendered = None;
        self.filter_preview = None;
        self.image_name = name;
        self.depth_name = None;
        self.settings.defocus.set_defocus_mode(DefocusMode::Twod);
        self.settings.defocus.use_direct_math = false;
        self.settings.defocus.circle_of_confusion.math = 1;
        self.settings.render.set_result_mode(ResultMode::Result);
        self.mark_dirty();
    }

    /// Returns true when a focus point can be picked: a depth map is loaded, depth mode is active,
    /// and direct math and the filter preview are off.
    fn can_pick_focus(&self) -> bool {
        self.depth_name.is_some()
            && self.settings.defocus.defocus_mode() == DefocusMode::Depth
            && !self.settings.defocus.use_direct_math
            && !self.settings.render.filter.preview
    }

    /// Returns true when the bokeh filter preview is the only thing to render.
    fn filter_preview_only(&self) -> bool {
        self.settings.render.filter.preview
            && self.settings.render.filter.mode() == FilterMode::BokehCreator
    }

    /// Returns what the worker does now, or `None` when it waits.
    fn activity(&self) -> Option<&'static str> {
        // A browser compiles in the background without telling, so there the first render counts as compiling.
        let first_in_browser = cfg!(target_arch = "wasm32") && self.rendered.is_none();
        self.busy.then(|| {
            if self.rendering && (first_in_browser || opendefocus::is_compiling_shaders()) {
                "Compiling shaders. The first render takes longer."
            } else {
                "Processing…"
            }
        })
    }

    /// Returns true when an image is loaded or the filter preview can run.
    fn can_render(&self) -> bool {
        self.original.is_some() || self.filter_preview_only()
    }
}

impl eframe::App for Viewer {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.receive(&ctx);
        let compact = ctx.content_rect().width() < controls::COMPACT_WIDTH;
        self.files_panel(ui, compact);
        status_bar(
            ui,
            &self.status,
            self.dirty,
            self.activity(),
            self.error.as_deref(),
            self.newer.get().map(String::as_str),
        );
        self.controls_panel(ui, compact);
        let picking = self.can_pick_focus();
        let focus_position = if self.settings.defocus.defocus_mode() == DefocusMode::Depth
            && !self.settings.render.filter.preview
        {
            self.original.as_ref().map(|image| {
                self.focus_position
                    .unwrap_or([image.resolution()[0] / 2, image.resolution()[1] / 2])
            })
        } else {
            None
        };
        let stripe = if self.show_original {
            None
        } else {
            self.stripe_boundary
        };
        let mut picked = None;
        let mut visible = None;
        let canvas = egui::Frame::central_panel(ui.style()).fill(theme::CANVAS);
        egui::CentralPanel::default().frame(canvas).show(ui, |ui| {
            let texture = if self.show_original {
                self.original.as_ref()
            } else if self.filter_preview_only() {
                self.filter_preview.as_ref().or(self.original.as_ref())
            } else {
                self.rendered.as_ref().or(self.original.as_ref())
            };
            if let Some(texture) = texture {
                let canvas = ui.max_rect();
                let rect = self.image_view.image_rect(ui, texture.resolution_vec2());
                (picked, visible) =
                    viewer_image_at(ui, texture, rect, picking, stripe, focus_position);
                self.view_controls(ui, canvas);
            } else {
                self.start_screen(ui);
            }
        });
        if visible != self.visible_region {
            self.visible_region = visible;
            if visible.is_some() {
                self.viewport_dirty = true;
                self.mark_dirty();
            }
        }
        if let Some([x, y]) = picked
            && self.focus_position != Some([x, y])
        {
            self.focus_position = Some([x, y]);
            self.focus_pending = true;
        }
        if self.focus_pending && !self.busy && picking {
            self.focus_pending = false;
            if let Some([x, y]) = self.focus_position {
                self.send(Job::PickFocus { x, y });
            }
        }
        if self.render_requested && !self.busy && self.can_render() {
            self.render_requested = false;
            self.render();
        }
        let dragging = ctx.input(|i| i.pointer.any_down());
        if let Some(wait) = self.schedule_auto_render(dragging) {
            ctx.request_repaint_after(wait);
        }
        if self.rendering {
            // Compiling starts and ends without a result to wake the viewer.
            ctx.request_repaint_after(ACTIVITY_INTERVAL);
        }
    }
}
