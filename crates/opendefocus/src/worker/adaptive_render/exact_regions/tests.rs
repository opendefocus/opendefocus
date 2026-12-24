//! Tests for the selection of Fast's exact regions, the gather's skipped quadrants and the blend.
use super::*;

/// Edge in pixels of the square test frames.
const SIZE: usize = 64;
/// Largest CoC radius of the test frames.
const MAX_RADIUS: f32 = 30.0;

/// Returns a frame whose CoC is `left` in the left half and `right` in the right half.
fn split(left: f32, right: f32) -> Array2<f32> {
    Array2::from_shape_fn(
        (SIZE, SIZE),
        |(_, x)| if x < SIZE / 2 { left } else { right },
    )
}

#[test]
/// A uniformly blurred or uniformly sharp frame has no hard tile.
fn uniform_frames_have_no_hard_tiles() {
    for coc in [0.0, 12.0, -20.0] {
        let hard = hard_tiles(
            &Array2::from_elem((SIZE, SIZE), coc),
            MAX_RADIUS,
            1.0,
            (0, 0),
        );
        assert!(hard.iter().all(|&is_hard| !is_hard), "CoC {coc}");
    }
}

#[test]
/// A uniform blur too small for the half-size render makes every tile hard.
fn small_blur_is_hard() {
    for coc in [1.5, 3.0, -4.5] {
        let hard = hard_tiles(
            &Array2::from_elem((SIZE, SIZE), coc),
            MAX_RADIUS,
            1.0,
            (0, 0),
        );
        assert!(hard.iter().all(|&is_hard| is_hard), "CoC {coc}");
    }
}

#[test]
/// A depth edge with a sharp side makes the tile that holds it hard, and in-focus tiles beyond the blur's reach
/// stay with the half-size render.
fn sharp_depth_edge_is_hard() {
    let hard = hard_tiles(&split(0.0, 12.0), MAX_RADIUS, 1.0, (0, 0));
    for ((_, x), &is_hard) in hard.indexed_iter() {
        assert_eq!(is_hard, x == SIZE / TILE / 2 - 1, "tile column {x}");
    }
}

#[test]
/// In-focus tiles that the blurred half cannot reach stay with the half-size render; the blurred half is small enough
/// to be exact.
fn unreached_focus_is_not_hard() {
    let hard = hard_tiles(&split(0.0, 1.8), MAX_RADIUS, 1.0, (0, 0));
    for ((_, x), &is_hard) in hard.indexed_iter() {
        assert_eq!(is_hard, x >= SIZE / TILE / 2, "tile column {x}");
    }
}

#[test]
/// An edge between two strongly blurred layers stays with the half-size render.
fn blurred_edge_is_not_hard() {
    let hard = hard_tiles(&split(-20.0, 24.0), MAX_RADIUS, 1.0, (0, 0));
    assert!(hard.iter().all(|&is_hard| !is_hard));
}

#[test]
/// Weights are 1 in hard tiles and fall to 0 within the feather.
fn feather_falls_off_around_hard_tiles() {
    let mut hard = Array2::from_elem((SIZE / TILE, SIZE / TILE), false);
    hard[(0, 0)] = true;
    let weights = feather_weights(&hard, (SIZE, SIZE), (0, 0));
    assert_eq!(weights[(TILE - 1, TILE - 1)], 1.0);
    let inside = weights[(0, TILE + 4)];
    assert!(inside > 0.0 && inside < 1.0, "{inside}");
    assert_eq!(weights[(0, TILE + FEATHER as usize)], 0.0);
    assert_eq!(weights[(SIZE - 1, SIZE - 1)], 0.0);
}

#[test]
/// Every pixel with a weight lies in a gathered cell.
fn gathered_cells_cover_every_weighted_pixel() {
    let hard = hard_tiles(&split(0.0, 12.0), MAX_RADIUS, 1.0, (0, 0));
    let weights = feather_weights(&hard, (SIZE, SIZE), (0, 0));
    let cells = gathered_cells(&hard, (SIZE, SIZE), (0, 0));
    for ((y, x), &weight) in weights.indexed_iter() {
        assert!(
            weight == 0.0 || cells[(y / CELL, x / CELL)],
            "pixel {y},{x}"
        );
    }
}

#[test]
/// Quadrants map to the cells of the frame, also for a block that starts off the tile grid, and written tiles outside
/// the hard ones are sparse.
fn skipped_quadrants_follow_cells() {
    let full = IVector4 {
        x: 0,
        y: 0,
        z: SIZE as i32,
        w: SIZE as i32,
    };
    let mut cells = Array2::from_elem((SIZE / CELL, SIZE / CELL), false);
    cells[(0, 1)] = true;
    cells[(3, 2)] = true;
    cells[(0, 2)] = true;
    let mut hard = Array2::from_elem((SIZE / TILE, SIZE / TILE), false);
    hard[(0, 1)] = true;
    let cells = GatherCells {
        written: cells,
        hard,
    };
    let skipped = skipped_quadrants(
        &cells,
        &full,
        &IVector4 {
            x: 4,
            y: 0,
            z: 36,
            w: 32,
        },
    );
    let sparse = SPARSE_TILE;
    assert_eq!(
        skipped,
        vec![
            0b1101 | sparse,
            0b1110,
            0b1111,
            0b1111,
            0b1011 | sparse,
            0b1111
        ]
    );
}

