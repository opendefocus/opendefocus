//! Native WGSL kernel sources and the CPU helpers that feed them: sample offsets, integral trees and aperture groups.
//! The shader sources are embedded at compile time and validated by `cargo xtask --compile --gpu`.
/// Sample offset tables for the adaptive gather patterns.
mod adaptive_gather_offsets;
/// Host-side builders for integral trees and aperture groups.
mod stages;

pub(crate) use adaptive_gather_offsets::{
    ACCURATE_DETAIL_OFFSET, ACCURATE_DETAIL_POINTS, ACCURATE_SMOOTH_OFFSET, ACCURATE_SMOOTH_POINTS,
    FAST_DETAIL_OFFSET, FAST_DETAIL_POINTS, FAST_SMOOTH_OFFSET, FAST_SMOOTH_POINTS,
    adaptive_gather_sample_offsets,
};

pub use stages::adaptive_aperture_groups::{
    APERTURE_GROUP_LEVELS, ApertureMip, build_aperture_groups,
};
pub use stages::adaptive_integral::{
    IntegralPixel, MAX_INTEGRAL_SIDE, build_integral_topology, build_integral_trees_packed,
    integral_node_count, integral_root_size,
};

/// WGSL source of the convolution (gather) kernel, embedded at compile time.
pub const ADAPTIVE_CONVOLUTION_WGSL: &str = include_str!("shaders/adaptive_convolution.wgsl");
/// WGSL source of the mip-pyramid reduction kernel, embedded at compile time.
pub const ADAPTIVE_PYRAMID_WGSL: &str = include_str!("shaders/adaptive_pyramid.wgsl");
/// WGSL source of the tile classifier kernel, embedded at compile time.
pub const ADAPTIVE_CLASSIFIER_WGSL: &str = include_str!("shaders/adaptive_classifier.wgsl");
/// WGSL source of the layer preparation kernel, embedded at compile time.
pub const ADAPTIVE_PREPARE_WGSL: &str = include_str!("shaders/adaptive_prepare.wgsl");
/// WGSL source of the layer summary kernel, embedded at compile time.
pub const ADAPTIVE_SUMMARY_WGSL: &str = include_str!("shaders/adaptive_summary.wgsl");
/// WGSL source of the count of finished passes, embedded at compile time.
pub const ADAPTIVE_PASS_MARK_WGSL: &str = include_str!("shaders/adaptive_pass_mark.wgsl");
/// WGSL source of the integral tree builder, embedded at compile time.
pub const ADAPTIVE_INTEGRAL_TREE_WGSL: &str = include_str!("shaders/adaptive_integral_tree.wgsl");
/// WGSL source of the focal and bokeh preview kernel, embedded at compile time.
pub const ADAPTIVE_PREVIEW_WGSL: &str = include_str!("shaders/adaptive_preview.wgsl");
/// WGSL source of the water drops, embedded at compile time.
pub const ADAPTIVE_WATER_WGSL: &str = include_str!("shaders/adaptive_water.wgsl");

/// WGSL source of the water on the front glass, embedded at compile time.
pub const ADAPTIVE_WET_LENS_WGSL: &str = include_str!("shaders/adaptive_wet_lens.wgsl");
/// WGSL source of the diffusion and bloom post pass, embedded at compile time.
pub const ADAPTIVE_POST_WGSL: &str = include_str!("shaders/adaptive_post.wgsl");

/// Returns the WGSL that a pipeline compiles: `embedded`, the source of `file` in `src/kernel/shaders`. With the
/// development-only `dev-shaders` feature the file is read from the source tree at run time instead, so a shader edit
/// needs no rebuild; a file that cannot be read falls back to `embedded`.
#[cfg_attr(
    not(feature = "dev-shaders"),
    allow(
        unused_variables,
        reason = "the file is only read with the dev-shaders feature"
    )
)]
pub(crate) fn wgsl(embedded: &'static str, file: &str) -> std::borrow::Cow<'static, str> {
    #[cfg(feature = "dev-shaders")]
    {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/kernel/shaders")
            .join(file);
        // An unreadable file keeps the embedded source, which the build validated.
        if let Ok(source) = std::fs::read_to_string(path) {
            return source.into();
        }
    }
    embedded.into()
}

/// Weight of a layer pixel's CoC where the gather mixes it with its neighbours, as `layer_light` in `adaptive_pyramid.wgsl`:
/// the light of the premultiplied `color`, and a floor that keeps black pixels in; nothing without `valid`ity.
#[cfg(test)]
pub(crate) fn layer_light(color: [f32; 3], valid: f32) -> f32 {
    if valid <= 0.0 {
        return 0.0;
    }
    (color[0] * 0.2126 + color[1] * 0.7152 + color[2] * 0.0722).max(0.0) + 1.0e-3 * valid
}

/// Weight of the `CoC` of a far pixel with the `light` of [`layer_light`], as `far_density` in the pyramid shader.
#[cfg(test)]
pub(crate) fn far_density(light: f32, coc: f32) -> f32 {
    // `DENSITY_COC_FLOOR` in the shader.
    light / coc.abs().max(12.0).powi(2)
}

/// Pack a prepared layer.
#[allow(
    clippy::inline_always,
    reason = "keeps the existing forced inlining of the packing path"
)]
#[inline(always)]
#[cfg(test)]
pub(crate) fn adaptive_pack_pixel(source: &[f32], index: usize) -> [[f32; 4]; 4] {
    let base = index * 12;
    let near_valid = source[base + 10];
    let far_valid = source[base + 11];
    // `NEAR_COC_WEIGHT_FLOOR` in the shader.
    let near_light = layer_light(
        [source[base], source[base + 1], source[base + 2]],
        near_valid,
    ) + 0.1 * near_valid;
    let far_light = far_density(
        layer_light(
            [source[base + 4], source[base + 5], source[base + 6]],
            far_valid,
        ),
        source[base + 9],
    );
    [
        [
            source[base],
            source[base + 1],
            source[base + 2],
            source[base + 3],
        ],
        [
            source[base + 4],
            source[base + 5],
            source[base + 6],
            source[base + 7],
        ],
        [
            source[base + 8] * near_valid,
            near_valid,
            source[base + 8] * near_light,
            near_light,
        ],
        [
            source[base + 9] * far_valid,
            far_valid,
            source[base + 9] * far_light,
            far_light,
        ],
    ]
}
