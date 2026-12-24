//! Tests of the View choice through the mock host: what it reads, what it greys out, and that tiles match the full frame.

use super::*;

/// Frame of the hardware tests (x1, y1, x2, y2).
const FRAME: [c_int; 4] = [0, 0, 96, 64];
/// Option of the View choice that shows the bokeh.
const BOKEH: c_int = 1;
/// Option that shows the bokeh grid.
const GRID: c_int = 2;
/// Option that shows the focus.
const FOCUS: c_int = 3;

/// Renders `windows` of the view `view` in Depth mode over a grey Source, with a connected Depth when `depth` is set, and
/// returns the output.
fn render_view(view: c_int, depth: bool, windows: &[[c_int; 4]]) -> Vec<f32> {
    let session = ready_session();
    session.set_param_value("view", Value::Int(view));
    session.set_param_value("defocusMode", Value::Int(1));
    session.set_param_value("catseyeEnable", Value::Int(1));
    let pixels = (FRAME[2] * FRAME[3]) as usize;
    session.set_clip_image("Source", FRAME, 4, &vec![0.5; pixels * 4], false);
    session.set_clip_image("Output", FRAME, 4, &vec![0.0; pixels * 4], false);
    if depth {
        session.set_param_value("focalPlane", Value::Double(1.0));
        let values: Vec<f32> = (0..pixels)
            .map(|at| if at % 96 < 48 { 2.0 } else { 0.1 })
            .collect();
        session.set_clip_image("Depth", FRAME, 1, &values, false);
    }
    for window in windows {
        assert_eq!(
            session.render(*window, 0.0),
            OFX_STAT_OK,
            "message: {:?}",
            session.last_message()
        );
    }
    session.clip_logical("Output")
}

/// Checks that the grid side is only enabled for the bokeh grid.
#[test]
fn the_side_is_enabled_for_the_grid_only() {
    let session = ready_session();
    for view in 0..=FOCUS {
        session.set_param_value("view", Value::Int(view));
        session.action(
            OFX_ACTION_INSTANCE_CHANGED,
            session.effect(),
            parameter_changed_args(),
        );
        let enabled = enabled_prop(&session, "viewSide");
        assert_eq!(enabled, Some((view == GRID) as c_int), "view {view}");
    }
}

/// Checks on the hardware adapter that the bokeh and the grid render in Depth mode without a Depth clip, that they show
/// light on black, and that tiles match the full frame.
#[test]
#[ignore = "needs a WGPU adapter"]
fn hardware_lens_views_need_no_depth() {
    for view in [BOKEH, GRID] {
        let full = render_view(view, false, &[FRAME]);
        assert_eq!(full[0].to_bits(), 0.0_f32.to_bits(), "the corner is black");
        assert!(full.iter().any(|value| *value > 0.3), "view {view}");
        let tiles = [
            [0, 0, 40, 30],
            [40, 0, 96, 30],
            [0, 30, 40, 64],
            [40, 30, 96, 64],
        ];
        let stitched = render_view(view, false, &tiles);
        for (at, (a, b)) in full.iter().zip(&stitched).enumerate() {
            assert!(
                (a - b).abs() < 1.0e-4,
                "view {view}, value {at}: {a} and {b}"
            );
        }
    }
}

/// Checks on the hardware adapter that the focus colours the two sides of the focus over the shot.
#[test]
#[ignore = "needs a WGPU adapter"]
fn hardware_the_focus_view_colours_both_sides() {
    let image = render_view(FOCUS, true, &[FRAME]);
    let red = |x: usize| image[(10 * 96 + x) * 4];
    let blue = |x: usize| image[(10 * 96 + x) * 4 + 2];
    assert_ne!(red(10) > blue(10), red(80) > blue(80));
    for x in [10, 80] {
        assert!(red(x) >= 0.25 && blue(x) >= 0.25, "the shot shows through");
    }
}
