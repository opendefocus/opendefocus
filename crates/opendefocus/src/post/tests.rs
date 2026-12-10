//! Tests for the halo planning and the soft threshold.
use super::*;

/// Frame width of the planning tests.
const WIDTH: u32 = 1920;

#[test]
/// The level weights add up to 1, so the halo kernel is normalised, at any size.
fn level_weights_sum_to_one() {
    for size in [0.0005, 0.001, 0.02, 0.05, 0.3, 0.5] {
        let pass = ScatterPass::new(Scatter::All, 0.2, size, WIDTH);
        let total: f32 = (1..=pass.levels).map(|level| pass.weight(level)).sum();
        assert!((total - 1.0).abs() < 1.0e-6, "size {size}: {total}");
    }
}

#[test]
/// A larger halo never has fewer levels or a smaller reach, and the coarsest weight changes continuously.
fn levels_and_reach_grow_with_size() {
    let mut previous = ScatterPass::new(Scatter::All, 0.2, 0.01, WIDTH);
    for step in 101..=5000 {
        let pass = ScatterPass::new(Scatter::All, 0.2, step as f32 * 0.0001, WIDTH);
        assert!(pass.levels >= previous.levels && pass.reach() >= previous.reach());
        if pass.levels == previous.levels {
            assert!(pass.top_share >= previous.top_share);
        } else {
            assert!(pass.top_share < 0.2 && previous.top_share > 0.8);
        }
        previous = pass;
    }
}

#[test]
/// The defaults give 6 and 7 levels at 1080p width.
fn default_sizes_map_to_levels() {
    assert_eq!(ScatterPass::new(Scatter::All, 0.2, 0.02, WIDTH).levels, 6);
    assert_eq!(ScatterPass::new(Scatter::All, 0.1, 0.05, WIDTH).levels, 7);
}

#[test]
/// A disabled effect plans nothing and asks for no padding; both enabled add their reaches.
fn disabled_effects_need_no_padding() {
    let mut settings = Settings::default();
    assert_eq!(scatter_passes(&settings).len(), 0);
    assert_eq!(extra_padding(&settings), 0);
    settings.post.diffusion.enable = true;
    let one = extra_padding(&settings);
    settings.post.bloom.enable = true;
    assert!(extra_padding(&settings) > one);
    assert_eq!(scatter_passes(&settings).len(), 2);
    settings.post.bloom.amount = 0.0;
    assert_eq!(scatter_passes(&settings).len(), 1);
}

#[test]
/// The overlay modes never scatter.
fn preview_modes_plan_nothing() {
    let mut settings = Settings::default();
    settings.post.diffusion.enable = true;
    settings
        .render
        .set_result_mode(crate::datamodel::render::ResultMode::FocalPlaneSetup);
    assert_eq!(scatter_passes(&settings).len(), 0);
}

#[test]
/// The soft threshold is 0 well below the threshold, continuous, monotone, never above 1, and a plain subtraction well
/// above it.
fn highlight_share_is_a_soft_threshold() {
    let threshold = 1.0;
    assert_eq!(highlight_share(0.4, threshold), 0.0);
    assert_eq!(highlight_share(0.0, threshold), 0.0);
    let mut previous = 0.0;
    for step in 0..=4000 {
        let luma = step as f32 * 0.005;
        let share = highlight_share(luma, threshold);
        assert!((0.0..=1.0).contains(&share));
        assert!(share >= previous - 1.0e-6, "luma {luma}");
        previous = share;
    }
    assert!((highlight_share(11.0, threshold) - 10.0 / 11.0).abs() < 1.0e-6);
    assert_eq!(highlight_share(5.0, 0.0), 1.0);
    assert!((luminance([1.0, 1.0, 1.0]) - 1.0).abs() < 1.0e-6);
}

/// Settings of a 1920x1080 frame with the lateral aberration on at `amount` and `gamma`.
fn lateral(amount: f32, gamma: f32) -> Settings {
    let mut settings = Settings::default();
    settings.render.resolution = crate::datamodel::UVector2 { x: 1920, y: 1080 };
    settings.render.center = crate::datamodel::Vector2 { x: 960.0, y: 540.0 };
    settings.post.lateral_chromatic_aberration.enable = true;
    settings.post.lateral_chromatic_aberration.amount = amount;
    settings.post.lateral_chromatic_aberration.gamma = gamma;
    settings
}

#[test]
/// The shift is 0 at the centre, half the corner separation at the corner, outward for a positive amount and inward
/// for a negative one.
fn lateral_shift_is_zero_at_the_centre_and_signed() {
    let positive = Aberration::new(&lateral(0.002, 1.0)).unwrap();
    let diagonal = 1920.0f32.hypot(1080.0);
    assert_eq!(positive.shift(0.0), 0.0);
    assert!((positive.shift(1.0) - 0.002 * diagonal * 0.5).abs() < 1.0e-4);
    assert!((positive.shift(0.5) - positive.shift(1.0) * 0.5).abs() < 1.0e-4);
    let negative = Aberration::new(&lateral(-0.002, 1.0)).unwrap();
    assert_eq!(negative.shift(1.0), -positive.shift(1.0));
}

#[test]
/// Gamma shapes the growth: below the corner a larger gamma shifts less, and the corner value does not change.
fn lateral_gamma_shapes_the_growth() {
    let linear = Aberration::new(&lateral(0.002, 1.0)).unwrap();
    let steep = Aberration::new(&lateral(0.002, 2.0)).unwrap();
    assert!((steep.shift(1.0) - linear.shift(1.0)).abs() < 1.0e-4);
    assert!((steep.shift(0.5) - linear.shift(1.0) * 0.25).abs() < 1.0e-4);
}

#[test]
/// The aberration plans only when enabled and non-zero, and its reach grows the padding by the corner shift plus the
/// cubic taps.
fn lateral_aberration_plans_and_pads() {
    assert!(Aberration::new(&Settings::default()).is_none());
    assert!(Aberration::new(&lateral(0.0, 1.0)).is_none());
    let settings = lateral(0.002, 1.0);
    let corner = (0.002 * 1920.0f32.hypot(1080.0) * 0.5).ceil() as u32;
    assert_eq!(extra_padding(&settings), corner + CUBIC_REACH);
    let mut with_halo = settings;
    with_halo.post.diffusion.enable = true;
    assert!(extra_padding(&with_halo) > corner + CUBIC_REACH);
}
