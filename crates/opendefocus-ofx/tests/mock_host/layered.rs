//! `OpenDefocusLayered`: its description, its inputs and their regions, and renders on the hardware adapter that must
//! match the library, whatever layers are connected, in tiles and for layers smaller than the frame.

use super::tiles::*;
use super::*;
use opendefocus::Layer;
use opendefocus::datamodel::IVector4;
use opendefocus::datamodel::render::RenderSpecs;
use opendefocus_ofx::ofx_sys::{OFX_IMAGE_EFFECT_CONTEXT_GENERAL, OFX_PARAM_PROP_SECRET};
use opendefocus_ofx::params::LAYER_PARAMS;

/// Largest circle of confusion in the renders, in pixels.
const MAX_SIZE: f64 = 12.0;

/// The depth of a layer in a render test.
#[derive(Clone, Copy)]
enum Depth {
    /// A connected depth map: the scene of the tile tests.
    Map,
    /// The depth of the whole layer.
    Value(f64),
}

/// A session with `OpenDefocusLayered`, ready to render.
fn layered_session() -> Session {
    let session = Session::layered();
    assert_eq!(session.load(), OFX_STAT_OK);
    assert_eq!(session.describe(), OFX_STAT_OK);
    assert_eq!(
        session.describe_in_context(OFX_IMAGE_EFFECT_CONTEXT_GENERAL),
        OFX_STAT_OK
    );
    assert_eq!(session.create_instance(), OFX_STAT_OK);
    session.set_param_value("math", Value::Int(0));
    session.set_param_value("size", Value::Double(MAX_SIZE));
    session.set_param_value("maxSize", Value::Double(MAX_SIZE));
    session.set_param_value("focalPlane", Value::Double(FOCAL));
    session
}

/// The colour of layer `index`: the tile scene for the one at the back, and vertical bars, half of them half
/// transparent, for those in front.
fn layer_colour(index: usize) -> Vec<f32> {
    if index == 0 {
        return tile_scene_colour();
    }
    let mut out = vec![0.0_f32; TILE_W * TILE_H * 4];
    for (at, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let bar = (at % TILE_W + 11 * index) % 32;
        let alpha = match bar {
            0..5 => 1.0,
            16..20 => 0.5,
            _ => 0.0,
        };
        *pixel = [0.1 * alpha * index as f32, 0.2 * alpha, 0.1 * alpha, alpha];
    }
    out
}

/// Connects the images of `layers`, each an input number from one and a depth.
fn connect(session: &Session, layers: &[(usize, Depth)]) {
    for (index, (input, depth)) in layers.iter().enumerate() {
        let name = format!("Layer{input}");
        session.set_clip_image(&name, FULL, 4, &layer_colour(index), false);
        match depth {
            Depth::Map => {
                let name = format!("Depth{input}");
                session.set_clip_image(&name, FULL, 4, &tile_scene_depth(), false);
            }
            Depth::Value(value) => {
                session.set_param_value(&format!("layer{input}Depth"), Value::Double(*value));
            }
        }
    }
}

/// Renders `window` and returns its pixels.
fn render(session: &Session, window: [c_int; 4]) -> Vec<f32> {
    let pixels = ((window[2] - window[0]) * (window[3] - window[1])) as usize;
    session.set_clip_image("Output", window, 4, &vec![0.0; pixels * 4], false);
    assert_eq!(
        session.render(window, 0.0),
        OFX_STAT_OK,
        "message: {:?}",
        session.last_message()
    );
    assert_eq!(session.images_fetched(), session.images_released());
    session.clip_logical("Output")
}

/// Turns pixels of the test frame in OFX order into a top-down image with their channels.
fn top_down(pixels: &[f32]) -> ndarray::Array3<f32> {
    ndarray::Array3::from_shape_fn((TILE_H, TILE_W, 4), |(y, x, channel)| {
        pixels[((TILE_H - 1 - y) * TILE_W + x) * 4 + channel]
    })
}

