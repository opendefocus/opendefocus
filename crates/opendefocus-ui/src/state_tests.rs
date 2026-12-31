//! State tests for the viewer: default evaluation settings, dirty and render gating,
//! worker send failures, and which focus or filter actions are available.

use super::*;
use crate::processing::Pass;

/// Builds a viewer whose worker channels stay open; the job receiver is returned so tests can read sent jobs.
fn viewer() -> (Viewer, Receiver<Job>) {
    let (jobs, input) = mpsc::channel();
    let (_output, results) = mpsc::channel();
    (Viewer::from_channels(jobs, results), input)
}

/// Checks the startup settings: 2D mode, reciprocal depth, disc bokeh and unified quality.
#[test]
fn evaluation_settings_start_in_depth_mode_with_disc_unified_quality() {
    let settings = evaluation_settings();
    assert_eq!(settings.defocus.defocus_mode(), DefocusMode::Twod);
    assert!(!settings.defocus.use_direct_math);
    assert_eq!(settings.defocus.circle_of_confusion.math, 1);
    assert_eq!(settings.bokeh.filter_type(), FilterType::Disc);
    assert_eq!(settings.render.quality(), Quality::Unified);
}

/// Checks that a new viewer has no image and reports the startup status line.
#[test]
fn new_viewer_is_idle_without_image() {
    let (viewer, _input) = viewer();
    assert_eq!(viewer.status, "Load an image to begin");
    assert!(viewer.original.is_none());
    assert!(!viewer.busy);
    assert!(!viewer.dirty);
    assert!(viewer.auto_render);
    assert!(!viewer.can_render());
}

/// Checks that a settings change marks the result dirty and stamps the change time.
#[test]
fn mark_dirty_sets_dirty_and_moves_change_time_forward() {
    let (mut viewer, _input) = viewer();
    let before = viewer.changed_at;
    std::thread::sleep(Duration::from_millis(2));
    viewer.mark_dirty();
    assert!(viewer.dirty);
    assert!(viewer.changed_at > before);
}

/// Checks that rendering is skipped without a visible region or filter preview, and keeps the dirty flag.
#[test]
fn render_without_region_or_filter_preview_sends_nothing() {
    let (mut viewer, input) = viewer();
    viewer.dirty = true;
    viewer.render();
    assert!(viewer.dirty);
    assert!(!viewer.busy);
    assert!(matches!(input.try_recv(), Err(TryRecvError::Empty)));
}

/// Checks that a render of the visible region sends it with the current settings and clears the dirty flags.
#[test]
fn render_sends_visible_region_and_clears_dirty_flags() {
    let (mut viewer, input) = viewer();
    let region = IVector4 {
        x: 0,
        y: 0,
        z: 4,
        w: 3,
    };
    viewer.visible_region = Some(region);
    viewer.dirty = true;
    viewer.viewport_dirty = true;
    viewer.render();
    assert!(!viewer.dirty);
    assert!(!viewer.viewport_dirty);
    assert!(viewer.busy);
    match input.try_recv() {
        Ok(Job::Render {
            region: Some(sent),
            settings,
            pass: Pass::Whole,
        }) => {
            assert_eq!(sent, region);
            assert_eq!(settings, viewer.settings);
        }
        _ => panic!("expected a render job for the visible region"),
    }
}

/// Checks that a filter preview renders even without a visible region.
#[test]
fn filter_preview_renders_without_visible_region() {
    let (mut viewer, input) = viewer();
    viewer
        .settings
        .render
        .filter
        .set_mode(FilterMode::BokehCreator);
    viewer.settings.render.filter.preview = true;
    assert!(viewer.filter_preview_only());
    assert!(viewer.can_render());
    viewer.render();
    assert!(matches!(
        input.try_recv(),
        Ok(Job::Render { region: None, .. })
    ));
}

/// Checks that a render after the worker has stopped records an error and does not stay busy.
#[test]
fn send_after_worker_stopped_records_error() {
    let (mut viewer, input) = viewer();
    drop(input);
    viewer.visible_region = Some(IVector4::default());
    viewer.render();
    assert!(!viewer.busy);
    assert_eq!(
        viewer.error.as_deref(),
        Some("Rendering worker stopped; restart the application")
    );
}

