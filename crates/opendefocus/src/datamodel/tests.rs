//! Tests for settings conversion.
use super::*;
use crate::convolve_settings::AxialAberrationType;

#[test]
/// Verifies every axial aberration colour type survives conversion and unknown values fall back to red-blue.
fn settings_conversion_preserves_all_axial_aberration_enum_values() {
    let specs = render::RenderSpecs::from_rects(IVec4::ZERO, IVec4::ZERO);
    let mut settings = Settings::default();
    for (raw_value, expected) in [
        (0, AxialAberrationType::RedBlue),
        (1, AxialAberrationType::BlueYellow),
        (2, AxialAberrationType::GreenPurple),
        (3, AxialAberrationType::Custom),
    ] {
        settings.non_uniform.axial_aberration.color_type = raw_value;
        let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
        assert_eq!(
            convolve.get_axial_aberration_settings().color_type as u32,
            expected as u32
        );
    }

    settings.non_uniform.axial_aberration.color_type = 99;
    let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
    assert_eq!(
        convolve.get_axial_aberration_settings().color_type as u32,
        AxialAberrationType::RedBlue as u32
    );
}

/// The decoded axial aberration switch follows the axial setting, not barndoors.
#[test]
fn axial_aberration_enable_is_independent_of_barndoors() {
    let specs = render::RenderSpecs::from_rects(IVec4::ZERO, IVec4::ZERO);
    let mut settings = Settings::default();
    settings.non_uniform.axial_aberration.enable = true;
    settings.non_uniform.barndoors.enable = false;
    let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
    assert!(convolve.get_axial_aberration_settings().enable);

    settings.non_uniform.axial_aberration.enable = false;
    settings.non_uniform.barndoors.enable = true;
    let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
    assert!(!convolve.get_axial_aberration_settings().enable);
}

/// A negative barndoors amount is its magnitude with the inverse switch flipped.
#[test]
fn negative_barndoors_amount_flips_the_inverse_switch() {
    let specs = render::RenderSpecs::from_rects(IVec4::ZERO, IVec4::ZERO);
    let mut settings = Settings::default();
    settings.non_uniform.barndoors.enable = true;
    for inverse in [false, true] {
        settings.non_uniform.barndoors.inverse = inverse;
        settings.non_uniform.barndoors.amount = 0.7;
        let positive = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
        settings.non_uniform.barndoors.amount = -0.7;
        let negative = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
        assert_eq!(negative.barndoors_amount, 0.7);
        assert_eq!(
            negative.non_uniform_flags,
            positive.non_uniform_flags ^ NonUniformFlags::BARNDOORS_INVERSE.bits()
        );
    }
}

#[test]
/// Verifies vector conversions keep every component in order.
fn vector_types_convert_to_glam_components_in_order() {
    assert_eq!(
        IVector4 {
            x: 1,
            y: -2,
            z: 3,
            w: -4
        }
        .to_ivec4(),
        IVec4::new(1, -2, 3, -4)
    );
    assert_eq!(UVector2 { x: 7, y: 9 }.to_uvec2(), UVec2::new(7, 9));
    assert_eq!(Vector2 { x: 0.5, y: -1.5 }.to_vec2(), Vec2::new(0.5, -1.5));
}

#[test]
/// Verifies the filter box keeps the square for aspect one and trims the opposite axis for other aspects.
fn filter_box_is_trimmed_on_the_axis_that_matches_the_aspect() {
    let filter = render::Filter {
        resolution: 256,
        ..Default::default()
    };
    assert_eq!(filter.calculate_filter_box(1.0), [0, 0, 256, 256]);
    assert_eq!(filter.calculate_filter_box(0.5), [64, 0, 192, 256]);
    assert_eq!(filter.calculate_filter_box(0.0), [85, 0, 171, 256]);
    assert_eq!(filter.calculate_filter_box(2.0), [0, 85, 256, 171]);
}