/// Renders the layers with the library.
fn library_render(layers: &[(usize, Depth)]) -> Vec<f32> {
    let layers = layers.iter().enumerate().map(|(index, (_, depth))| Layer {
        image: top_down(&layer_colour(index)),
        depth: Some(match depth {
            Depth::Map => top_down(&tile_scene_depth())
                .slice(ndarray::s![.., .., 0])
                .to_owned(),
            Depth::Value(value) => ndarray::Array2::from_elem((TILE_H, TILE_W), *value as f32),
        }),
    });
    let mut settings = default_settings();
    settings.render.gui = false;
    settings.defocus.defocus_mode = 1;
    let coc = &mut settings.defocus.circle_of_confusion;
    (coc.size, coc.max_size) = (MAX_SIZE as f32, MAX_SIZE as f32);
    (coc.focal_plane, coc.math) = (FOCAL as f32, 0);
    (settings.render.resolution.x, settings.render.resolution.y) = (TILE_W as u32, TILE_H as u32);
    settings.render.center.x = TILE_W as f32 / 2.0;
    settings.render.center.y = TILE_H as f32 / 2.0;
    let frame = IVector4 {
        x: 0,
        y: 0,
        z: TILE_W as i32,
        w: TILE_H as i32,
    };
    let specs = RenderSpecs {
        full_region: frame,
        render_region: frame,
    };
    let renderer =
        pollster::block_on(opendefocus::OpenDefocusRenderer::new(&mut settings)).expect("renderer");
    let image = pollster::block_on(renderer.render_layers(specs, settings, layers.collect(), None))
        .expect("library render");
    (0..TILE_H)
        .rev()
        .flat_map(|y| image.slice(ndarray::s![y, .., ..]).to_owned())
        .collect()
}

/// Returns the largest difference between two pictures.
fn difference(one: &[f32], other: &[f32]) -> f32 {
    assert_eq!(one.len(), other.len());
    one.iter().zip(other).fold(0.0, |largest, (one, other)| {
        largest.max((one - other).abs())
    })
}

/// Checks the name, the context, the order of the inputs, and the parameters that differ from OpenDefocus.
#[test]
fn describe_declares_eight_optional_layers_and_no_2d_mode() {
    let session = layered_session();
    let effect = session.effect_props();
    assert_eq!(string_at(effect, OFX_PROP_LABEL, 0), "OpenDefocusLayered");
    let contexts = c"OfxImageEffectPropSupportedContexts";
    assert_eq!(prop_count(effect, contexts), 1);
    assert_eq!(
        string_at(effect, contexts, 0),
        OFX_IMAGE_EFFECT_CONTEXT_GENERAL.to_string_lossy()
    );
    let mut expected: Vec<String> = (1..=8)
        .flat_map(|input| [format!("Layer{input}"), format!("Depth{input}")])
        .collect();
    expected.extend(["Bokeh", "Output", "LensDirt", "WaterMap"].map(str::to_owned));
    let names: Vec<String> = with(|s| s.clips.iter().map(|clip| clip.name.clone()).collect());
    assert_eq!(names, expected);
    for name in names.iter().filter(|name| *name != "Output") {
        let clip = session.clip_props(name).expect("clip");
        assert_eq!(prop_int(clip, OFX_IMAGE_CLIP_PROP_OPTIONAL, 0), Some(1));
    }
    let mode = session.param_props("defocusMode").expect("hidden mode");
    assert_eq!(prop_int(mode, OFX_PARAM_PROP_SECRET, 0), Some(1));
    assert_eq!(prop_int(mode, OFX_PARAM_PROP_DEFAULT, 0), Some(1));
    for def in &LAYER_PARAMS {
        let props = session.param_props(def.name).expect("depth of a layer");
        assert_eq!(string_at(props, OFX_PARAM_PROP_PARENT, 0), "layers");
    }
}

