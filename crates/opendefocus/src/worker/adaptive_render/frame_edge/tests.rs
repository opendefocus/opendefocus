//! Tests for the extension of a frame past its edges, and hardware tests of lights and flat fields beside them.
use super::*;
use crate::{
    OpenDefocusRenderer,
    datamodel::{
        defocus::DefocusMode,
        render::{Quality, RenderSpecs},
    },
};
use ndarray::{Axis, s};

/// Frame height and width of the hardware tests.
const SIZE: (usize, usize) = (128, 192);

#[test]
/// Lines outside a frame mirror the ones inside, folded where the frame has too few.
fn mirrored_lines_fold_into_the_frame() {
    let lines: Vec<usize> = (-5..8).map(|at| mirrored(at, 3)).collect();
    assert_eq!(lines, [1, 2, 2, 1, 0, 0, 1, 2, 2, 1, 0, 0, 1]);
}

#[test]
/// The extension mirrors surfaces and the CoC behind a silhouette and keeps the frame itself, but leaves out a small light.
fn the_extension_mirrors_all_but_lights() {
    let mut source = SourceFrame {
        rgba: Array3::from_shape_fn((40, 50, 4), |(_, x, channel)| {
            if channel == ALPHA || x >= 25 {
                1.0
            } else {
                0.5
            }
        }),
        coc: Array2::from_shape_fn((40, 50), |(y, _)| 8.0 + (y % 2) as f32),
    };
    for channel in 0..ALPHA {
        source.rgba[[20, 3, channel]] = 500.0;
    }
    let padded = pad(&source, [10, 0], [12, 7]);
    assert_eq!(padded.coc.dim(), (50, 69));
    for ((y, x), &coc) in padded.coc.indexed_iter() {
        let at = (mirrored(y as i64 - 10, 40), mirrored(x as i64 - 12, 50));
        assert_eq!(coc, source.coc[at]);
        let pixel = padded.rgba[[y, x, 0]];
        if at == (20, 3) && x < 12 {
            assert!(pixel < 0.1, "the light was mirrored: {pixel}");
        } else {
            assert_eq!(pixel, source.rgba[[at.0, at.1, 0]], "({x}, {y})");
        }
        assert_eq!(padded.rgba[[y, x, ALPHA]], 1.0);
    }
}

#[test]
/// Every side is extended for the largest disc near it, however large the discs elsewhere are.
fn the_extension_fits_the_discs_near_each_side() {
    let mut coc = Array2::from_elem((200, 300), 2.0);
    coc[[100, 70]] = -40.0;
    coc[[190, 150]] = 25.0;
    let mut settings = Settings::default();
    let small = 2 + REACH_MARGIN;
    assert_eq!(
        edge_reach(&coc, &settings, 64.0),
        [40 + REACH_MARGIN, small, small, 25 + REACH_MARGIN]
    );
    assert_eq!(
        edge_reach(&coc, &settings, 16.0),
        [small, small, small, 16 + REACH_MARGIN]
    );
    settings.non_uniform.axial_aberration.enable = true;
    settings.non_uniform.axial_aberration.amount = 12.0;
    // Discs twice as large: the one in the middle now counts for the bottom edge too.
    assert_eq!(edge_reach(&coc, &settings, 64.0)[3], 80 + REACH_MARGIN);
}

#[test]
/// A slope goes on past every edge and into the corners without a kink, but not through a silhouette or the focus.
fn the_extension_continues_slopes() {
    let slope = |y: i64, x: i64| -20.0 + 0.25 * y as f32 - 0.125 * x as f32;
    let inside = |at: usize, before: i64| at as i64 - before;
    let mut source = SourceFrame {
        rgba: Array3::ones((40, 50, 4)),
        coc: Array2::from_shape_fn((40, 50), |(y, x)| slope(y as i64, x as i64)),
    };
    let padded = pad(&source, [10, 12], [9, 7]);
    for ((y, x), &coc) in padded.coc.indexed_iter() {
        assert_eq!(coc, slope(inside(y, 10), inside(x, 9)), "({x}, {y})");
    }
    source.coc.slice_mut(s![4.., ..]).fill(30.0);
    let padded = pad(&source, [10, 0], [0, 0]);
    for distance in 1..=10 {
        let expected = if distance < 4 {
            slope(-(distance as i64), 0)
        } else {
            source.coc[[distance - 1, 0]]
        };
        assert_eq!(padded.coc[[10 - distance, 0]], expected, "{distance}");
    }
    source.coc = Array2::from_shape_fn((40, 50), |(y, _)| 0.5 * y as f32 + 1.0);
    let padded = pad(&source, [10, 0], [0, 0]);
    assert_eq!(padded.coc.slice(s![..11, 0]).sum(), 1.5);
}