#[test]
/// Verifies render regions and their resolutions use the (x0, y0, x1, y1) layout.
fn render_specs_report_region_resolutions() {
    let specs =
        render::RenderSpecs::from_rects(IVec4::new(0, 0, 1920, 1080), IVec4::new(10, 20, 110, 220));
    assert_eq!(specs.full_region.to_ivec4(), IVec4::new(0, 0, 1920, 1080));
    assert_eq!(specs.get_resolution(), UVec2::new(1920, 1080));
    assert_eq!(specs.get_render_resolution(), UVec2::new(100, 200));
}

#[test]
/// Verifies scaling floors the origin, ceils the far edge, and rounds negative origins outward.
fn render_specs_scale_rounds_origins_down_and_far_edges_up() {
    let specs = render::RenderSpecs::from_rects(IVec4::new(-3, -3, 10, 10), IVec4::new(1, 1, 9, 9));
    let scaled = specs.scale(0.5);
    assert_eq!(scaled.full_region.to_ivec4(), IVec4::new(-2, -2, 5, 5));
    assert_eq!(scaled.render_region.to_ivec4(), IVec4::new(0, 0, 5, 5));
    assert_eq!(specs.scale(1.0), specs);
}

#[test]
/// Verifies the effective defocus size multiplies CoC size, pixel aspect and proxy scale, clamping the multiplier at zero.
fn defocus_size_multiplies_coc_aspect_multiplier_and_proxy() {
    let mut settings = defocus::Settings::default();
    assert!((settings.get_size() - 5.0).abs() < f32::EPSILON);
    settings.circle_of_confusion.pixel_aspect = 2.0;
    settings.size_multiplier = 3.0;
    settings.proxy_scale = Some(0.5);
    assert!((settings.get_size() - 15.0).abs() < f32::EPSILON);
    settings.size_multiplier = -2.0;
    assert!(settings.get_size().abs() < f32::EPSILON);
}

#[test]
/// Verifies the raw maximum comes from the camera when camera data is present and from the CoC otherwise.
fn raw_max_size_prefers_camera_maximum_when_camera_is_set() {
    let mut settings = defocus::Settings::default();
    settings.circle_of_confusion.max_size = 12.0;
    settings.camera_max_size = 33.0;
    assert!((settings.get_raw_max_size() - 12.0).abs() < f32::EPSILON);

    settings.circle_of_confusion.camera_data = Some(circle_of_confusion::CameraData::default());
    assert!((settings.get_raw_max_size() - 33.0).abs() < f32::EPSILON);
}

#[test]
/// Verifies the maximum size scales the raw maximum and that 2D and depth modes pick different radii.
fn max_size_and_current_max_size_follow_the_mode() {
    let mut settings = defocus::Settings::default();
    settings.circle_of_confusion.max_size = 10.0;
    settings.circle_of_confusion.pixel_aspect = 2.0;
    settings.size_multiplier = 1.5;
    settings.proxy_scale = Some(0.5);
    assert!((settings.get_max_size() - 15.0).abs() < f32::EPSILON);

    settings.size_multiplier = -1.0;
    assert!(settings.get_max_size().abs() < f32::EPSILON);

    settings.size_multiplier = 1.0;
    settings.proxy_scale = None;
    settings.circle_of_confusion.pixel_aspect = 1.0;
    settings.set_defocus_mode(defocus::DefocusMode::Twod);
    assert!((settings.get_current_max_size() - 5.0).abs() < f32::EPSILON);
    settings.set_defocus_mode(defocus::DefocusMode::Depth);
    assert!((settings.get_current_max_size() - 10.0).abs() < f32::EPSILON);
}

#[test]
/// Verifies padding rounds the current maximum radius up to whole pixels.
fn padding_rounds_the_current_radius_up() {
    let mut settings = defocus::Settings::default();
    settings.set_defocus_mode(defocus::DefocusMode::Depth);
    settings.circle_of_confusion.max_size = 10.2;
    assert_eq!(settings.get_padding(), 11);
    settings.set_defocus_mode(defocus::DefocusMode::Twod);
    settings.circle_of_confusion.size = 4.01;
    assert_eq!(settings.get_padding(), 5);
}

