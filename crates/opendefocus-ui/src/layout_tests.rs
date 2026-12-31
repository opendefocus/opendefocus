//! Layout and interaction tests for the viewer: depth-load state, zoom and pan, focus
//! picking, the draft over the result and the status bar.

use super::*;

/// Checks that a sample or depth load switches to depth mode with 1/Z math, whatever the previous settings.
#[test]
fn every_depth_load_resets_direct_math_to_one_over_z() {
    let ctx = egui::Context::default();
    let (jobs, _input) = mpsc::channel();
    let (output, results) = mpsc::channel();
    let mut viewer = Viewer::from_channels(jobs, results);
    assert!(!viewer.settings.defocus.use_direct_math);
    assert_eq!(viewer.settings.defocus.circle_of_confusion.math, 1);
    for result in [
        Output::Sample {
            sample: &samples::SAMPLES[3],
            preview: egui::ColorImage::new([2, 2], vec![egui::Color32::BLACK; 4]),
            maximum: 10.0,
        },
        Output::Depth("new-depth.exr".into()),
    ] {
        viewer.settings.defocus.use_direct_math = true;
        viewer.settings.defocus.circle_of_confusion.math = 0;
        output.send(Ok(result)).unwrap();
        viewer.receive(&ctx);
        assert_eq!(viewer.settings.defocus.defocus_mode(), DefocusMode::Depth);
        assert!(!viewer.settings.defocus.use_direct_math);
        assert_eq!(viewer.settings.defocus.circle_of_confusion.math, 1);
    }
}

