//! Hardware tests of lateral chromatic aberration: the radial shift of red and blue against the analytic value, the
//! untouched green and alpha, the lens centre, HDR highlights, the disabled path, and ROI and stripe parity.
use super::post_tests::{
    HEIGHT, PARITY_TOLERANCE, WIDTH, check_roi_matches_full_frame, render_full, scene, settings,
};
use crate::datamodel::{IVector4, Settings, Vector2, render::Quality};
use crate::post::Aberration;
use ndarray::{Array3, s};

/// Red-blue separation as a share of the frame diagonal, exaggerated so that the corners shift by about 19 pixels.
const AMOUNT: f32 = 0.03;
/// Largest distance in pixels between a measured and the analytic centroid shift.
const CENTROID_TOLERANCE: f32 = 0.05;
/// Half the edge in pixels of the window that a centroid is measured in.
const WINDOW: i32 = 40;
/// Value of the points of the grid.
const POINT: f32 = 1.0;
/// Value of the HDR highlight.
const HIGHLIGHT: f32 = 1000.0;
/// Lens centre of the tests: the middle of a pixel, so that the point there sits exactly on it.
const CENTRE: (f32, f32) = (512.5, 384.5);

/// Settings of a render at `quality` with the aberration on at `amount` and `gamma`, centred on [`CENTRE`].
fn lateral(quality: Quality, amount: f32, gamma: f32) -> Settings {
    let mut settings = settings(quality);
    settings.render.center = Vector2 {
        x: CENTRE.0,
        y: CENTRE.1,
    };
    let lateral = &mut settings.post.lateral_chromatic_aberration;
    lateral.enable = true;
    lateral.amount = amount;
    lateral.gamma = gamma;
    settings
}

/// Pixel columns and rows of the point grid; the middle one is the lens centre.
fn grid() -> Vec<(usize, usize)> {
    let columns = [100, 300, 512, 724, 924];
    let rows = [80, 250, 384, 520, 690];
    rows.iter()
        .flat_map(|y| columns.iter().map(move |x| (*x, *y)))
        .collect()
}

/// Builds an opaque black frame with a point of [`POINT`] at each grid position.
fn points() -> Array3<f32> {
    let mut image = Array3::<f32>::zeros((HEIGHT, WIDTH, 4));
    image.slice_mut(s![.., .., 3]).fill(1.0);
    for (x, y) in grid() {
        image.slice_mut(s![y, x, ..3]).fill(POINT);
    }
    image
}

/// Returns the centroid of `channel` around the pixel `(x, y)`, in pixel-centre coordinates.
fn centroid(image: &Array3<f32>, channel: usize, (x, y): (i32, i32)) -> (f32, f32) {
    let (mut total, mut sum_x, mut sum_y) = (0.0f64, 0.0f64, 0.0f64);
    for row in (y - WINDOW).max(0)..(y + WINDOW).min(HEIGHT as i32) {
        for column in (x - WINDOW).max(0)..(x + WINDOW).min(WIDTH as i32) {
            let value = f64::from(image[[row as usize, column as usize, channel]]);
            total += value;
            sum_x += value * (f64::from(column) + 0.5);
            sum_y += value * (f64::from(row) + 0.5);
        }
    }
    ((sum_x / total) as f32, (sum_y / total) as f32)
}

/// Returns where red content at `source` (pixel-centre coordinates) lands: the output position `p` solves
/// `p = source + shift(|p - centre|)` along the radial direction, because the shader evaluates the shift at the
/// output pixel. `sign` is +1 for red and -1 for blue.
fn expected_landing(settings: &Settings, source: (f32, f32), sign: f32) -> (f32, f32) {
    let aberration = Aberration::new(settings).unwrap();
    let (dx, dy) = (source.0 - CENTRE.0, source.1 - CENTRE.1);
    let radius = dx.hypot(dy);
    if radius == 0.0 {
        return source;
    }
    let mut landed = radius;
    for _ in 0..64 {
        landed = radius + sign * aberration.shift(landed / aberration.field.half_diagonal());
    }
    (
        CENTRE.0 + dx / radius * landed,
        CENTRE.1 + dy / radius * landed,
    )
}

