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
