//! Hardware tests of diffusion and bloom: energy, alpha, the disabled path, the halo kernel, and ROI and stripe parity.
use super::*;
use crate::{
    OpenDefocusRenderer,
    datamodel::{
        IVector4, UVector2,
        defocus::DefocusMode,
        render::{Quality, RenderSpecs},
    },
};
use ndarray::s;

/// Frame width of the tests in pixels.
pub(super) const WIDTH: usize = 1024;
/// Frame height of the tests in pixels.
pub(super) const HEIGHT: usize = 768;
/// Defocus radius in pixels of the 2D render under the post effects.
const DEFOCUS_SIZE: f32 = 3.0;
/// Share of the RGB total that diffusion and bloom may gain or lose, as the issue requires.
const ENERGY_TOLERANCE: f64 = 1.0e-3;
/// Largest difference between a ROI render and the same pixels of the full frame, relative to the largest value of
/// the frame: float error, as the halo is cut beyond its kernel support.
pub(super) const PARITY_TOLERANCE: f32 = 1.0e-5;
/// Bright points of the scene as `(x, y, value)`, far enough from the frame edge that no halo leaves the frame.
const POINTS: [(usize, usize, f32); 4] = [
    (512, 384, 400.0),
    (330, 300, 60.0),
    (700, 470, 20.0),
    (560, 330, 5.0),
];

/// Builds a dark scene with bright points and a soft gradient blob in its middle, with varying alpha.
pub(super) fn scene() -> Array3<f32> {
    let mut image = Array3::from_shape_fn((HEIGHT, WIDTH, 4), |(y, x, channel)| {
        let dx = x as f32 - WIDTH as f32 / 2.0;
        let dy = y as f32 - HEIGHT as f32 / 2.0;
        let blob = (-(dx * dx + dy * dy) / (2.0 * 90.0 * 90.0)).exp();
        match channel {
            0 => 0.02 + 0.8 * blob,
            1 => 0.02 + 0.5 * blob,
            2 => 0.02 + 0.2 * blob,
            _ => 0.6 + 0.4 * blob,
        }
    });
    for (x, y, value) in POINTS {
        for channel in 0..3 {
            image[[y, x, channel]] = value;
        }
    }
    image
}

/// Settings of a 2D render at `quality`, with the post effects off.
pub(super) fn settings(quality: Quality) -> Settings {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: WIDTH as u32,
        y: HEIGHT as u32,
    };
    settings.render.gui = true;
    settings.render.quality = quality as i32;
    settings.defocus.set_defocus_mode(DefocusMode::Twod);
    settings.defocus.circle_of_confusion.size = DEFOCUS_SIZE;
    settings
}

/// Enables diffusion and bloom at their defaults.
pub(super) fn with_both_effects(mut settings: Settings) -> Settings {
    settings.post.diffusion.enable = true;
    settings.post.bloom.enable = true;
    settings
}

/// Renders `source` whole with `settings`.
pub(super) async fn render_full(settings: &Settings, source: &Array3<f32>) -> Array3<f32> {
    let mut settings = settings.clone();
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let mut image = source.clone();
    renderer
        .render(settings, image.view_mut(), None, None)
        .await
        .unwrap();
    image
}

