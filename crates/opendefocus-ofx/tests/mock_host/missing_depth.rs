//! Tests of Depth mode with nothing connected to Depth, which is a 2D defocus, and with a connected Depth that has no
//! image, which is an error.

use super::*;

/// A session with the tile scene as its Source, a **Size** and a **Max Size** that differ, and the given mode.
fn scene_session(mode: c_int) -> Session {
    let session = ready_session();
    session.set_param_value("defocusMode", Value::Int(mode));
    session.set_param_value("size", Value::Double(3.0));
    session.set_param_value("maxSize", Value::Double(12.0));
    session.set_clip_image("Source", FULL, 4, &tile_scene_colour(), false);
    session
}

/// Checks that Depth mode without a depth map renders, and reads the Source and the Output only.
#[test]
fn depth_mode_without_a_depth_map_renders() {
    let session = ready_session();
    session.set_param_value("defocusMode", Value::Int(1));
    let zeros = vec![0.0_f32; 8 * 8 * 4];
    session.set_clip_image("Source", [0, 0, 8, 8], 4, &zeros, false);
    session.set_clip_image("Output", [0, 0, 8, 8], 4, &zeros, false);
    assert_eq!(
        session.render([0, 0, 8, 8], 0.0),
        OFX_STAT_OK,
        "message: {:?}",
        session.last_message()
    );
    assert_eq!(session.images_fetched(), 2);
    assert_eq!(session.images_released(), 2);
}

/// Checks that a depth map that is connected but gives no image still fails, so that a broken file is noticed.
#[test]
fn a_connected_depth_map_without_an_image_fails() {
    let session = ready_session();
    session.set_param_value("defocusMode", Value::Int(1));
    let zeros = vec![0.0_f32; 8 * 8 * 4];
    session.set_clip_image("Source", [0, 0, 8, 8], 4, &zeros, false);
    session.set_clip_image("Output", [0, 0, 8, 8], 4, &zeros, false);
    let depth = session.clip_props("Depth").expect("the Depth clip");
    let connected = OFX_IMAGE_CLIP_PROP_CONNECTED.to_string_lossy().into_owned();
    store((depth, connected), 0, Value::Int(1));
    assert_eq!(session.render([0, 0, 8, 8], 0.0), OFX_STAT_FAILED);
    let text = message_text(&session).unwrap_or_default();
    assert!(
        text.starts_with("Depth clip has no image"),
        "message: {text}"
    );
}

/// Checks that the host is asked for the same part of the Source as in 2D mode, and for no Depth.
#[test]
fn the_requested_region_is_that_of_2d_mode() {
    let window = Some([20.0, 20.0, 24.0, 24.0]);
    let request = |mode| {
        let session = scene_session(mode);
        let (status, out) = session.regions_of_interest(window, 0.0);
        assert_eq!(status, OFX_STAT_OK, "message: {:?}", session.last_message());
        assert_eq!(prop_count(out, c"OfxImageClipPropRoI_Depth"), 0);
        roi_of(out, "Source")
    };
    assert_eq!(request(1), request(0));
}

/// Checks on the hardware adapter that Depth mode without a depth map gives the picture of 2D mode, pixel for pixel, and
/// that it is blurred.
#[test]
#[ignore = "needs a WGPU adapter"]
fn hardware_depth_mode_without_a_depth_map_is_2d_mode() {
    let render = |mode| {
        let session = scene_session(mode);
        let empty = vec![0.0; TILE_W * TILE_H * 4];
        session.set_clip_image("Output", FULL, 4, &empty, false);
        assert_eq!(
            session.render(FULL, 0.0),
            OFX_STAT_OK,
            "message: {:?}",
            session.last_message()
        );
        session.clip_logical("Output")
    };
    print_adapter();
    let without_map = render(1);
    assert!(without_map != tile_scene_colour(), "nothing was blurred");
    assert!(without_map == render(0), "the picture differs from 2D mode");
}
