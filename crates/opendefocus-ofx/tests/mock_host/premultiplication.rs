//! How the plugin takes the premultiplication that the host reports for the Source.

use super::*;
use opendefocus_ofx::ofx_sys::{
    OFX_IMAGE_OPAQUE, OFX_IMAGE_PRE_MULTIPLIED, OFX_IMAGE_UN_PRE_MULTIPLIED,
};

/// Side of the rendered frame.
const SIDE: usize = 48;
/// Render window that covers the frame.
const WINDOW: [c_int; 4] = [0, 0, SIDE as c_int, SIDE as c_int];

/// Returns a frame with alpha from zero to one, and the same frame with its colours multiplied by it.
fn sources() -> (Vec<f32>, Vec<f32>) {
    let mut plain = Vec::new();
    let mut multiplied = Vec::new();
    for index in 0..SIDE * SIDE {
        let (x, y) = ((index % SIDE) as f32, (index / SIDE) as f32);
        let colour = [0.02 * x, 3.0, 0.5 + 0.01 * y];
        let alpha = ((x + y) / 60.0 - 0.2).clamp(0.0, 1.0);
        plain.extend(colour.into_iter().chain([alpha]));
        multiplied.extend(colour.map(|value| value * alpha).into_iter().chain([alpha]));
    }
    (plain, multiplied)
}

/// Renders `source`, for which the host reports `on_image` on the image and `on_clip` on the clip.
fn render(source: &[f32], on_image: Option<&CStr>, on_clip: Option<&CStr>) -> (OfxStatus, Session) {
    let session = ready_session();
    session.set_param_value("size", Value::Double(5.0));
    session.set_clip_image("Source", WINDOW, 4, source, false);
    session.set_clip_image("Output", WINDOW, 4, &vec![1.0; source.len()], false);
    session.report_premultiplication(on_image);
    if let Some(state) = on_clip {
        let props = session.clip_props("Source").expect("the clip is defined");
        store(
            key_for(props, OFX_IMAGE_EFFECT_PROP_PRE_MULTIPLICATION),
            0,
            Value::Str(state.to_owned()),
        );
    }
    (session.render(WINDOW, 0.0), session)
}

/// Checks that an unpremultiplied Source renders like the same frame premultiplied up front, and that premultiplied
/// and opaque Sources, and those of a host that reports nothing, are taken as they are. The image wins over its clip.
#[test]
#[ignore = "needs a WGPU adapter"]
fn hardware_the_source_is_multiplied_only_where_it_must_be() {
    let (plain, multiplied) = sources();
    let output = |source: &[f32], on_image, on_clip| {
        let (status, session) = render(source, on_image, on_clip);
        assert_eq!(status, OFX_STAT_OK, "message: {:?}", session.last_message());
        session.clip_logical("Output")
    };
    let expected = output(&multiplied, None, None);
    let (yes, no) = (OFX_IMAGE_PRE_MULTIPLIED, OFX_IMAGE_UN_PRE_MULTIPLIED);
    let cases = [
        (&multiplied, Some(yes), None),
        (&multiplied, Some(OFX_IMAGE_OPAQUE), None),
        (&multiplied, Some(yes), Some(no)),
        (&multiplied, Some(c""), None),
        (&plain, Some(no), None),
        (&plain, None, Some(no)),
        (&plain, Some(no), Some(yes)),
    ];
    for (source, on_image, on_clip) in cases {
        let actual = output(source, on_image, on_clip);
        let worst = expected
            .iter()
            .zip(&actual)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(worst <= 1.0e-6, "{on_image:?} {on_clip:?}: {worst}");
    }
    let untouched = output(&plain, None, None);
    assert_ne!(untouched, expected, "the frames must differ");
}

/// Checks that a state that OFX does not define fails the render, names itself and clears the output.
#[test]
fn an_unknown_premultiplication_fails() {
    let (_, multiplied) = sources();
    let (status, session) = render(&multiplied, Some(c"OfxImageSideways"), None);
    assert_eq!(status, OFX_STAT_FAILED);
    let text = message_text(&session).unwrap_or_default();
    assert!(
        text.contains("premultiplication OfxImageSideways"),
        "{text}"
    );
    assert!(session.clip_logical("Output").iter().all(|&v| v == 0.0));
}