/// Checks that focus picking needs a depth map, depth mode, reciprocal math and no filter preview.
#[test]
fn focus_picking_requires_depth_map_and_no_direct_math_or_preview() {
    let (mut viewer, _input) = viewer();
    viewer.settings.defocus.set_defocus_mode(DefocusMode::Depth);
    assert!(!viewer.can_pick_focus());
    viewer.depth_name = Some("depth.exr".into());
    assert!(viewer.can_pick_focus());
    viewer.settings.defocus.use_direct_math = true;
    assert!(!viewer.can_pick_focus());
    viewer.settings.defocus.use_direct_math = false;
    viewer.settings.render.filter.preview = true;
    assert!(!viewer.can_pick_focus());
}

/// Checks that the filter preview is the only render target only in bokeh-creator mode with preview on.
#[test]
fn filter_preview_only_needs_preview_and_bokeh_creator_mode() {
    let (mut viewer, _input) = viewer();
    assert!(!viewer.filter_preview_only());
    viewer.settings.render.filter.preview = true;
    assert!(!viewer.filter_preview_only());
    viewer
        .settings
        .render
        .filter
        .set_mode(FilterMode::BokehCreator);
    assert!(viewer.filter_preview_only());
}

/// Checks that a cancelled render frees the worker without an error, so the latest settings render next.
#[test]
fn cancelled_render_is_not_an_error() {
    let (jobs, input) = mpsc::channel();
    let (output, results) = mpsc::channel();
    let mut viewer = Viewer::from_channels(jobs, results);
    viewer.busy = true;
    viewer.rendering = true;
    viewer.dirty = true;
    output.send(Ok(Output::Cancelled)).ok();
    viewer.receive(&egui::Context::default());
    assert!(!viewer.busy);
    assert!(!viewer.rendering);
    assert!(viewer.dirty);
    assert!(viewer.error.is_none());
    drop(input);
}

/// Runs one viewer frame with the primary button held at the window centre.
fn frame_with_button_held(ctx: &egui::Context, viewer: &mut Viewer, events: Vec<egui::Event>) {
    let mut frame = eframe::Frame::_new_kittest();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        },
        |ui| eframe::App::ui(viewer, ui, &mut frame),
    );
    output.textures_delta.clear();
}

/// Checks through whole viewer frames that changes made while a pointer button is held render
/// without waiting for release, one render at a time.
#[test]
fn held_pointer_renders_each_change_after_the_previous_render() {
    let ctx = egui::Context::default();
    let (jobs, input) = mpsc::channel();
    let (output, results) = mpsc::channel();
    let mut viewer = Viewer::from_channels(jobs, results);
    viewer.original = Some(ctx.load_texture(
        "source",
        egui::ColorImage::filled([64, 48], egui::Color32::BLACK),
        egui::TextureOptions::default(),
    ));
    let centre = egui::pos2(250.0, 300.0);
    frame_with_button_held(
        &ctx,
        &mut viewer,
        vec![
            egui::Event::PointerMoved(centre),
            egui::Event::PointerButton {
                pos: centre,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
        ],
    );
    assert!(matches!(input.try_recv(), Ok(Job::Render { .. })));
    viewer.mark_dirty();
    frame_with_button_held(&ctx, &mut viewer, Vec::new());
    assert!(matches!(input.try_recv(), Err(TryRecvError::Empty)));
    output
        .send(Ok(Output::Cancelled))
        .expect("viewer receives results");
    frame_with_button_held(&ctx, &mut viewer, Vec::new());
    assert!(matches!(input.try_recv(), Ok(Job::Render { .. })));
}

/// Checks that the scene of the web viewer sets up its camera and lens, and stays small enough to download.
#[test]
fn the_rainy_night_comes_with_its_lens() {
    let sample = &samples::SAMPLES[0];
    let mut settings = evaluation_settings();
    sample.lens.expect("the scene has a lens")(&mut settings);
    assert!(sample.image.len() + sample.depth.expect("a depth").len() < 6_000_000);
    assert_eq!(settings.render.filter.mode(), FilterMode::BokehCreator);
    let coc = &settings.defocus.circle_of_confusion;
    let camera = coc.camera_data.expect("a camera");
    assert_eq!(camera.resolution.width, 1280);
    assert!(settings.post.wet_lens.enable);
}