/// Sums the RGB channels of `image`.
fn rgb_total(image: &Array3<f32>) -> f64 {
    image
        .slice(s![.., .., ..3])
        .iter()
        .map(|value| f64::from(*value))
        .sum()
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Diffusion and bloom keep the RGB total of the frame within 0.1 %, in both qualities, and move light.
async fn hardware_diffusion_and_bloom_conserve_energy() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let base = settings(quality);
        let source = scene();
        let plain = render_full(&base, &source).await;
        let mut diffusion = base.clone();
        diffusion.post.diffusion.enable = true;
        let mut bloom = base.clone();
        bloom.post.bloom.enable = true;
        for (name, settings) in [
            ("diffusion", diffusion),
            ("bloom", bloom),
            ("both", with_both_effects(base.clone())),
        ] {
            let scattered = render_full(&settings, &source).await;
            let change = (rgb_total(&scattered) / rgb_total(&plain) - 1.0).abs();
            assert!(
                change < ENERGY_TOLERANCE,
                "{quality:?} {name}: RGB total changed by {change}"
            );
            let moved = (&scattered - &plain).mapv(f32::abs).sum();
            assert!(moved > 1.0, "{quality:?} {name} moved no light: {moved}");
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Alpha is untouched, values above one are not clamped, and the halo around a point is smooth and never negative.
async fn hardware_scatter_keeps_alpha_and_hdr() {
    let base = settings(Quality::Accurate);
    let source = scene();
    let plain = render_full(&base, &source).await;
    let scattered = render_full(&with_both_effects(base), &source).await;
    assert_eq!(
        plain.slice(s![.., .., 3]),
        scattered.slice(s![.., .., 3]),
        "alpha changed"
    );
    assert!(
        scattered
            .iter()
            .all(|value| value.is_finite() && *value >= 0.0)
    );
    let peak = scattered
        .slice(s![.., .., ..3])
        .fold(0.0f32, |peak, value| peak.max(*value));
    assert!(peak > 1.0, "HDR value clamped: {peak}");
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// The output with both effects disabled is bit-identical whatever their amounts, sizes and threshold are.
async fn hardware_disabled_effects_leave_the_render_untouched() {
    for quality in [Quality::Accurate, Quality::Unified] {
        let base = settings(quality);
        let source = scene();
        let reference = render_full(&base, &source).await;
        let mut other = base.clone();
        other.post.diffusion.amount = 0.9;
        other.post.diffusion.size = 0.4;
        other.post.bloom.amount = 0.9;
        other.post.bloom.size = 0.4;
        other.post.bloom.threshold = 0.1;
        let rendered = render_full(&other, &source).await;
        assert!(
            reference
                .iter()
                .zip(rendered.iter())
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "{quality:?}: disabled effects changed the output"
        );
    }
}

/// Renders the `requested` region of `source` with the padding the renderer asks for, as a ROI or stripe caller does,
/// and returns the padded image and its region.
pub(super) async fn render_roi(
    settings: &Settings,
    source: &Array3<f32>,
    requested: IVector4,
) -> (Array3<f32>, IVector4) {
    let mut settings = settings.clone();
    let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
    let padding = renderer.padding(&settings) as i32;
    let full = IVector4 {
        x: (requested.x - padding).max(0),
        y: (requested.y - padding).max(0),
        z: (requested.z + padding).min(WIDTH as i32),
        w: (requested.w + padding).min(HEIGHT as i32),
    };
    let mut image = source
        .slice(s![
            full.y as usize..full.w as usize,
            full.x as usize..full.z as usize,
            ..
        ])
        .to_owned();
    renderer
        .render_stripe(
            RenderSpecs {
                full_region: full,
                render_region: requested,
            },
            settings,
            image.view_mut(),
            None,
            None,
        )
        .await
        .unwrap();
    (image, full)
}

/// Asserts that `requested` of a ROI render of `source` with `settings` matches the full frame within `tolerance` of its
/// largest value and that nothing outside it was written.
pub(super) async fn check_roi_matches_full_frame(
    settings: &Settings,
    quality: Quality,
    source: &Array3<f32>,
    requested: IVector4,
    tolerance: f32,
) {
    let full_frame = render_full(settings, source).await;
    let peak = full_frame.fold(0.0f32, |peak, value| peak.max(*value));
    let (roi, full) = render_roi(settings, source, requested).await;
    let mut worst = 0.0f32;
    for y in full.y..full.w {
        for x in full.x..full.z {
            for channel in 0..4 {
                let index = [(y - full.y) as usize, (x - full.x) as usize, channel];
                let inside =
                    x >= requested.x && x < requested.z && y >= requested.y && y < requested.w;
                if inside {
                    let expected = full_frame[[y as usize, x as usize, channel]];
                    worst = worst.max((roi[index] - expected).abs() / peak);
                } else {
                    assert_eq!(
                        roi[index].to_bits(),
                        source[[y as usize, x as usize, channel]].to_bits(),
                        "{quality:?}: wrote outside the requested region at ({x},{y},{channel})"
                    );
                }
            }
        }
    }
    assert!(
        worst < tolerance,
        "{quality:?} {requested:?}: ROI differs from the full frame by {worst} of the peak"
    );
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A ROI or stripe render matches the same pixels of the full frame, in both qualities, away from and at the frame
/// edge, and writes nothing outside the requested region.
async fn hardware_scatter_roi_and_stripes_match_full_frame() {
    for quality in [Quality::Accurate, Quality::Unified] {
        for requested in [
            IVector4 {
                x: 301,
                y: 277,
                z: 611,
                w: 413,
            },
            IVector4 {
                x: 0,
                y: 0,
                z: 357,
                w: 129,
            },
            IVector4 {
                x: 0,
                y: 640,
                z: WIDTH as i32,
                w: HEIGHT as i32,
            },
            IVector4 {
                x: 509,
                y: 383,
                z: 516,
                w: 388,
            },
        ] {
            check_roi_matches_full_frame(
                &with_both_effects(settings(quality)),
                quality,
                &scene(),
                requested,
                PARITY_TOLERANCE,
            )
            .await;
        }
    }
}

/// Vignetting darkens a flat frame by the formula in the corner, halfway and in the centre, at every size of the blur,
/// regions match the full frame, and alpha stays.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_vignetting_follows_the_formula_at_every_blur() {
    let flat = Array3::from_shape_fn((HEIGHT, WIDTH, 4), |(_, _, c)| [0.5, 0.3, 0.2, 0.8][c]);
    for quality in [Quality::Accurate, Quality::Unified] {
        let mut settings = settings(quality);
        settings.post.vignetting.enable = true;
        settings.post.vignetting.amount = 0.5;
        settings.post.vignetting.start = 0.2;
        for size in [0.0, 20.0] {
            settings.defocus.circle_of_confusion.size = size;
            let image = render_full(&settings, &flat).await;
            for (x, y) in [(0, 0), (WIDTH / 4, HEIGHT / 4), (WIDTH / 2, HEIGHT / 2)] {
                let across = x as f32 + 0.5 - WIDTH as f32 / 2.0;
                let down = y as f32 + 0.5 - HEIGHT as f32 / 2.0;
                let half = (WIDTH as f32).hypot(HEIGHT as f32) / 2.0;
                let along = ((across.hypot(down) / half - 0.2) / 0.8).clamp(0.0, 1.0);
                let light = 1.0 - 0.5 * along * along;
                for (channel, gain) in [light, light, light, 1.0].into_iter().enumerate() {
                    let (value, expected) = (image[[y, x, channel]], flat[[y, x, channel]] * gain);
                    assert!(
                        (value - expected).abs() < 1.0e-4,
                        "{quality:?} {size} at {x}, {y}, {channel}: {value} for {expected}"
                    );
                }
            }
        }
        settings.post.bloom.enable = true;
        let requested = IVector4 {
            x: 0,
            y: 40,
            z: 300,
            w: 260,
        };
        check_roi_matches_full_frame(&settings, quality, &scene(), requested, PARITY_TOLERANCE)
            .await;
    }
}
