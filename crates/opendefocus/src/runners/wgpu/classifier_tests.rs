//! Tests for the tile classifier and native shader validation.
use ndarray::{Array2, Array3};

use crate::runners::adaptive::classifier_overlay;

use super::WgpuRunner;

#[test]
/// Verifies every native adaptive shader passes Naga validation.
fn native_adaptive_shaders_validate() {
    for (name, source) in [
        ("classifier", crate::kernel::ADAPTIVE_CLASSIFIER_WGSL),
        ("prepare", crate::kernel::ADAPTIVE_PREPARE_WGSL),
        ("pyramid", crate::kernel::ADAPTIVE_PYRAMID_WGSL),
        ("pass mark", crate::kernel::ADAPTIVE_PASS_MARK_WGSL),
        ("integral tree", crate::kernel::ADAPTIVE_INTEGRAL_TREE_WGSL),
        ("convolution", crate::kernel::ADAPTIVE_CONVOLUTION_WGSL),
        ("preview", crate::kernel::ADAPTIVE_PREVIEW_WGSL),
        ("post", crate::kernel::ADAPTIVE_POST_WGSL),
        ("water", crate::kernel::ADAPTIVE_WATER_WGSL),
        ("wet lens", crate::kernel::ADAPTIVE_WET_LENS_WGSL),
    ] {
        let module = wgpu::naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
        wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
        if name == "convolution" {
            for required in [
                "adaptive_stream_compact",
                "adaptive_far_occlusion",
                "measure_discs",
                "draw_discs",
            ] {
                assert!(
                    module
                        .entry_points
                        .iter()
                        .any(|entry| entry.name == required),
                    "{required}"
                );
            }
        }
    }
    assert_eq!(std::mem::size_of::<super::GatherParams>(), 64);
    assert_eq!(std::mem::size_of::<super::discs::Disc>(), 48);
    assert_eq!(std::mem::size_of::<super::discs::DiscParams>(), 32);
    assert_eq!(std::mem::size_of::<super::PreviewParams>(), 96);
    assert_eq!(std::mem::size_of::<super::PostParams>(), 80);
    assert_eq!(std::mem::size_of::<super::water::WaterParams>(), 112);
    assert_eq!(std::mem::size_of::<super::wet_lens::WetLensParams>(), 96);
    assert_eq!(std::mem::size_of::<crate::post::wet_lens::Light>(), 48);
    assert_eq!(std::mem::size_of::<crate::post::wet_lens::Blob>(), 32);
    assert_eq!(std::mem::size_of::<crate::post::wet_lens::Plane>(), 64);
    assert_eq!(std::mem::size_of::<crate::post::wet_lens::Smudge>(), 32);
    assert_eq!(std::mem::size_of::<super::integral_trees::TreeParams>(), 32);
    assert_eq!(
        std::mem::size_of::<crate::convolve_settings::ConvolveSettings>(),
        256
    );
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Hardware check that the classifier tracks offset tiles and blur reach, on both sides of the frame origin.
async fn hardware_classifier_tracks_offset_tiles_and_blur_reach() {
    let runner = WgpuRunner::new_adaptive()
        .await
        .expect("hardware GPU required");
    let mut rgba = Array3::from_elem((16, 32, 4), 0.1f32);
    rgba.slice_mut(ndarray::s![.., .., 3]).fill(1.0);
    rgba[[4, 25, 0]] = 8.0;
    rgba[[4, 25, 1]] = 8.0;
    rgba[[4, 25, 2]] = 8.0;
    let coc = Array2::from_shape_fn((16, 32), |(_, x)| {
        if x == 0 {
            4.0
        } else if x >= 17 {
            -8.0
        } else {
            0.0
        }
    });
    let features = runner
        .classify_tiles(&rgba, &coc, [15, 0], 8.0)
        .await
        .unwrap();
    assert_eq!(features.len(), 3);
    assert_eq!(features[0].values[0], 4.0);
    assert_eq!(features[2].values[1], -8.0);
    assert_eq!(features[2].values[8] as u32 & 4, 4);
    assert_eq!(features[0].values[9], 2.0);
    assert_eq!(features[0].values[10], 4.0);
    assert_eq!(features[1].values[9], 2.0);
    assert_eq!(features[2].values[9], 2.0);
    let negative = runner
        .classify_tiles(&rgba, &coc, [15 - 32, 0], 8.0)
        .await
        .unwrap();
    for (positive, negative) in features.iter().zip(&negative) {
        assert_eq!(positive.values, negative.values);
    }
    let overlay = classifier_overlay(&rgba, &features, [3, 1], [15, 0]);
    assert_eq!(overlay.dim(), (16, 64, 4));
    assert_eq!(overlay[[0, 32, 0]], 1.0);
    assert_eq!(overlay[[0, 33, 0]], 1.0);
}