#[test]
/// The blend mixes the exact output in by its weight and leaves unweighted pixels alone.
fn blend_uses_weights() {
    let full = IVector4 {
        x: 0,
        y: 0,
        z: 4,
        w: 1,
    };
    let frame = FrameGeometry {
        width: 4,
        height: 1,
        image: full,
        full,
        requested: full,
        channels: 4,
    };
    let exact = Exact {
        weights: Array2::from_shape_vec((1, 4), vec![0.0, 0.5, 1.0, 1.0]).unwrap(),
        parts: vec![(
            frame.full,
            IVector4 {
                x: 1,
                y: 0,
                z: 3,
                w: 1,
            },
            Array3::from_elem((1, 4, 5), 2.0),
        )],
    };
    let mut image = Array3::<f32>::zeros((1, 4, 4));
    blend(&mut image.view_mut(), &frame, &frame.requested, &exact);
    assert_eq!(
        image
            .index_axis(ndarray::Axis(2), 0)
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![0.0, 1.0, 2.0, 0.0]
    );
}

#[test]
/// A pixel the gather skipped takes the exact render's difference from the half-size render around it: a difference
/// that changes linearly comes back exactly, over half-size detail the exact render does not have there.
fn blend_interpolates_skipped_pixels() {
    let full = IVector4 {
        x: 0,
        y: 0,
        z: 5,
        w: 3,
    };
    let frame = FrameGeometry {
        image: full,
        width: 5,
        height: 3,
        full,
        requested: full,
        channels: 4,
    };
    let difference = |y: usize, x: usize| 0.1 * x as f32 - 0.2 * y as f32;
    let half = Array3::from_shape_fn((3, 5, 4), |(y, x, channel)| {
        0.4 + 0.02 * ((x * 7 + y * 3 + channel) % 5) as f32
    });
    let output = Array3::from_shape_fn((3, 5, 5), |(y, x, channel)| {
        let gathered = x % 2 == 0 && y % 2 == 0;
        if gathered {
            half[(y, x, channel.min(3))] + difference(y, x)
        } else {
            f32::NAN
        }
    });
    let exact = Exact {
        weights: Array2::from_elem((3, 5), 0.5),
        parts: vec![(full, full, output)],
    };
    let mut image = half.clone();
    blend(&mut image.view_mut(), &frame, &frame.requested, &exact);
    for ((y, x, channel), &value) in image.indexed_iter() {
        let expected = half[(y, x, channel)] + 0.5 * difference(y, x);
        assert!(
            (value - expected).abs() < 1e-5,
            "({y},{x},{channel}): {value} != {expected}"
        );
    }
}

#[test]
/// Speckles of the half-size render beside a small bright light do not push the dark pixels between them below zero.
fn blend_keeps_pixels_beside_speckles_in_range() {
    let full = IVector4 {
        x: 0,
        y: 0,
        z: 5,
        w: 3,
    };
    let frame = FrameGeometry {
        image: full,
        width: 5,
        height: 3,
        full,
        requested: full,
        channels: 4,
    };
    let exact = Exact {
        weights: Array2::from_elem((3, 5), 0.9),
        parts: vec![(full, full, Array3::from_elem((3, 5, 5), 0.06))],
    };
    let mut image = Array3::from_elem((3, 5, 4), 0.05_f32);
    image.slice_mut(ndarray::s![0, 2, ..]).fill(12.0);
    blend(&mut image.view_mut(), &frame, &frame.requested, &exact);
    for ((y, x, channel), &value) in image.indexed_iter() {
        if (y, x) != (0, 2) {
            assert!(
                (0.05..=0.061).contains(&value),
                "({y},{x},{channel}): {value}"
            );
        }
    }
}

#[test]
/// A frame that starts off the tile grid selects the same tiles as the whole frame it is cut from.
fn offset_frames_follow_the_global_grid() {
    let coc = split(0.0, 12.0);
    let whole = hard_tiles(&coc, MAX_RADIUS, 1.0, (0, 0));
    let cut = coc.slice(ndarray::s![5.., 3..]).to_owned();
    let offset = grid_offset(&IVector4 {
        x: 3,
        y: 5,
        z: SIZE as i32,
        w: SIZE as i32,
    });
    assert_eq!(offset, (5, 3));
    let shifted = hard_tiles(&cut, MAX_RADIUS, 1.0, offset);
    assert_eq!(shifted, whole);
    let weights = feather_weights(&whole, (SIZE, SIZE), (0, 0));
    let cut_weights = feather_weights(&shifted, cut.dim(), offset);
    assert_eq!(cut_weights, weights.slice(ndarray::s![5.., 3..]));
}