/// Checks that wheel zoom keeps the pixel under the cursor fixed, and that middle-drag pans into newly exposed image area.
#[test]
fn wheel_zoom_keeps_cursor_pixel_and_middle_drag_exposes_new_region() {
    fn frame(ctx: &egui::Context, view: &mut ImageView, events: Vec<egui::Event>) -> egui::Rect {
        let mut rect = egui::Rect::ZERO;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(256.0, 128.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        rect = view.image_rect(ui, egui::vec2(512.0, 256.0));
                    });
            },
        );
        output.textures_delta.clear();
        rect
    }
    let ctx = egui::Context::default();
    let mut view = ImageView {
        zoom: Some(1.0),
        ..Default::default()
    };
    let cursor = egui::pos2(80.0, 40.0);
    let before = frame(&ctx, &mut view, vec![egui::Event::PointerMoved(cursor)]);
    let after = frame(
        &ctx,
        &mut view,
        vec![egui::Event::MouseWheel {
            phase: egui::TouchPhase::Move,
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, 100.0),
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }],
    );
    assert!(after.width() > before.width());
    let before_uv = (cursor - before.min) / before.size();
    let after_uv = (cursor - after.min) / after.size();
    assert!((before_uv - after_uv).length() < 1e-5);
    let clip = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(256.0, 128.0));
    let before_region = image_region(before, clip, [512, 256]).unwrap();
    let after_region = image_region(after, clip, [512, 256]).unwrap();
    assert!(after_region.z - after_region.x < before_region.z - before_region.x);

    let ctx = egui::Context::default();
    let mut view = ImageView {
        zoom: Some(1.0),
        ..Default::default()
    };
    let before = frame(&ctx, &mut view, vec![egui::Event::PointerMoved(cursor)]);
    frame(
        &ctx,
        &mut view,
        vec![egui::Event::PointerButton {
            pos: cursor,
            button: egui::PointerButton::Middle,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let after = frame(
        &ctx,
        &mut view,
        vec![egui::Event::PointerMoved(cursor + egui::vec2(20.0, 10.0))],
    );
    assert_eq!(after.min - before.min, egui::vec2(20.0, 10.0));
    let after_region = image_region(after, clip, [512, 256]).unwrap();
    assert_eq!(after_region.x, before_region.x - 20);
    assert_eq!(after_region.y, before_region.y - 10);
    assert_eq!(after_region.z, before_region.z - 20);
    assert_eq!(after_region.w, before_region.w - 10);
}

/// Checks that the focus dot can be dragged to pick a pixel, and that it ignores input when picking is disabled.
#[test]
fn focus_dot_can_be_dragged_and_disabled() {
    for enabled in [true, false] {
        let ctx = egui::Context::default();
        let texture = ctx.load_texture(
            "focus-test",
            egui::ColorImage::new([512, 256], vec![egui::Color32::BLACK; 512 * 256]),
            egui::TextureOptions::default(),
        );
        let mut focus = [256, 128];
        for (position, button) in [
            (egui::pos2(128.25, 64.25), None),
            (egui::pos2(128.25, 64.25), Some(true)),
            (egui::pos2(160.0, 80.0), None),
            (egui::pos2(160.0, 80.0), Some(false)),
        ] {
            let mut events = vec![egui::Event::PointerMoved(position)];
            if let Some(pressed) = button {
                events.push(egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(256.0, 128.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ui, |ui| {
                            if let (Some(pixel), _) = viewer_image(
                                ui,
                                &texture,
                                egui::vec2(256.0, 128.0),
                                enabled,
                                None,
                                Some(focus),
                            ) {
                                focus = pixel;
                            }
                        });
                },
            );
            output.textures_delta.clear();
        }
        assert_eq!(focus, if enabled { [320, 160] } else { [256, 128] });
    }
}

/// Checks that every pixel shows either the draft or the result, also at the edges of tiles that lie between pixels of
/// the screen and beside a draft that ends outside the image. Two pictures over each other would mix where they are
/// transparent.
#[test]
fn every_pixel_shows_the_draft_or_the_result() {
    let ctx = egui::Context::default();
    let image = egui::ColorImage::filled([510, 250], egui::Color32::BLACK);
    let result = ctx.load_texture("result-test", image, egui::TextureOptions::default());
    let region = |x, y, z, w| IVector4 { x, y, z, w };
    let covered = region(256, 0, 512, 256);
    let small = egui::ColorImage::filled([64, 64], egui::Color32::WHITE);
    let mut draft = refine::DraftPicture::new(&ctx, None, small, covered);
    let tiles = [
        region(300, 0, 401, 77),
        region(401, 0, 510, 77),
        // A step that was stopped and started again sends its tiles once more.
        region(300, 0, 401, 77),
    ];
    for tile in tiles {
        draft.replace(tile);
    }
    let size = egui::vec2(333.0, 163.0);
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        },
        |ui| {
            let panel = egui::CentralPanel::default().frame(egui::Frame::NONE);
            panel.show(ui, |ui| {
                viewer_image(ui, &result, size, false, Some(&draft), None);
            });
        },
    );
    let pictures: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) => Some((shape.clip_rect, mesh.calc_bounds(), mesh.texture_id)),
            _ => None,
        })
        .collect();
    let on_screen = |region: IVector4| {
        let scale = size / egui::vec2(510.0, 250.0);
        egui::Rect::from_min_max(
            (egui::vec2(region.x as f32, region.y as f32) * scale).to_pos2(),
            (egui::vec2(region.z as f32, region.w as f32) * scale).to_pos2(),
        )
    };
    // The renderer rounds clips to whole pixels of the screen.
    let holds = |rect: egui::Rect, x: f32, y: f32| {
        (rect.min.x.round()..rect.max.x.round()).contains(&x)
            && (rect.min.y.round()..rect.max.y.round()).contains(&y)
    };
    for (x, y) in (0..163).flat_map(|y| (0..333).map(move |x| (x as f32, y as f32))) {
        let shown: Vec<_> = pictures
            .iter()
            .filter(|(clip, _, _)| holds(*clip, x, y))
            .collect();
        let [(_, place, texture)] = shown[..] else {
            panic!("{} pictures at ({x}, {y})", shown.len());
        };
        let finished = tiles.iter().any(|tile| holds(on_screen(*tile), x, y));
        let is_draft = holds(on_screen(covered), x, y) && !finished;
        assert_eq!(*texture == result.id(), !is_draft, "at ({x}, {y})");
        let whole = if is_draft {
            on_screen(covered)
        } else {
            egui::Rect::from_min_size(egui::Pos2::ZERO, size)
        };
        assert!((place.min - whole.min).length() < 0.01);
        assert!((place.max - whole.max).length() < 0.01);
    }
    output.textures_delta.clear();
}

