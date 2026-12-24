//! The optional `WaterMap` clip: its place after the other inputs, the failure when it is missing, its region of interest,
//! and renders on the hardware adapter that must show the water where the host shows it and the same in tiles.

use super::tiles::*;
use super::*;

/// Choice of the map parameter that takes the image as the height of the water.
const OWN_DROPS: c_int = 2;
/// Radius in pixels of the water in the test map.
const RADIUS: f32 = 12.0;
/// Middle (x, y) of the water in the test map, in pixels from the lower left of the frame.
const MIDDLE: [f32; 2] = [60.0, 55.0];

/// The part `bounds` of a map with one cap of water, one channel in OFX order (row 0 bottom).
fn cap(bounds: [c_int; 4]) -> Vec<f32> {
    let [x1, y1, x2, y2] = bounds;
    (y1..y2)
        .flat_map(|y| (x1..x2).map(move |x| [x as f32 + 0.5, y as f32 + 0.5]))
        .map(|at| {
            let share = (at[0] - MIDDLE[0]).hypot(at[1] - MIDDLE[1]) / RADIUS;
            0.4 * (1.0 - share * share).max(0.0)
        })
        .collect()
}

/// A session with sharp drops that are the map, of which the part `bounds` is connected.
fn wet_session(bounds: [c_int; 4]) -> Session {
    let session = ready_session();
    session.set_param_value("size", Value::Double(0.0));
    session.set_param_value("waterDropsEnable", Value::Int(1));
    session.set_param_value("waterDropsAutoBlur", Value::Int(0));
    session.set_param_value("waterDropsSize", Value::Double(0.1));
    session.set_param_value("waterDropsMap", Value::Int(OWN_DROPS));
    session.set_clip_image("WaterMap", bounds, 1, &cap(bounds), false);
    session
}

/// Checks that `WaterMap` is an optional RGBA or alpha clip.
#[test]
fn water_map_clip_is_optional_and_accepts_rgba_or_alpha() {
    let session = ready_session();
    let map = session.clip_props("WaterMap").expect("WaterMap clip");
    let components = c"OfxImageEffectPropSupportedComponents";
    assert_eq!(string_at(map, components, 0), "OfxImageComponentRGBA");
    assert_eq!(string_at(map, components, 1), "OfxImageComponentAlpha");
    assert_eq!(prop_int(map, OFX_IMAGE_CLIP_PROP_OPTIONAL, 0), Some(1));
}

/// Checks that a use of the map without a connected clip fails by naming the clip, and that drops that are off need none.
#[test]
fn water_map_without_its_clip_names_the_clip() {
    let session = ready_session();
    session.set_param_value("waterDropsEnable", Value::Int(1));
    session.set_param_value("waterDropsMap", Value::Int(OWN_DROPS));
    session.set_clip_image("Source", [0, 0, 16, 16], 4, &vec![0.0; 16 * 16 * 4], false);
    session.set_clip_image("Output", [0, 0, 16, 16], 4, &vec![1.0; 16 * 16 * 4], false);
    assert_eq!(session.render([0, 0, 16, 16], 0.0), OFX_STAT_FAILED);
    assert_eq!(
        message_text(&session).as_deref(),
        Some("WaterMap clip is not connected")
    );
    assert_eq!(session.images_fetched(), 0);
}

/// Checks that the whole clip is requested whatever window is rendered, and only while the drops use it.
#[test]
fn water_map_requests_its_whole_clip_only_when_used() {
    let session = wet_session(FULL);
    session.set_clip_image("Source", FULL, 4, &vec![0.0; TILE_W * TILE_H * 4], false);
    let request = || {
        let (status, out) = session.regions_of_interest(Some([40.0, 30.0, 50.0, 40.0]), 0.0);
        assert_eq!(status, OFX_STAT_OK, "message: {:?}", session.last_message());
        out
    };
    let whole = [0, 0, TILE_W as c_int, TILE_H as c_int];
    assert_eq!(roi_of(request(), "WaterMap"), whole);
    let name = c"OfxImageClipPropRoI_WaterMap";
    for (param, value) in [("waterDropsMap", 0), ("waterDropsEnable", 0)] {
        session.set_param_value(param, Value::Int(value));
        assert!(prop_double(request(), name, 0).is_none(), "{param}");
        session.set_param_value("waterDropsMap", Value::Int(OWN_DROPS));
    }
}

/// Checks that the water lies where the host shows it in the map, also for a map that covers only a part of the frame, and
/// that tiles stitch to the full frame.
#[test]
#[ignore = "needs a WGPU adapter"]
fn water_lies_where_the_map_shows_it() {
    let colour = tile_scene_colour();
    let render = |session: &Session, windows: &[[c_int; 4]]| {
        render_windows(session, &colour, None, windows, false)
    };
    let session = wet_session(FULL);
    let full = render(&session, &[FULL]);
    let windows = grid(&[0, 40, 96], &[0, 30, 80]);
    assert_stitched_within(&full, &render(&session, &windows), 1.0e-4);
    let part = [45, 40, 80, 72];
    session.set_clip_image("WaterMap", part, 1, &cap(part), false);
    assert_stitched_within(&full, &render(&session, &[FULL]), 1.0e-3);
    session.set_param_value("waterDropsEnable", Value::Int(0));
    let dry = render(&session, &[FULL]);
    let mut wet = 0;
    for (index, (a, b)) in full.chunks(4).zip(dry.chunks(4)).enumerate() {
        let at = [index % TILE_W, index / TILE_W].map(|value| value as f32 + 0.5);
        let distance = (at[0] - MIDDLE[0]).hypot(at[1] - MIDDLE[1]);
        if a != b {
            assert!(distance < RADIUS + 2.0, "water at {at:?}");
            wet += 1;
        }
    }
    assert!(wet > 200, "only {wet} pixels are wet");
}
