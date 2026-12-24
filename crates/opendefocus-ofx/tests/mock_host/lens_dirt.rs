//! The optional `LensDirt` clip: its place after the other inputs, the failure when it is missing, its region of interest,
//! and renders on the hardware adapter that must show the dirt the right way up and the same in tiles.

use super::tiles::*;
use super::*;

/// Radius of the blur in the rendered frames.
const BLUR: f64 = 20.0;
/// Side of the test image of the dirt.
const GLASS: usize = 16;

/// An image in OFX order (row 0 bottom) whose upper half blocks three quarters of the light.
fn glass() -> Vec<f32> {
    let mut out = vec![1.0_f32; GLASS * GLASS * 4];
    out[GLASS * GLASS * 2..].fill(0.25);
    out
}

/// A session with the effect on and the test image connected.
fn dirty_session() -> Session {
    let session = ready_session();
    session.set_param_value("lensDirtEnable", Value::Int(1));
    session.set_clip_image(
        "LensDirt",
        [0, 0, GLASS as c_int, GLASS as c_int],
        4,
        &glass(),
        false,
    );
    session
}

/// Checks that `LensDirt` is an optional RGBA or alpha clip.
#[test]
fn lens_dirt_clip_is_optional_and_accepts_rgba_or_alpha() {
    let session = ready_session();
    let dirt = session.clip_props("LensDirt").expect("LensDirt clip");
    let components = c"OfxImageEffectPropSupportedComponents";
    assert_eq!(string_at(dirt, components, 0), "OfxImageComponentRGBA");
    assert_eq!(string_at(dirt, components, 1), "OfxImageComponentAlpha");
    assert_eq!(prop_int(dirt, OFX_IMAGE_CLIP_PROP_OPTIONAL, 0), Some(1));
}

/// Checks that the effect without a connected clip fails by naming the clip, and fetches nothing.
#[test]
fn lens_dirt_without_its_clip_names_the_clip() {
    let session = ready_session();
    session.set_param_value("lensDirtEnable", Value::Int(1));
    session.set_clip_image("Source", [0, 0, 16, 16], 4, &vec![0.0; 16 * 16 * 4], false);
    session.set_clip_image("Output", [0, 0, 16, 16], 4, &vec![1.0; 16 * 16 * 4], false);
    assert_eq!(session.render([0, 0, 16, 16], 0.0), OFX_STAT_FAILED);
    assert_eq!(
        message_text(&session).as_deref(),
        Some("LensDirt clip is not connected")
    );
    assert_eq!(session.images_fetched(), 0);
}

/// Checks that the whole clip is requested whatever window is rendered, and only while the effect is on.
#[test]
fn lens_dirt_requests_its_whole_clip_only_when_enabled() {
    let session = dirty_session();
    session.set_clip_image("Source", [0, 0, 96, 80], 4, &vec![0.0; 96 * 80 * 4], false);
    let request = || {
        let (status, out) = session.regions_of_interest(Some([40.0, 30.0, 50.0, 40.0]), 0.0);
        assert_eq!(status, OFX_STAT_OK, "message: {:?}", session.last_message());
        out
    };
    let side = GLASS as c_int;
    assert_eq!(roi_of(request(), "LensDirt"), [0, 0, side, side]);
    session.set_param_value("lensDirtEnable", Value::Int(0));
    let name = c"OfxImageClipPropRoI_LensDirt";
    assert!(prop_double(request(), name, 0).is_none());
}

/// Checks that the marks in the upper half of the image darken the upper half of a disc, as the host shows both.
#[test]
#[ignore = "needs a WGPU adapter"]
fn dirt_shows_the_way_up_of_its_image() {
    let session = dirty_session();
    session.set_param_value("size", Value::Double(BLUR));
    session.set_param_value("maxSize", Value::Double(BLUR));
    let mut source = vec![0.0_f32; TILE_W * TILE_H * 4];
    source[(TILE_H / 2 * TILE_W + TILE_W / 2) * 4..][..4].copy_from_slice(&[1.0; 4]);
    session.set_clip_image("Source", FULL, 4, &source, false);
    session.set_clip_image("Output", FULL, 4, &vec![0.0; TILE_W * TILE_H * 4], false);
    assert_eq!(
        session.render(FULL, 0.0),
        OFX_STAT_OK,
        "message: {:?}",
        session.last_message()
    );
    assert_eq!(session.images_fetched(), session.images_released());
    let output = session.clip_logical("Output");
    let at = |row: usize| output[(row * TILE_W + TILE_W / 2) * 4];
    let (upper, lower) = (at(TILE_H / 2 + 10), at(TILE_H / 2 - 10));
    assert!(lower > 0.0, "nothing was rendered");
    assert!(
        (upper / lower - 0.25).abs() < 0.05,
        "upper {upper}, lower {lower}"
    );
}

/// Checks that tiles stitch to the full-frame render with the dirt on the lens.
#[test]
#[ignore = "needs a WGPU adapter"]
fn dirt_tiles_match_the_full_frame() {
    let session = dirty_session();
    session.set_param_value("size", Value::Double(BLUR));
    let colour = tile_scene_colour();
    let full = render_windows(&session, &colour, None, &[FULL], false);
    let windows = grid(&[0, 40, 96], &[0, 30, 80]);
    let tiles = render_windows(&session, &colour, None, &windows, false);
    assert_stitched_within(&full, &tiles, 1.0e-4);
}