/// Checks that a click on the displayed image maps to the image pixel shown at that position.
#[test]
fn focus_coordinates_follow_displayed_image() {
    let fit = egui::Rect::from_min_size(egui::pos2(100.0, 40.0), egui::vec2(256.0, 128.0));
    assert_eq!(
        image_pixel(fit, egui::pos2(228.0, 104.0), [512, 256]),
        Some([256, 128])
    );
    assert_eq!(image_pixel(fit, fit.max, [512, 256]), Some([511, 255]));
    assert_eq!(image_pixel(fit, egui::pos2(99.0, 40.0), [512, 256]), None);
    let scrolled = egui::Rect::from_min_size(egui::pos2(-200.0, -100.0), egui::vec2(512.0, 256.0));
    assert_eq!(
        image_pixel(scrolled, egui::pos2(10.0, 20.0), [512, 256]),
        Some([210, 120])
    );
    let clip = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(120.0, 100.0));
    assert_eq!(
        image_region(scrolled, clip, [512, 256]),
        Some(IVector4 {
            x: 200,
            y: 100,
            z: 320,
            w: 200
        })
    );
    assert_eq!(
        image_region(fit, clip, [512, 256]),
        Some(IVector4 {
            x: 0,
            y: 0,
            z: 40,
            w: 120
        })
    );
}

/// Checks that clicks in the letterbox area outside the image do not produce a pixel.
#[test]
fn focus_picking_ignores_letterboxing() {
    fn click(position: egui::Pos2) -> Option<[usize; 2]> {
        let ctx = egui::Context::default();
        let texture = ctx.load_texture(
            "test",
            egui::ColorImage::new([512, 256], vec![egui::Color32::WHITE; 512 * 256]),
            egui::TextureOptions::default(),
        );
        let mut picked = None;
        for pressed in [None, Some(true), Some(false)] {
            let events = pressed.map_or_else(Vec::new, |pressed| {
                vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            });
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(320.0, 240.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ui, |ui| {
                            ui.centered_and_justified(|ui| {
                                picked = viewer_image(
                                    ui,
                                    &texture,
                                    egui::vec2(256.0, 128.0),
                                    true,
                                    None,
                                    None,
                                )
                                .0;
                            });
                        });
                },
            );
            output.textures_delta.clear();
        }
        picked
    }
    assert_eq!(click(egui::pos2(100.0, 100.0)), Some([136, 88]));
    assert_eq!(click(egui::pos2(10.0, 10.0)), None);
}

/// Checks that changing the status text leaves the size of the viewer area unchanged.
#[test]
fn status_changes_preserve_viewer_area() {
    let ctx = egui::Context::default();
    let mut expected = None;
    for (status, dirty, error) in [
        ("512 × 512", false, None),
        ("512 × 512", true, None),
        (
            "1920 × 1080 | 1234.5 ms | 1.23 MP/s | GPU: A long device name that exceeds the window width",
            false,
            None,
        ),
        (
            "1920 × 1080",
            true,
            Some(
                "A rendering error with enough detail to exceed the window width and otherwise wrap onto several lines",
            ),
        ),
        ("512 × 512", false, None),
    ] {
        for (busy, newer) in [
            (None, None),
            (None, Some("99.0.0")),
            (Some("Processing…"), None),
        ] {
            let mut viewer_area = egui::Rect::ZERO;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(320.0, 240.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    status_bar(ui, status, dirty, busy, error, newer);
                    viewer_area = ui.available_rect_before_wrap();
                },
            );
            output.textures_delta.clear();
            assert_eq!(*expected.get_or_insert(viewer_area), viewer_area);
        }
    }
}
