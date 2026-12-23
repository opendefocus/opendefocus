//! Hardware tests that the lens effects are centred on the frame, whatever part of it is rendered. The expected centre
//! is the axis about which the scene is mirrored, not a value that the renderer worked out.
use ndarray::{Array2, Array3, s};

use crate::{
    OpenDefocusRenderer,
    datamodel::{
        IVector4, Settings, UVector2, Vector2,
        defocus::DefocusMode,
        render::{Quality, RenderSpecs},
    },
};

/// Widths and heights of the frames, with even and odd sides.
const FRAMES: [(usize, usize); 3] = [(128, 96), (129, 97), (128, 97)];
/// Radius of the blur in pixels. The scene lies behind the focal plane: discs in front of it are drawn slightly beside
/// their source, which is no matter of the lens centre.
const RADIUS: f32 = 7.0;
/// Pixels between the points of the scene, more than a disc is wide.
const SPACING: usize = 20;
/// Light of a point of the scene.
const LIGHT: f32 = 100.0;
/// Largest difference between two renders of the same light.
const TOLERANCE: f32 = 1.0e-5;

/// The effects whose shape depends on the distance from the lens centre, strong enough to show a shift by a pixel.
const EFFECTS: [(&str, fn(&mut Settings)); 3] = [
    ("catseye", |settings| {
        settings.non_uniform.catseye.enable = true;
        settings.non_uniform.catseye.amount = 1.0;
    }),
    ("barndoors", |settings| {
        settings.non_uniform.barndoors.enable = true;
        settings.non_uniform.barndoors.amount = 1.0;
    }),
    ("astigmatism", |settings| {
        settings.non_uniform.astigmatism.enable = true;
        settings.non_uniform.astigmatism.amount = 1.0;
    }),
];

/// Settings of `effect` for a frame of `width` by `height` pixels.
fn settings((width, height): (usize, usize), effect: fn(&mut Settings)) -> Settings {
    let mut settings = Settings::default();
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = RADIUS;
    settings.render.set_quality(Quality::Accurate);
    settings.render.set_farm_quality(Quality::Accurate);
    settings.render.resolution = UVector2 {
        x: width as u32,
        y: height as u32,
    };
    settings.render.center = Vector2 {
        x: width as f32 / 2.0,
        y: height as f32 / 2.0,
    };
    effect(&mut settings);
    settings
}

/// The CoC of a region of `width` by `height` pixels.
fn coc((width, height): (usize, usize)) -> Array2<f32> {
    Array2::from_elem((height, width), -RADIUS)
}

/// Whether line `line` of `count` holds points. The lines that do are mirrored about `count / 2`, and their discs stay
/// inside the frame.
fn holds_points(line: usize, count: usize) -> bool {
    let from_centre = (2 * line).abs_diff(count) / 2;
    from_centre % SPACING == SPACING / 2 && from_centre + SPACING / 2 < count / 2
}

/// Points of light on black, mirrored about the lines `width / 2` and `height / 2`.
fn points((width, height): (usize, usize)) -> Array3<f32> {
    Array3::from_shape_fn((height, width, 4), |(y, x, channel)| {
        if channel == 3 {
            1.0
        } else {
            f32::from(holds_points(x, width) && holds_points(y, height)) * LIGHT
        }
    })
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// A scene that is mirrored about the middle of the frame stays so under every lens effect.
async fn hardware_lens_effects_are_centred_on_the_frame() {
    for frame in FRAMES {
        for (name, effect) in EFFECTS {
            let mut settings = settings(frame, effect);
            let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
            let mut image = points(frame);
            renderer
                .render(settings, image.view_mut(), Some(coc(frame)), None)
                .await
                .unwrap();
            // Column `x` mirrors to `width - x`, so the first row and column have no partner.
            let inner = image.slice(s![1.., 1.., ..3]);
            let mut light = 0.0;
            for ((y, x, channel), &value) in inner.indexed_iter() {
                let (across, down) = (
                    inner[[y, inner.dim().1 - 1 - x, channel]],
                    inner[[inner.dim().0 - 1 - y, x, channel]],
                );
                light += value;
                assert!(
                    (value - across).abs() < TOLERANCE && (value - down).abs() < TOLERANCE,
                    "{name} in {frame:?} at ({x}, {y}): {value}, mirrored {across} and {down}"
                );
            }
            assert!(light > LIGHT, "{name} in {frame:?}: no points");
        }
    }
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// A part of the frame renders as in the whole frame, both as a stripe and as a window that touches no edge.
async fn hardware_parts_of_a_frame_keep_its_lens_centre() {
    for (width, height) in FRAMES {
        let (right, bottom) = (width as i32, height as i32);
        let windows = [[0, 30, right, 61], [70, 41, right - 11, bottom - 13]];
        for (name, effect) in EFFECTS {
            let mut settings = settings((width, height), effect);
            let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
            let scene = Array3::from_shape_fn((height, width, 4), |(y, x, channel)| {
                if channel == 3 {
                    1.0
                } else {
                    ((x * 7 + y * 11 + channel * 13) % 97) as f32 / 96.0
                }
            });
            let mut whole = scene.clone();
            renderer
                .render(
                    settings.clone(),
                    whole.view_mut(),
                    Some(coc((width, height))),
                    None,
                )
                .await
                .unwrap();
            let padding = renderer.padding(&settings) as i32;
            for [x0, y0, x1, y1] in windows {
                let full = [
                    (x0 - padding).max(0),
                    (y0 - padding).max(0),
                    (x1 + padding).min(right),
                    (y1 + padding).min(bottom),
                ];
                let region = |[x, y, z, w]: [i32; 4]| IVector4 { x, y, z, w };
                let specs = RenderSpecs {
                    full_region: region(full),
                    render_region: region([x0, y0, x1, y1]),
                };
                let mut part = scene
                    .slice(s![full[1]..full[3], full[0]..full[2], ..])
                    .to_owned();
                let (rows, columns, _) = part.dim();
                renderer
                    .render_stripe(
                        specs,
                        settings.clone(),
                        part.view_mut(),
                        Some(coc((columns, rows))),
                        None,
                    )
                    .await
                    .unwrap();
                let rendered = part.slice(s![
                    y0 - full[1]..y1 - full[1],
                    x0 - full[0]..x1 - full[0],
                    ..
                ]);
                let expected = whole.slice(s![y0..y1, x0..x1, ..]);
                for ((at, value), expected) in rendered.indexed_iter().zip(expected) {
                    assert!(
                        (value - expected).abs() < TOLERANCE,
                        "{name} in ({width}, {height}), window {x0}, {y0} at {at:?}: {value} for {expected}"
                    );
                }
            }
        }
    }
}
