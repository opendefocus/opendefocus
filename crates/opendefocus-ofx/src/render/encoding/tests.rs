//! Tests of the curves against published values, and of the conversion of images with alpha.
use super::*;

/// Every encoding that changes values, with the encoded value of 18 % grey.
const CURVES: [(InputEncoding, f32); 7] = [
    (InputEncoding::DaVinciIntermediate, 0.336_043),
    (InputEncoding::LogC3, 0.391_007),
    (InputEncoding::LogC4, 0.278_396),
    (InputEncoding::SLog3, 420.0 / 1023.0),
    (InputEncoding::Log3G10, 0.333_333),
    (InputEncoding::Srgb, 0.461_356),
    (InputEncoding::Rec709, 0.489_437),
];

/// Every curve gives the published values: 18 % grey, black, and the further points of the specifications.
#[test]
fn curves_match_their_specifications() {
    let near = |encoding: InputEncoding, light: f32, expected: f32| {
        let encoded = encoding.encode(light);
        assert!(
            (encoded - expected).abs() < 2.0e-6,
            "{encoding:?} of {light}: {encoded} for {expected}"
        );
    };
    for (encoding, grey) in CURVES {
        near(encoding, 0.18, grey);
    }
    for (light, encoded) in [
        (-0.01, -0.104_443),
        (0.0, 0.0),
        (1.0, 0.513_837),
        (10.0, 0.756_599),
        (40.0, 0.903_125),
        (100.0, 1.0),
    ] {
        near(InputEncoding::DaVinciIntermediate, light, encoded);
    }
    near(InputEncoding::LogC3, 0.0, 0.092_809);
    near(InputEncoding::LogC4, 0.0, 95.0 / 1023.0);
    near(InputEncoding::SLog3, 0.0, 95.0 / 1023.0);
    near(InputEncoding::Log3G10, 0.0, 0.091_551_5);
    for (light, encoded) in [(-0.01, 0.0), (1.0, 0.493_449), (184.322, 1.0)] {
        near(InputEncoding::Log3G10, light, encoded);
    }
    // LogC3 at the joint of its two parts.
    near(InputEncoding::LogC3, 0.010_591, 0.149_658);
    // S-Log3 publishes 90 % white as a 10-bit code value.
    let white = InputEncoding::SLog3.encode(0.9) * 1023.0;
    assert_eq!(white.round().to_bits(), 598.0_f32.to_bits(), "{white}");
    let brightest = InputEncoding::LogC4.decode(1.0);
    assert!((brightest - 469.8).abs() < 0.01, "{brightest}");
}

/// Over the whole range, across the joints of the curves, decoding rises and encoding undoes it. Outside, it stays finite.
#[test]
fn encoding_undoes_decoding() {
    for (encoding, _) in CURVES {
        let mut before = f32::NEG_INFINITY;
        for step in -1000..=11_000 {
            let value = step as f32 / 10_000.0;
            let light = encoding.decode(value);
            assert!(light > before, "{encoding:?} falls at {value}");
            before = light;
            let back = encoding.encode(light);
            assert!(
                (back - value).abs() < 1.0e-5,
                "{encoding:?} of {value}: {back}"
            );
        }
        for value in [-100.0, -1.0, 2.0, 100.0, f32::MAX, f32::MIN] {
            let light = encoding.decode(value);
            assert!(light.is_finite(), "{encoding:?} of {value}: {light}");
            assert!(encoding.encode(light).is_finite(), "{encoding:?} {light}");
        }
    }
}

/// The curve applies to colours before their multiplication by alpha, and alpha stays.
#[test]
fn images_convert_unpremultiplied() {
    let encoding = InputEncoding::LogC3;
    let colour = [0.391_007, 0.7, 0.05];
    for alpha in [0.0, 0.02, 0.5, 1.0] {
        let pixel = |factor: f32| {
            let [r, g, b] = colour.map(|value| value * factor);
            Array3::from_shape_vec((1, 1, 4), vec![r, g, b, alpha]).unwrap()
        };
        let (plain, multiplied) = (pixel(1.0), pixel(alpha));
        let (mut from_plain, mut from_multiplied) = (plain, multiplied.clone());
        encoding.decode_image(&mut from_plain, true);
        encoding.decode_image(&mut from_multiplied, false);
        for channel in 0..3 {
            let expected = encoding.decode(colour[channel]) * alpha;
            for image in [&from_plain, &from_multiplied] {
                let value = image[[0, 0, channel]];
                assert!((value - expected).abs() < 1.0e-6, "{value} for {expected}");
            }
        }
        encoding.encode_image(&mut from_plain);
        for (value, expected) in from_plain.iter().zip(&multiplied) {
            assert!((value - expected).abs() < 1.0e-6, "{value} for {expected}");
        }
    }
}