/// Checks that OpenDefocus keeps its inputs and parameters.
#[test]
fn opendefocus_has_no_layers() {
    let session = ready_session();
    assert!(session.clip_props("Layer1").is_none());
    assert!(session.param_props("layer1Depth").is_none());
    assert!(session.param_props("layers").is_none());
    let mode = session.param_props("defocusMode").expect("mode");
    assert_eq!(prop_int(mode, OFX_PARAM_PROP_SECRET, 0), None);
    assert_eq!(prop_int(mode, OFX_PARAM_PROP_DEFAULT, 0), Some(0));
}

/// Checks that a render without any layer says so and fetches nothing.
#[test]
fn no_connected_layer_is_reported() {
    let session = layered_session();
    session.set_clip_image("Output", FULL, 4, &vec![1.0; TILE_W * TILE_H * 4], false);
    assert_eq!(session.render(FULL, 0.0), OFX_STAT_FAILED);
    assert_eq!(
        message_text(&session).as_deref(),
        Some("no layer is connected")
    );
    assert_eq!(session.images_fetched(), 0);
}

/// Checks that connected layers get a region within what they cover, and the others none.
#[test]
fn only_connected_layers_get_a_region() {
    let session = layered_session();
    connect(&session, &[(1, Depth::Map), (4, Depth::Value(10.0))]);
    let small = [50, 40, 60, 50];
    session.set_clip_image("Layer4", small, 4, &vec![0.0; 10 * 10 * 4], false);
    let (status, out) = session.regions_of_interest(Some([52.0, 42.0, 90.0, 78.0]), 0.0);
    assert_eq!(status, OFX_STAT_OK, "message: {:?}", session.last_message());
    assert_eq!(roi_of(out, "Layer1"), roi_of(out, "Depth1"));
    assert_eq!(roi_of(out, "Layer4"), small);
    for name in ["Layer2", "Layer3", "Depth4", "Layer8"] {
        let name = CString::new(format!("OfxImageClipPropRoI_{name}")).expect("no NUL");
        assert_eq!(prop_count(out, &name), 0, "{name:?}");
    }
}

/// Checks that 1, 2 and 8 layers, with depth maps and with one depth each, render as in the library, and that inputs
/// left open between them change nothing.
#[test]
#[ignore = "needs a WGPU adapter"]
fn layers_match_the_library() {
    let all: Vec<(usize, Depth)> = (1..=8)
        .map(|input| {
            let depth = Depth::Value(6.0 + input as f64);
            (input, if input % 2 == 1 { Depth::Map } else { depth })
        })
        .collect();
    let cases = [
        vec![(1, Depth::Map)],
        vec![(3, Depth::Value(13.0))],
        vec![(1, Depth::Map), (2, Depth::Value(7.0))],
        vec![(2, Depth::Value(13.0)), (7, Depth::Map)],
        all,
    ];
    for layers in cases {
        let session = layered_session();
        connect(&session, &layers);
        let picture = render(&session, FULL);
        assert_finite_alpha_within_eps(&picture);
        let off = difference(&picture, &library_render(&layers));
        assert!(off < 1.0e-6, "{} layers: {off}", layers.len());
        // The images of the layers and their maps, and the Output.
        let maps = layers
            .iter()
            .filter(|(_, depth)| matches!(depth, Depth::Map));
        assert_eq!(session.images_fetched(), layers.len() + maps.count() + 1);
    }
}

/// Checks that tiles, for which the host delivers only the requested regions, stitch to the full frame.
#[test]
#[ignore = "needs a WGPU adapter"]
fn layered_tiles_match_the_full_frame() {
    let layers = [(1, Depth::Map), (2, Depth::Value(7.0)), (5, Depth::Map)];
    let session = layered_session();
    connect(&session, &layers);
    let full = render(&session, FULL);
    let mut stitched = vec![f32::NAN; full.len()];
    for window in grid(&[0, 40, 96], &[0, 30, 80]) {
        connect(&session, &layers);
        let (status, out) = session.regions_of_interest(Some(window.map(f64::from)), 0.0);
        assert_eq!(status, OFX_STAT_OK, "message: {:?}", session.last_message());
        for (index, (input, depth)) in layers.iter().enumerate() {
            let deliver = |name: String, pixels: &[f32]| {
                let roi = roi_of(out, &name);
                let part = crop_rows(pixels, TILE_W, roi);
                session.set_clip_image_with_rod(&name, roi, FULL, 4, &part, false);
            };
            deliver(format!("Layer{input}"), &layer_colour(index));
            if matches!(depth, Depth::Map) {
                deliver(format!("Depth{input}"), &tile_scene_depth());
            }
        }
        let tile = render(&session, window);
        let width = (window[2] - window[0]) as usize;
        for (row, y) in tile.chunks(width * 4).zip(window[1]..) {
            let start = (y as usize * TILE_W + window[0] as usize) * 4;
            stitched[start..start + row.len()].copy_from_slice(row);
        }
    }
    // The map of a layer in front averages its coverage from the corner of the tile on.
    assert_stitched_within(&full, &stitched, 5.0e-4);
}