#[test]
/// Verifies sample counts for each quality are clamped to their bounds.
fn sample_counts_follow_quality_and_clamp() {
    let mut settings = render::Settings {
        gui: true,
        quality: render::Quality::Unified as i32,
        ..Default::default()
    };
    assert_eq!(get_samples(&settings, 10), 8);
    assert_eq!(get_samples(&settings, 100), 10);
    assert_eq!(get_samples(&settings, 1000), 20);

    settings.quality = render::Quality::Accurate as i32;
    assert_eq!(get_samples(&settings, 10), 30);
    assert_eq!(get_samples(&settings, 100), 50);
    assert_eq!(get_samples(&settings, 1000), 100);
}

#[test]
/// Verifies the farm quality is used when the GUI flag is off.
fn samples_use_farm_quality_when_not_in_gui() {
    let settings = render::Settings {
        gui: false,
        quality: render::Quality::Unified as i32,
        farm_quality: render::Quality::Accurate as i32,
        ..Default::default()
    };
    assert_eq!(get_samples(&settings, 100), 50);
}

#[test]
/// Verifies the default 2D settings produce the expected global flags, sample count, and ring spacing.
fn default_2d_conversion_sets_expected_flags_and_ring_distance() {
    let settings = Settings::default();
    let specs = render::RenderSpecs::from_rects(IVec4::ZERO, IVec4::ZERO);
    let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::new(256, 128), 4);
    assert_eq!(convolve.flags, 0b1_0011);
    assert_eq!(convolve.non_uniform_flags, 0);
    assert_eq!(convolve.samples, 8);
    assert!((convolve.max_size - 5.0).abs() < f32::EPSILON);
    assert!((convolve.size - 5.0).abs() < f32::EPSILON);
    assert!((convolve.ring_distance - 5.0 / 8.0).abs() < f32::EPSILON);
    assert!((convolve.filter_aspect_ratio - 2.0).abs() < f32::EPSILON);
    assert!((convolve.filter_aspect_ratio_normalizer - 0.5).abs() < f32::EPSILON);
    assert_eq!(convolve.image_elements, 4);
    assert!((convolve.full_size_scale - 1.0).abs() < f32::EPSILON);
}

#[test]
/// Verifies depth mode uses the raw maximum radius and the pixel aspect scales only the normalizer and size.
fn depth_conversion_uses_raw_max_and_pixel_aspect_normaliser() {
    let mut settings = Settings::default();
    settings
        .defocus
        .set_defocus_mode(defocus::DefocusMode::Depth);
    settings.defocus.circle_of_confusion.pixel_aspect = 2.0;
    let specs = render::RenderSpecs::from_rects(IVec4::ZERO, IVec4::ZERO);
    let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
    assert!((convolve.max_size - 10.0).abs() < f32::EPSILON);
    assert!((convolve.size - 10.0).abs() < f32::EPSILON);
    assert!((convolve.pixel_aspect_normalizer - 0.5).abs() < f32::EPSILON);
    assert_eq!(convolve.flags & 1, 0, "IS_2D must be clear in depth mode");
}

#[test]
/// Verifies each global flag is set only by its own setting.
fn global_flags_follow_their_settings() {
    let specs = render::RenderSpecs::from_rects(IVec4::ZERO, IVec4::ZERO);
    let mut settings = Settings::default();
    settings
        .defocus
        .set_defocus_mode(defocus::DefocusMode::Depth);
    settings.render.filter.mode = render::FilterMode::Image as i32;
    settings.non_uniform.inverse_foreground = false;
    settings.render.inverse_y = true;
    settings.non_uniform.axial_aberration.enable = true;
    let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
    assert_eq!(convolve.flags, 0x20 | 0x40);
}

#[test]
/// Verifies a non-uniform effect sets `USE_NON_UNIFORM` and its own bits, and sub-options need their effect enabled.
fn non_uniform_flags_require_their_effect_to_be_enabled() {
    let specs = render::RenderSpecs::from_rects(IVec4::ZERO, IVec4::ZERO);
    let mut settings = Settings::default();
    settings.non_uniform.inverse_foreground = false;
    settings.non_uniform.catseye.inverse = true;
    let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
    assert_eq!(convolve.non_uniform_flags, 0);
    assert_eq!(convolve.flags & 0x08, 0);

    settings.non_uniform.catseye.enable = true;
    settings.non_uniform.catseye.inverse_foreground = true;
    settings.non_uniform.catseye.relative_to_screen = false;
    let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
    assert_eq!(convolve.non_uniform_flags, 0b0111);
    assert_eq!(convolve.flags & 0x08, 0x08);

    settings.non_uniform.catseye.enable = false;
    settings.non_uniform.astigmatism.enable = true;
    let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
    assert_eq!(convolve.non_uniform_flags, 0b1_0000);

    settings.non_uniform.astigmatism.enable = false;
    settings.non_uniform.barndoors.enable = true;
    settings.non_uniform.barndoors.inverse = true;
    let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
    assert_eq!(convolve.non_uniform_flags, 0b1110_0000);
}

