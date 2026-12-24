//! How the plugin converts a Source that is not stored as linear light.

use super::*;
use opendefocus_ofx::ofx_sys::OFX_IMAGE_UN_PRE_MULTIPLIED;

/// Side of the rendered frame.
const SIDE: usize = 48;
/// Render window that covers the frame.
const WINDOW: [c_int; 4] = [0, 0, SIDE as c_int, SIDE as c_int];
/// Options of the `inputEncoding` choice, `Linear` included.
const OPTIONS: c_int = 8;
/// Index of the sRGB option.
const SRGB: c_int = 6;

/// Renders `source` with the `encoding` option and a blur of `size`, and returns the status and the session.
fn render(
    source: &[f32],
    encoding: c_int,
    size: f64,
    state: Option<&CStr>,
) -> (OfxStatus, Session) {
    let session = ready_session();
    session.set_param_value("size", Value::Double(size));
    session.set_param_value("inputEncoding", Value::Int(encoding));
    session.set_clip_image("Source", WINDOW, 4, source, false);
    session.set_clip_image("Output", WINDOW, 4, &vec![1.0; source.len()], false);
    session.report_premultiplication(state);
    (session.render(WINDOW, 0.0), session)
}

/// Like [`render`], and returns the output of the render, which has to succeed.
fn output(source: &[f32], encoding: c_int, size: f64, state: Option<&CStr>) -> Vec<f32> {
    let (status, session) = render(source, encoding, size, state);
    assert_eq!(status, OFX_STAT_OK, "message: {:?}", session.last_message());
    session.clip_logical("Output")
}

/// Returns the largest difference between two frames.
fn largest_difference(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max)
}

/// Returns a premultiplied frame of encoded colours from black to white, with alpha from zero to one.
fn encoded_frame() -> Vec<f32> {
    (0..SIDE * SIDE)
        .flat_map(|index| {
            let (x, y) = ((index % SIDE) as f32, (index / SIDE) as f32);
            let alpha = ((x + y) / 60.0 - 0.2).clamp(0.0, 1.0);
            [x / 47.0 * alpha, y / 47.0 * alpha, 0.4 * alpha, alpha]
        })
        .collect()
}

/// Checks that a render without blur returns the Source in every encoding, partial alpha included.
#[test]
#[ignore = "needs a WGPU adapter"]
fn hardware_an_unblurred_render_returns_the_encoded_source() {
    let source = encoded_frame();
    for encoding in 0..OPTIONS {
        let worst = largest_difference(&output(&source, encoding, 0.0, None), &source);
        assert!(worst < 1.0e-4, "encoding {encoding}: {worst}");
    }
}

/// Checks that a light in an sRGB frame blurs as in the same frame in linear light, encoded afterwards, whether the
/// host delivers premultiplied colours or not.
#[test]
#[ignore = "needs a WGPU adapter"]
fn hardware_an_encoded_light_blurs_as_linear_light() {
    let encode = |light: f32| {
        if light <= 0.003_130_8 {
            light * 12.92
        } else {
            1.055 * light.powf(1.0 / 2.4) - 0.055
        }
    };
    let alpha = |index: usize| if index % SIDE < 30 { 1.0 } else { 0.5 };
    let frame = |colour: &dyn Fn(f32) -> f32, multiplied: bool| -> Vec<f32> {
        (0..SIDE * SIDE)
            .flat_map(|index| {
                let light = if index == SIDE * 20 + 20 { 40.0 } else { 0.1 };
                let factor = if multiplied { alpha(index) } else { 1.0 };
                let value = colour(light) * factor;
                [value, value, value, alpha(index)]
            })
            .collect()
    };
    let mut expected = output(&frame(&|light| light, true), 0, 6.0, None);
    for pixel in expected.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        for value in &mut pixel[..3] {
            *value = encode(*value / alpha) * alpha;
        }
    }
    let cases = [
        (frame(&encode, true), None),
        (frame(&encode, false), Some(OFX_IMAGE_UN_PRE_MULTIPLIED)),
    ];
    for (source, state) in cases {
        let worst = largest_difference(&output(&source, SRGB, 6.0, state), &expected);
        assert!(worst < 1.0e-4, "{state:?}: {worst}");
    }
    let unconverted = output(&frame(&encode, true), 0, 6.0, None);
    let dimmer = largest_difference(&unconverted, &expected);
    assert!(dimmer > 0.1, "the encoding must matter: {dimmer}");
}

/// Checks that an option that does not exist fails the render, with a message.
#[test]
fn an_unknown_encoding_fails() {
    let (status, session) = render(&encoded_frame(), OPTIONS, 0.0, None);
    assert_eq!(status, OFX_STAT_FAILED);
    let text = message_text(&session).unwrap_or_default();
    assert!(text.contains("unknown input encoding 8"), "{text}");
}
