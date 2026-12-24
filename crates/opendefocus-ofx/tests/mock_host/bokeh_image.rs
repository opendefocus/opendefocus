//! Renders with the Image filter type on the hardware adapter: the plugin must match a direct
//! renderer call with the same image, keep the image's proportions, and give the same result in
//! tiles and at reduced scale. They need a WGPU adapter and run with `cargo test -- --ignored`.

use super::reduced_scale::check_scaled_tiles_match_full_frame_with;
use super::*;
use opendefocus::datamodel::render::FilterMode;

/// Width of the non-square test bokeh image.
pub(super) const BOKEH_W: usize = 15;
/// Height of the non-square test bokeh image.
pub(super) const BOKEH_H: usize = 5;
/// Largest relative difference of tiles in the sampled gather. A GPU blends texels in steps of 1/256, and a position that
/// is rounded differently in a tile can fall into the next step: 8.7e-6 was measured where one sample did.
const MAX_SAMPLED_DIFFERENCE: f32 = 1.5e-5;
/// Index of the Image option of the Filter Type choice.
const IMAGE_FILTER: i32 = 3;

/// An asymmetric RGBA bokeh image in OFX order (row 0 bottom): a wide block with one brighter
/// corner at the bottom left, so a row flip or a transpose changes the render.
pub(super) fn bokeh_image() -> Vec<f32> {
    let mut out = vec![0.0_f32; BOKEH_W * BOKEH_H * 4];
    for (i, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i % BOKEH_W, i / BOKEH_W);
        let value = if x < 3 && y < 2 { 1.0 } else { 0.4 };
        px.copy_from_slice(&[value; 4]);
    }
    out
}

/// A session set to the Image filter type with the test bokeh image connected.
fn image_session() -> Session {
    let session = ready_session();
    session.set_param_value("bokehFilterType", Value::Int(IMAGE_FILTER));
    session.set_clip_image(
        "Bokeh",
        [0, 0, BOKEH_W as c_int, BOKEH_H as c_int],
        4,
        &bokeh_image(),
        false,
    );
    session
}

/// Renders `source` (OFX order, `FRAME` square) with the renderer called directly and the bokeh
/// image as the filter, flipped to top-down like the CLI's image loader gives it.
fn direct_image_reference(source: &[f32], size: f32) -> Vec<f32> {
    let mut settings = opendefocus::datamodel::Settings::default();
    settings.defocus.circle_of_confusion.size = size;
    settings.render.gui = false;
    settings.render.filter.set_mode(FilterMode::Image);
    let renderer =
        pollster::block_on(opendefocus::OpenDefocusRenderer::new(&mut settings)).expect("renderer");
    let mut image = ndarray::Array3::<f32>::zeros((FRAME, FRAME, 4));
    for y in 0..FRAME {
        for x in 0..FRAME {
            for c in 0..4 {
                image[[FRAME - 1 - y, x, c]] = source[(y * FRAME + x) * 4 + c];
            }
        }
    }
    let bokeh = bokeh_image();
    let mut filter = ndarray::Array3::<f32>::zeros((BOKEH_H, BOKEH_W, 4));
    for y in 0..BOKEH_H {
        for x in 0..BOKEH_W {
            for c in 0..4 {
                filter[[BOKEH_H - 1 - y, x, c]] = bokeh[(y * BOKEH_W + x) * 4 + c];
            }
        }
    }
    pollster::block_on(renderer.render(settings, image.view_mut(), None, Some(filter)))
        .expect("direct render");
    let mut out = vec![0.0_f32; FRAME * FRAME * 4];
    for y in 0..FRAME {
        for x in 0..FRAME {
            for c in 0..4 {
                out[(y * FRAME + x) * 4 + c] = image[[FRAME - 1 - y, x, c]];
            }
        }
    }
    out
}

/// A point source at the centre of a `FRAME` square frame.
fn point_source() -> Vec<f32> {
    let mut source = vec![0.0_f32; FRAME * FRAME * 4];
    source[(FRAME / 2 * FRAME + FRAME / 2) * 4..][..4].copy_from_slice(&[1.0; 4]);
    source
}