/// Checks that a layer that covers part of the frame renders like one that is empty elsewhere, and that a host may
/// deliver nothing of it for a tile that it does not reach.
#[test]
#[ignore = "needs a WGPU adapter"]
fn small_layers_are_empty_outside_their_region() {
    let layers = [(1, Depth::Map), (2, Depth::Value(7.0))];
    let part = [30, 20, 70, 60];
    let mut cropped = vec![0.0_f32; TILE_W * TILE_H * 4];
    let colour = layer_colour(1);
    for y in part[1] as usize..part[3] as usize {
        let row = (y * TILE_W + part[0] as usize) * 4..(y * TILE_W + part[2] as usize) * 4;
        cropped[row.clone()].copy_from_slice(&colour[row]);
    }
    let session = layered_session();
    connect(&session, &layers);
    session.set_clip_image("Layer2", FULL, 4, &cropped, false);
    let whole = render(&session, FULL);
    let small = crop_rows(&cropped, TILE_W, part);
    session.set_clip_image("Layer2", part, 4, &small, false);
    assert!(difference(&whole, &render(&session, FULL)) < 1.0e-6);
    let nothing = [part[0], part[1], part[0], part[1]];
    let far = [60, 60, 96, 80];
    session.set_clip_image_with_rod("Layer2", nothing, [0, 0, 8, 8], 4, &[], false);
    assert_finite_alpha_within_eps(&render(&session, far));
}

/// Checks that a render at half scale shows the full-scale picture, reduced.
#[test]
#[ignore = "needs a WGPU adapter"]
fn layered_half_scale_matches_the_reduced_full_scale() {
    /// The flat colours of the two layers, whose picture does not depend on how it was reduced.
    const COLOURS: [[f32; 4]; 2] = [[0.8, 0.6, 0.4, 1.0], [0.1, 0.0, 0.1, 0.5]];
    let session = layered_session();
    let bounds = |scale: c_int| [0, 0, 64 / scale, 64 / scale];
    let mut centre = Vec::new();
    for scale in [1, 2] {
        session.set_render_scale(1.0 / f64::from(scale), 1.0);
        let side = (64 / scale) as usize;
        for (name, colour) in ["Layer1", "Layer2"].into_iter().zip(COLOURS) {
            // The front layer covers the left half.
            let pixels: Vec<f32> = (0..side * side)
                .flat_map(|at| {
                    let covers = name == "Layer1" || at % side < side / 2;
                    if covers { colour } else { [0.0; 4] }
                })
                .collect();
            session.set_clip_image(name, bounds(scale), 4, &pixels, false);
        }
        session.set_param_value("layer1Depth", Value::Double(FOCAL));
        session.set_param_value("layer2Depth", Value::Double(6.0));
        let picture = render(&session, bounds(scale));
        let row = side / 2 * side;
        let samples = (0..32).map(|x| {
            let step = 2 / scale as usize;
            let pixels = (0..step).map(|sub| picture[(row + x * step + sub) * 4]);
            pixels.sum::<f32>() / step as f32
        });
        centre.push(samples.collect::<Vec<f32>>());
    }
    let off = difference(&centre[0], &centre[1]);
    assert!(off < 0.02, "{off}");
}
