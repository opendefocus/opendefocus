//! Hardware tests that a non-square aperture and a non-square pixel aspect keep their proportions in the bokeh of
//! one highlight.
use ndarray::Array3;

use crate::{
    OpenDefocusRenderer,
    datamodel::{
        Settings,
        defocus::DefocusMode,
        render::{FilterMode, Quality},
    },
};

/// Side of the square test frame in pixels.
const SIDE: usize = 160;
/// Side of the frame at a pixel aspect other than one, whose CoC is scaled by it: a bokeh that comes near the
/// frame edge has gather footprints clipped there.
const PIXEL_ASPECT_SIDE: usize = 512;
/// Bokeh radius in pixels.
const RADIUS: f32 = 40.0;
/// Value of the single highlight in every colour channel.
const HIGHLIGHT: f32 = 1000.0;
/// Share of the peak above which a pixel belongs to the bokeh.
const EXTENT_THRESHOLD: f32 = 0.05;
/// Pixels an Accurate bokeh extent may differ from the aperture proportions.
const ACCURATE_TOLERANCE: f32 = 2.0;
/// Share of the bokeh radius that a Fast bokeh extent may differ: its half-resolution render and sample pattern
/// soften every edge in proportion to the radius, which makes a square aperture 84 instead of 80 pixels wide.
const FAST_TOLERANCE_PER_RADIUS: f32 = 0.15;
/// Share of the highlight's total that the bokeh may gain or lose.
const ENERGY_TOLERANCE: f32 = 1e-3;

/// Aperture of a test render.
enum Aperture {
    /// Simple disc.
    Simple,
    /// Generated bokeh with this aspect ratio setting.
    Generated(f32),
    /// All-ones image aperture of (width, height) pixels.
    Image(usize, usize),
}

/// Renders one highlight in the centre of a black frame in 2D mode through `aperture` at `pixel_aspect` with
/// `quality`.
async fn bokeh(aperture: &Aperture, pixel_aspect: f32, quality: Quality) -> Array3<f32> {
    let mut settings = Settings::default();
    settings.defocus.set_defocus_mode(DefocusMode::Twod);
    settings.defocus.circle_of_confusion.size = RADIUS;
    settings.defocus.circle_of_confusion.pixel_aspect = pixel_aspect;
    let side = if crate::convolve_settings::is_square_pixel_aspect(pixel_aspect) {
        SIDE
    } else {
        PIXEL_ASPECT_SIDE
    };
    settings.render.set_quality(quality);
    settings.render.set_farm_quality(quality);
    let filter = match *aperture {
        Aperture::Simple => None,
        Aperture::Generated(aspect) => {
            settings.render.filter.set_mode(FilterMode::BokehCreator);
            settings.bokeh.aspect_ratio = aspect;
            None
        }
        Aperture::Image(width, height) => {
            settings.render.filter.set_mode(FilterMode::Image);
            Some(Array3::from_elem((height, width, 4), 1.0))
        }
    };
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let mut image = Array3::from_shape_fn((side, side, 4), |(_, _, c)| f32::from(c == 3));
    image
        .slice_mut(ndarray::s![side / 2, side / 2, ..3])
        .fill(HIGHLIGHT);
    renderer
        .render(settings, image.view_mut(), None, filter)
        .await
        .unwrap();
    image
}

/// Width and height of the green pixels above `EXTENT_THRESHOLD` of the peak, and the green total.
fn extent(image: &Array3<f32>) -> (f32, f32, f32) {
    let green = image.index_axis(ndarray::Axis(2), 1);
    let peak = green.fold(0.0f32, |peak, &value| peak.max(value));
    let (mut low, mut high) = ([usize::MAX; 2], [0; 2]);
    for ((y, x), &value) in green.indexed_iter() {
        if value > EXTENT_THRESHOLD * peak {
            low = [low[0].min(x), low[1].min(y)];
            high = [high[0].max(x), high[1].max(y)];
        }
    }
    let size = |axis: usize| (high[axis] + 1 - low[axis]) as f32;
    (size(0), size(1), green.sum())
}

/// Checks that the bokeh through `aperture` at `pixel_aspect` is `ratio` times as wide as it is tall and keeps the
/// highlight's energy.
async fn check_proportions(aperture: Aperture, pixel_aspect: f32, ratio: f32) {
    // The CoC is scaled by the pixel aspect, so a pixel aspect above one widens the bokeh along its long axis.
    let radius = RADIUS * pixel_aspect.max(1.0);
    for (quality, tolerance) in [
        (Quality::Accurate, ACCURATE_TOLERANCE),
        (Quality::Unified, FAST_TOLERANCE_PER_RADIUS * radius),
    ] {
        let (width, height, total) = extent(&bokeh(&aperture, pixel_aspect, quality).await);
        let error = if ratio < 1.0 {
            width - height * ratio
        } else {
            height - width / ratio
        };
        assert!(
            error.abs() <= tolerance,
            "{quality:?} pixel aspect {pixel_aspect} ratio {ratio}: {width} x {height}"
        );
        assert!(
            (total / HIGHLIGHT - 1.0).abs() <= ENERGY_TOLERANCE,
            "{quality:?} pixel aspect {pixel_aspect} ratio {ratio}: total {total}"
        );
    }
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// Generated bokeh with an aspect ratio of 0.5 is half as wide as it is tall.
async fn hardware_generated_aspect_ratio_squeezes_the_bokeh() {
    check_proportions(Aperture::Generated(0.5), 1.0, 0.5).await;
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// Tall and wide image apertures keep their proportions.
async fn hardware_non_square_image_apertures_keep_their_proportions() {
    check_proportions(Aperture::Image(64, 128), 1.0, 0.5).await;
    check_proportions(Aperture::Image(128, 64), 1.0, 2.0).await;
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// The bokeh is squeezed along the wide axis of the pixels, so it looks round when shown at the pixel aspect: half
/// as wide at a pixel aspect of two, half as tall at one half.
async fn hardware_pixel_aspect_squeezes_the_bokeh() {
    check_proportions(Aperture::Simple, 2.0, 0.5).await;
    check_proportions(Aperture::Simple, 0.5, 2.0).await;
}

#[tokio::test]
#[ignore = "requires a hardware GPU"]
/// The pixel aspect squeezes a non-square aperture further: generated bokeh with an aspect ratio of 0.5 is a quarter
/// as wide as it is tall at a pixel aspect of two, and round at one half.
async fn hardware_pixel_aspect_combines_with_the_aperture_aspect() {
    check_proportions(Aperture::Generated(0.5), 2.0, 0.25).await;
    check_proportions(Aperture::Generated(0.5), 0.5, 1.0).await;
}