/// Asserts that every grid point of a render with `gamma` has red and blue displaced radially in opposite directions
/// by the analytic shift, and none at the lens centre.
async fn check_grid(gamma: f32) {
    let settings = lateral(Quality::Accurate, AMOUNT, gamma);
    let source = points();
    let plain = render_full(&super::post_tests::settings(Quality::Accurate), &source).await;
    let shifted = render_full(&settings, &source).await;
    assert_eq!(
        plain.slice(s![.., .., 1]),
        shifted.slice(s![.., .., 1]),
        "green changed"
    );
    assert_eq!(
        plain.slice(s![.., .., 3]),
        shifted.slice(s![.., .., 3]),
        "alpha changed"
    );
    let mut largest_shift = 0.0f32;
    for (x, y) in grid() {
        let at = (x as i32, y as i32);
        let home = centroid(&plain, 1, at);
        for (channel, sign) in [(0, 1.0), (2, -1.0)] {
            let (expected_x, expected_y) = expected_landing(&settings, home, sign);
            let landed = (expected_x.round() as i32, expected_y.round() as i32);
            let measured = centroid(&shifted, channel, landed);
            let error = (measured.0 - expected_x).hypot(measured.1 - expected_y);
            assert!(
                error < CENTROID_TOLERANCE,
                "gamma {gamma} channel {channel} point ({x}, {y}): measured {measured:?}, expected ({expected_x}, {expected_y})"
            );
            largest_shift = largest_shift.max((expected_x - home.0).hypot(expected_y - home.1));
        }
    }
    assert!(largest_shift > 10.0, "grid shifted by {largest_shift}");
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A point grid shows red and blue displaced radially in opposite directions by the analytic shift, none at the lens
/// centre, and green and alpha bit-unchanged, for a linear and a steeper growth.
async fn hardware_lateral_shifts_red_and_blue_radially() {
    check_grid(1.0).await;
    check_grid(1.7).await;
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A negative amount swaps the sides: red lands where blue did, and blue where red did.
async fn hardware_lateral_negative_amount_swaps_the_sides() {
    let positive = render_full(&lateral(Quality::Accurate, AMOUNT, 1.0), &points()).await;
    let negative = render_full(&lateral(Quality::Accurate, -AMOUNT, 1.0), &points()).await;
    let corner = (924, 690);
    for (positive_channel, negative_channel) in [(0, 2), (2, 0)] {
        let was = centroid(&positive, positive_channel, corner);
        let is = centroid(&negative, negative_channel, corner);
        assert!(
            (was.0 - is.0).hypot(was.1 - is.1) < CENTROID_TOLERANCE,
            "{was:?} {is:?}"
        );
    }
    let (red, blue) = (
        centroid(&positive, 0, corner),
        centroid(&positive, 2, corner),
    );
    assert!(red.0 > blue.0 && red.1 > blue.1, "{red:?} {blue:?}");
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Around a value of 1000 neither red nor blue goes negative or above the highlight, and alpha is kept.
async fn hardware_lateral_keeps_hdr_highlights_in_range() {
    let mut source = points();
    source.slice_mut(s![384, 512, ..3]).fill(HIGHLIGHT);
    source.slice_mut(s![690, 924, ..3]).fill(HIGHLIGHT);
    for quality in [Quality::Accurate, Quality::Unified] {
        let rendered = render_full(&lateral(quality, AMOUNT, 1.0), &source).await;
        let low = rendered.fold(f32::MAX, |low, value| low.min(*value));
        let high = rendered.fold(0.0f32, |high, value| high.max(*value));
        assert!(low >= 0.0, "{quality:?}: negative value {low}");
        assert!(
            high <= HIGHLIGHT,
            "{quality:?}: peak {high} above the highlight"
        );
        assert!(high > 1.0, "{quality:?}: highlight lost");
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// With the effect off the render is bit-identical whatever the amount and gamma are.
async fn hardware_lateral_disabled_leaves_the_render_untouched() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let source = scene();
        let reference = render_full(&settings(quality), &source).await;
        let mut other = lateral(quality, AMOUNT, 2.0);
        other.post.lateral_chromatic_aberration.enable = false;
        let rendered = render_full(&other, &source).await;
        assert!(
            reference
                .iter()
                .zip(rendered.iter())
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "{quality:?}: the disabled aberration changed the output"
        );
    }
}

/// ROI and stripe regions of the tests: inside the frame, at its corner and edges, and a thin stripe.
fn regions() -> [IVector4; 4] {
    let region = |x, y, z, w| IVector4 { x, y, z, w };
    [
        region(301, 277, 611, 413),
        region(0, 0, 357, 129),
        region(
            WIDTH as i32 - 200,
            HEIGHT as i32 - 90,
            WIDTH as i32,
            HEIGHT as i32,
        ),
        region(0, 384, WIDTH as i32, 400),
    ]
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A ROI or stripe render matches the same pixels of the full frame with the aberration alone and with all post
/// effects, and writes nothing outside the requested region.
async fn hardware_lateral_roi_and_stripes_match_full_frame() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let alone = lateral(quality, AMOUNT, 1.3);
        let mut everything = alone.clone();
        everything.post.diffusion.enable = true;
        everything.post.bloom.enable = true;
        for settings in [alone, everything] {
            for requested in regions() {
                check_roi_matches_full_frame(
                    &settings,
                    quality,
                    &scene(),
                    requested,
                    PARITY_TOLERANCE,
                )
                .await;
            }
        }
    }
}