#[test]
/// Verifies coma sets its bit only when it is enabled with an amount, and that the amount is clamped to its range.
fn coma_sets_its_flag_and_amount() {
    let specs = render::RenderSpecs::from_rects(IVec4::ZERO, IVec4::ZERO);
    let mut settings = Settings::default();
    settings.non_uniform.inverse_foreground = false;
    for (enable, amount, flag, clamped) in [
        (false, 0.8, NonUniformFlags::empty(), 0.8),
        (true, 0.8, NonUniformFlags::COMA_ENABLED, 0.8),
        (true, -3.0, NonUniformFlags::COMA_ENABLED, -1.0),
        (true, 0.0, NonUniformFlags::empty(), 0.0),
    ] {
        settings.non_uniform.coma.enable = enable;
        settings.non_uniform.coma.amount = amount;
        let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
        assert_eq!(convolve.non_uniform_flags, flag.bits());
        assert_eq!(convolve.flags & 0x08 != 0, !flag.is_empty());
        assert!((convolve.coma_amount - clamped).abs() < f32::EPSILON);
    }
}

#[test]
/// Verifies spherical aberration sets `USE_NON_UNIFORM` and its own bit only when it is enabled with an amount, and
/// that the amount reaches the uniform clamped to its range.
fn spherical_aberration_sets_its_flag_and_amount() {
    let specs = render::RenderSpecs::from_rects(IVec4::ZERO, IVec4::ZERO);
    let mut settings = Settings::default();
    settings.non_uniform.inverse_foreground = false;
    settings.non_uniform.spherical_aberration.amount = 0.8;
    let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
    assert_eq!(convolve.non_uniform_flags, 0);
    assert_eq!(convolve.flags & 0x08, 0);

    settings.non_uniform.spherical_aberration.enable = true;
    let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
    assert_eq!(
        convolve.non_uniform_flags,
        NonUniformFlags::SPHERICAL_ENABLED.bits()
    );
    assert_eq!(convolve.flags & 0x08, 0x08);
    assert!((convolve.spherical_amount - 0.8).abs() < f32::EPSILON);

    settings.non_uniform.spherical_aberration.amount = -3.0;
    let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
    assert!((convolve.spherical_amount + 1.0).abs() < f32::EPSILON);

    settings.non_uniform.spherical_aberration.amount = 0.0;
    let convolve = settings_to_convolve_settings(&settings, &specs, UVec2::ONE, 0);
    assert_eq!(convolve.non_uniform_flags, 0);
    assert_eq!(convolve.flags & 0x08, 0);
}

