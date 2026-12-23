//! Astigmatic renders of a Source of which the host delivers only a part. Astigmatism reads the whole region of
//! definition, so the plugin asks for all of it; the edge of what arrives is then the edge of the frame.

use super::*;
use opendefocus::datamodel::render::RenderSpecs;
use opendefocus::datamodel::{IVector4, UVector2, Vector2};

/// Blur size of these renders.
const SIZE: f32 = 6.0;
/// Amount of astigmatism, strong enough to stretch the bokeh in the corners.
const AMOUNT: f32 = 0.8;
/// The deliveries checked, in frame coordinates: the whole frame, one edge cut off and all edges cut off.
const DELIVERED: [[c_int; 4]; 3] = [FULL, [8, 0, 96, 80], [10, 12, 80, 70]];

/// Moves the rectangle `rect` by `origin`.
fn moved(rect: [c_int; 4], origin: [c_int; 2]) -> [c_int; 4] {
    [
        rect[0] + origin[0],
        rect[1] + origin[1],
        rect[2] + origin[0],
        rect[3] + origin[1],
    ]
}

/// Renders the `window` through the plugin. The region of definition is the frame at `origin`, of which the host
/// delivers the part `delivered`. `window` and `delivered` are in frame coordinates.
fn render_delivered(
    session: &Session,
    colour: &[f32],
    delivered: [c_int; 4],
    window: [c_int; 4],
    origin: [c_int; 2],
) -> Vec<f32> {
    session.set_param_value("size", Value::Double(f64::from(SIZE)));
    session.set_param_value("astigmatismEnable", Value::Int(1));
    session.set_param_value("astigmatismAmount", Value::Double(f64::from(AMOUNT)));
    session.set_project(origin.map(f64::from), [TILE_W as f64, TILE_H as f64]);
    session.set_clip_image_with_rod(
        "Source",
        moved(delivered, origin),
        moved(FULL, origin),
        4,
        &crop_rows(colour, TILE_W, delivered),
        false,
    );
    let pixels = ((window[2] - window[0]) * (window[3] - window[1])) as usize;
    let window = moved(window, origin);
    session.set_clip_image("Output", window, 4, &vec![0.0; pixels * 4], false);
    assert_eq!(
        session.render(window, 0.0),
        OFX_STAT_OK,
        "message: {:?}",
        session.last_message()
    );
    session.clip_logical("Output")
}

/// Renders `delivered` with the library alone, as an image that lies there in the full frame, and returns `delivered`.
fn direct_render(colour: &[f32], delivered: [c_int; 4]) -> Vec<f32> {
    let mut settings = default_settings();
    settings.defocus.circle_of_confusion.size = SIZE;
    settings.non_uniform.astigmatism.enable = true;
    settings.non_uniform.astigmatism.amount = AMOUNT;
    settings.render.resolution = UVector2 {
        x: TILE_W as u32,
        y: TILE_H as u32,
    };
    settings.render.center = Vector2 {
        x: TILE_W as f32 * 0.5,
        y: TILE_H as f32 * 0.5,
    };
    let (width, height) = (
        (delivered[2] - delivered[0]) as usize,
        (delivered[3] - delivered[1]) as usize,
    );
    let mut image =
        ndarray::Array3::from_shape_vec((height, width, 4), crop_rows(colour, TILE_W, delivered))
            .expect("the crop fills the image");
    image.invert_axis(ndarray::Axis(0));
    let mut image = image.as_standard_layout().into_owned();
    let region = IVector4 {
        x: delivered[0],
        y: TILE_H as c_int - delivered[3],
        z: delivered[2],
        w: TILE_H as c_int - delivered[1],
    };
    let specs = RenderSpecs {
        full_region: region,
        render_region: region,
    };
    let renderer =
        pollster::block_on(opendefocus::OpenDefocusRenderer::new(&mut settings)).expect("renderer");
    pollster::block_on(renderer.render_stripe(specs, settings, image.view_mut(), None, None))
        .expect("direct render");
    image.invert_axis(ndarray::Axis(0));
    image.iter().copied().collect()
}

/// Checks that a render in windows equals the library's render of the delivered part, wherever the frame lies.
#[test]
#[ignore = "needs a WGPU adapter"]
fn hardware_astigmatism_takes_the_delivered_source_as_the_frame() {
    let session = ready_session();
    let colour = tile_scene_colour();
    for delivered in DELIVERED {
        let expected = direct_render(&colour, delivered);
        let width = (delivered[2] - delivered[0]) as usize;
        for origin in [[0, 0], [-20, 13]] {
            for window in grid(
                &[delivered[0], 40, delivered[2]],
                &[delivered[1], 30, delivered[3]],
            ) {
                let actual = render_delivered(&session, &colour, delivered, window, origin);
                let part = moved(window, [-delivered[0], -delivered[1]]);
                let worst = crop_rows(&expected, width, part)
                    .iter()
                    .zip(&actual)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0_f32, f32::max);
                assert!(
                    worst <= 1.0e-6,
                    "delivered {delivered:?}, origin {origin:?}, window {window:?}: {worst}"
                );
            }
        }
    }
}

/// Checks that a flat image stays flat up to the edge of the delivered part: no dark or transparent border.
#[test]
#[ignore = "needs a WGPU adapter"]
fn hardware_astigmatism_draws_no_border_around_a_partial_source() {
    let session = ready_session();
    let flat = [0.6, 0.4, 0.2, 1.0].repeat(TILE_W * TILE_H);
    let delivered = DELIVERED[2];
    let output = render_delivered(&session, &flat, delivered, delivered, [0, 0]);
    for (index, (actual, expected)) in output.iter().zip(&flat).enumerate() {
        assert!(
            (actual - expected).abs() < 1.0e-4,
            "value {index}: {actual} instead of {expected}"
        );
    }
}

/// Checks that a render of a window that the delivered Source does not cover fails and clears the output.
#[test]
fn a_window_outside_the_delivered_source_fails() {
    let session = ready_session();
    session.set_param_value("astigmatismEnable", Value::Int(1));
    let delivered = DELIVERED[2];
    session.set_clip_image_with_rod(
        "Source",
        delivered,
        FULL,
        4,
        &crop_rows(&tile_scene_colour(), TILE_W, delivered),
        false,
    );
    session.set_clip_image("Output", FULL, 4, &vec![1.0; TILE_W * TILE_H * 4], false);
    assert_eq!(session.render(FULL, 0.0), OFX_STAT_FAILED);
    assert!(session.clip_logical("Output").iter().all(|&v| v == 0.0));
    let text = message_text(&session).unwrap_or_default();
    assert!(
        text.contains("do not cover the requested region"),
        "message: {text}"
    );
}