/// Renders rows `rows` of `image` with `coc` in `quality`; the other rows keep the source.
async fn render(
    image: &Array3<f32>,
    coc: Array2<f32>,
    quality: Quality,
    rows: [i32; 2],
) -> Array3<f32> {
    let mut settings = Settings::default();
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = 32.0;
    settings.render.set_quality(quality);
    settings.render.set_farm_quality(quality);
    let (height, width) = (SIZE.0 as i32, SIZE.1 as i32);
    let specs = RenderSpecs::from_rects(
        glam::IVec4::new(0, 0, width, height),
        glam::IVec4::new(0, rows[0], width, rows[1]),
    );
    let mut output = image.clone();
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    renderer
        .render_stripe(specs, settings, output.view_mut(), Some(coc), None)
        .await
        .unwrap();
    output
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// The disc of a light beside the frame edge is even on a floor that slopes towards or away from the camera too.
async fn hardware_a_light_on_a_floor_draws_a_uniform_disc_at_the_frame_edge() {
    let mut image = Array3::from_elem((SIZE.0, SIZE.1, 4), 0.1);
    image.index_axis_mut(Axis(2), ALPHA).fill(1.0);
    let light = SIZE.0 - 8;
    image
        .slice_mut(s![light..light + 3, 95..98, ..ALPHA])
        .fill(40.0);
    for quality in [Quality::Accurate, Quality::Unified] {
        for (coc, slope) in [(-16.0, 0.2), (-16.0, -0.2), (16.0, 0.2), (16.0, -0.2)] {
            let floor = Array2::from_shape_fn(SIZE, |(y, _)| {
                (coc + slope * (y as f32 - light as f32)).clamp(coc - 8.0, coc + 8.0)
            });
            let output = render(&image, floor, quality, [0, SIZE.0 as i32]).await;
            let [top, bottom] = [light - 8, SIZE.0 - 3].map(|y| output[[y, 96, 0]] - 0.1);
            assert!(
                (bottom / top - 1.0).abs() < 0.03,
                "{quality:?} {coc} {slope}: {bottom} at the edge, {top} away from it"
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// The disc of a light beside a frame corner is as bright at the corner as in its middle, on both sides of the focus,
/// in both qualities, over a surface that stays flat up to the edge, and a stripe renders it as the whole frame does.
async fn hardware_a_light_beside_the_frame_edge_draws_a_uniform_disc() {
    const SURFACE: f32 = 0.2;
    let mut image = Array3::from_elem((SIZE.0, SIZE.1, 4), SURFACE);
    image.index_axis_mut(Axis(2), ALPHA).fill(1.0);
    image
        .slice_mut(s![SIZE.0 - 6..SIZE.0 - 3, SIZE.1 - 6..SIZE.1 - 3, ..ALPHA])
        .fill(40.0);
    let whole = [0, SIZE.0 as i32];
    let flat = |coc| Array2::from_elem(SIZE, coc);
    for quality in [Quality::Accurate, Quality::Unified] {
        for coc in [-12.0, 12.0] {
            let output = render(&image, flat(coc), quality, whole).await;
            let middle = output[[SIZE.0 - 9, SIZE.1 - 9, 0]] - SURFACE;
            for (y, x) in [(1, 1), (1, 5), (5, 1), (3, 3), (12, 6)] {
                let disc = output[[SIZE.0 - y, SIZE.1 - x, 0]] - SURFACE;
                assert!(
                    (disc / middle - 1.0).abs() < 0.02,
                    "{quality:?} {coc}: {disc} against {middle} at {y} rows and {x} columns from the corner"
                );
            }
            for corner in [[0, 0, 0], [0, SIZE.1 - 1, 0], [SIZE.0 - 1, 0, 0]] {
                assert!((output[corner] - SURFACE).abs() < 1e-5, "{quality:?} {coc}");
            }
            let first = SIZE.0 - 20;
            let stripe = render(&image, flat(coc), quality, [first as i32, whole[1]]).await;
            for (stripe, output) in stripe
                .slice(s![first.., .., ..])
                .iter()
                .zip(output.slice(s![first.., .., ..]))
            {
                assert!(
                    (stripe - output).abs() < 1e-4,
                    "{quality:?} {coc}: {stripe} against {output}"
                );
            }
        }
    }
}