#[test]
/// Verifies shimmer sets its bit only when it is enabled with an amount, that its amount and rainbow are clamped, and that
/// its pattern spans a share of the frame width at every proxy size, turned by its angle.
fn shimmer_sets_its_flag_amount_and_axis() {
    let specs = render::RenderSpecs::from_rects(IVec4::ZERO, IVec4::ZERO);
    let convert =
        |settings: &Settings| settings_to_convolve_settings(settings, &specs, UVec2::ONE, 0);
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 { x: 2000, y: 1000 };
    settings.non_uniform.shimmer.amount = 3.0;
    settings.non_uniform.shimmer.rainbow = 2.0;
    assert_eq!(convert(&settings).non_uniform_flags, 0);
    settings.non_uniform.shimmer.enable = true;
    settings.non_uniform.shimmer.seed = 9;
    settings.non_uniform.shimmer.scale = 0.5;
    settings.non_uniform.shimmer.angle = 0.0;
    let convolve = convert(&settings);
    assert_eq!(
        convolve.non_uniform_flags,
        NonUniformFlags::SHIMMER_ENABLED.bits()
    );
    assert_eq!((convolve.shimmer_amount, convolve.shimmer_seed), (1.0, 9));
    assert_eq!(convolve.shimmer_rainbow, 1.0);
    assert!((convolve.shimmer_axis - Vec2::new(1.024, 0.0)).length() < 1.0e-5);
    settings.render.resolution.x = 1000;
    settings.defocus.circle_of_confusion.pixel_aspect = 2.0;
    settings.non_uniform.shimmer.angle = 90.0;
    let axis = convert(&settings).shimmer_axis;
    assert!((axis - Vec2::new(0.0, -1.024)).length() < 1.0e-5, "{axis}");
    settings.non_uniform.shimmer.amount = 0.0;
    assert_eq!(convert(&settings).non_uniform_flags, 0);
}

#[test]
/// Verifies lens dirt sets its bit only when it is enabled with an amount, and that its amount is clamped.
fn lens_dirt_sets_its_flag_and_amount() {
    let specs = render::RenderSpecs::from_rects(IVec4::ZERO, IVec4::ZERO);
    let convert =
        |settings: &Settings| settings_to_convolve_settings(settings, &specs, UVec2::ONE, 0);
    let mut settings = Settings::default();
    assert_eq!(convert(&settings).non_uniform_flags, 0);
    settings.non_uniform.lens_dirt.enable = true;
    settings.non_uniform.lens_dirt.amount = 3.0;
    settings.non_uniform.lens_dirt.size = 0.7;
    settings.non_uniform.lens_dirt.shift = -0.4;
    let convolve = convert(&settings);
    assert_eq!(
        convolve.non_uniform_flags,
        NonUniformFlags::DIRT_ENABLED.bits()
    );
    let dirt = [
        convolve.dirt_amount,
        convolve.dirt_size,
        convolve.dirt_shift,
    ];
    assert_eq!(dirt, [1.0, 0.7, -0.4]);
    settings.non_uniform.lens_dirt.amount = 0.0;
    assert_eq!(convert(&settings).non_uniform_flags, 0);
}

#[test]
/// Verifies catseye and barndoors are mirrored in front of focus only while both the switch of the effect and the one
/// of all effects ask for it.
fn effects_are_mirrored_in_front_of_focus_when_both_switches_are_on() {
    for (all, own, keeps_side) in [
        (true, true, 0),
        (false, true, 0b1000_0100),
        (true, false, 0b1000_0100),
    ] {
        let mut settings = non_uniform::Settings {
            inverse_foreground: all,
            ..Default::default()
        };
        settings.catseye.enable = true;
        settings.catseye.relative_to_screen = false;
        settings.catseye.inverse_foreground = own;
        settings.barndoors.enable = true;
        settings.barndoors.inverse_foreground = own;
        let flags = non_uniform_to_flags(&settings).bits();
        assert_eq!(flags, 0b10_0001 | keeps_side, "{all} {own}");
    }
}

#[test]
/// Verifies the catseye screen-relative option sets its own bit and the one of the powers alongside the enable bit.
fn catseye_screen_relative_sets_its_flag() {
    let mut settings = non_uniform::Settings::default();
    settings.catseye.enable = true;
    settings.catseye.inverse = false;
    settings.catseye.relative_to_screen = true;
    assert_eq!(non_uniform_to_flags(&settings).bits(), 0x4009);
}

#[test]
/// Verifies a Gamma other than one turns the powers on, only for an effect that is on.
fn gamma_turns_the_powers_on() {
    let mut settings = non_uniform::Settings::default();
    settings.catseye.gamma = 2.0;
    settings.astigmatism.enable = true;
    let powers = |settings: &_| non_uniform_to_flags(settings).contains(NonUniformFlags::POWERS);
    assert!(!powers(&settings));
    settings.astigmatism.gamma = 0.5;
    assert!(powers(&settings));
    settings.astigmatism.gamma = 1.0;
    settings.catseye.enable = true;
    assert!(powers(&settings));
}