/// Checks that the plugin output equals a direct renderer call with the same image and settings,
/// which is what the CLI does for `--bokeh`, and that the clip is fetched and released.
#[test]
#[ignore = "needs a WGPU adapter"]
fn image_filter_matches_a_direct_render_with_the_same_image() {
    let session = image_session();
    session.set_param_value("size", Value::Double(6.0));
    let frame = [0, 0, FRAME as c_int, FRAME as c_int];
    let source = point_source();
    session.set_clip_image("Source", frame, 4, &source, false);
    session.set_clip_image("Output", frame, 4, &vec![0.0; FRAME * FRAME * 4], false);
    print_adapter();
    assert_eq!(
        session.render(frame, 0.0),
        OFX_STAT_OK,
        "message: {:?}",
        session.last_message()
    );
    assert_eq!(session.images_fetched(), 3);
    assert_eq!(session.images_released(), 3);
    let output = session.clip_logical("Output");
    assert_premultiplied(&output);
    let reference = direct_image_reference(&source, 6.0);
    let max_diff = output
        .iter()
        .zip(&reference)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(max_diff <= 1e-6, "plugin differs from direct by {max_diff}");
}

/// Checks that a wide bokeh image gives a wider than tall blur, so the proportions are kept.
#[test]
#[ignore = "needs a WGPU adapter"]
fn non_square_image_keeps_its_proportions() {
    let session = image_session();
    session.set_param_value("size", Value::Double(6.0));
    let frame = [0, 0, FRAME as c_int, FRAME as c_int];
    session.set_clip_image("Source", frame, 4, &point_source(), false);
    session.set_clip_image("Output", frame, 4, &vec![0.0; FRAME * FRAME * 4], false);
    assert_eq!(session.render(frame, 0.0), OFX_STAT_OK);
    let output = session.clip_logical("Output");
    let lit: Vec<(usize, usize)> = output
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, px)| px[0] > 1e-4)
        .map(|(i, _)| (i % FRAME, i / FRAME))
        .collect();
    assert!(!lit.is_empty(), "nothing was rendered");
    let extent = |f: fn(&(usize, usize)) -> usize| {
        lit.iter().map(f).max().unwrap_or(0) - lit.iter().map(f).min().unwrap_or(0) + 1
    };
    let (width, height) = (extent(|p| p.0), extent(|p| p.1));
    assert!(2 * width >= 3 * height, "extent {width} x {height}");
}

/// Checks that tiles, each given the whole Bokeh image through its region of interest, stitch to
/// the full-frame render.
#[test]
#[ignore = "needs a WGPU adapter"]
fn image_filter_tiles_match_the_full_frame() {
    let session = image_session();
    session.set_param_value("size", Value::Double(6.0));
    let colour = tile_scene_colour();
    let full = render_windows(&session, &colour, None, &[FULL], false);
    let tiles = render_windows(
        &session,
        &colour,
        None,
        &grid(&[0, 40, 96], &[0, 30, 80]),
        false,
    );
    assert_stitched_within(&full, &tiles, MAX_SAMPLED_DIFFERENCE);
}

/// Checks that tiles at half and quarter render scale match the full frame with the Image filter.
#[test]
#[ignore = "needs a WGPU adapter"]
fn image_filter_tiles_match_the_full_frame_at_reduced_scale() {
    check_scaled_tiles_match_full_frame_with(0.5, true);
    check_scaled_tiles_match_full_frame_with(0.25, true);
}

/// Checks that a square bokeh image on a wide frame stays square.
#[test]
#[ignore = "needs a WGPU adapter"]
fn square_image_stays_square_on_a_wide_frame() {
    let session = ready_session();
    session.set_param_value("bokehFilterType", Value::Int(IMAGE_FILTER));
    session.set_param_value("size", Value::Double(10.0));
    session.set_clip_image("Bokeh", [0, 0, 9, 9], 4, &vec![1.0; 9 * 9 * 4], false);
    let mut source = vec![0.0_f32; TILE_W * TILE_H * 4];
    source[(TILE_H / 2 * TILE_W + TILE_W / 2) * 4..][..4].copy_from_slice(&[1.0; 4]);
    session.set_clip_image("Source", FULL, 4, &source, false);
    session.set_clip_image("Output", FULL, 4, &vec![0.0; TILE_W * TILE_H * 4], false);
    assert_eq!(session.render(FULL, 0.0), OFX_STAT_OK);
    let output = session.clip_logical("Output");
    let lit: Vec<(usize, usize)> = output
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, px)| px[0] > 1e-4)
        .map(|(i, _)| (i % TILE_W, i / TILE_W))
        .collect();
    let ext = |f: fn(&(usize, usize)) -> usize| {
        lit.iter().map(f).max().unwrap() - lit.iter().map(f).min().unwrap() + 1
    };
    eprintln!("extent {} x {}", ext(|p| p.0), ext(|p| p.1));
    assert!(ext(|p| p.0).abs_diff(ext(|p| p.1)) <= 2);
}
