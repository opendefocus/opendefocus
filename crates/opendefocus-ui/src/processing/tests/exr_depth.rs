//! Tests for images that come with depth in the same EXR file.

use super::super::*;
use exr::prelude::{
    AnyChannel, AnyChannels, Blocks, Compression, Encoding, FlatSamples, Image, ImageAttributes,
    IntegerBounds, Layer, LayerAttributes, LineOrder, SmallVec, Text, Vec2, WritableImage, f16,
};

/// Size of the picture in the files, as width and height.
const SIZE: [usize; 2] = [70, 40];
/// Names of the channels of a picture.
const PICTURE: [&str; 4] = ["R", "G", "B", "A"];

/// One part of a file.
#[derive(Clone)]
struct Part {
    /// Names of the channels, in any order.
    channels: Vec<&'static str>,
    /// First stored pixel in the frame, and the stored width and height.
    window: ([i32; 2], [usize; 2]),
    /// View that the part belongs to.
    view: Option<&'static str>,
    /// How the pixels are stored.
    encoding: Encoding,
    /// Makes the samples from the values.
    samples: fn(Vec<f32>) -> FlatSamples,
}

impl Part {
    /// Returns a part with `channels` as floats that covers the frame.
    fn new(channels: &[&'static str]) -> Self {
        Self {
            channels: channels.to_vec(),
            window: ([0, 0], SIZE),
            view: None,
            encoding: Encoding::FAST_LOSSLESS,
            samples: FlatSamples::F32,
        }
    }
}

/// Returns the value of `channel` at a pixel of the frame, a whole number that a half float can hold.
fn value(channel: &str, x: i32, y: i32) -> f32 {
    let base = match channel {
        "Z" => 1000,
        "depth.Z" => 1500,
        _ => channel.len() as i32,
    };
    (base + x + 5 * y) as f32
}

/// Writes `parts` to a file, loads it as the image and returns the processor with what it says.
fn load_parts(name: &str, parts: &[Part]) -> Result<(Processor, ImageDepth)> {
    let layers: Vec<_> = parts
        .iter()
        .enumerate()
        .map(|(index, part)| {
            let ([left, top], [width, height]) = part.window;
            let channels: SmallVec<_> = part
                .channels
                .iter()
                .map(|channel| {
                    let values = (0..height as i32)
                        .flat_map(|y| (0..width as i32).map(move |x| (x, y)))
                        .map(|(x, y)| value(channel, left + x, top + y))
                        .collect();
                    AnyChannel::new(Text::from(*channel), (part.samples)(values))
                })
                .collect();
            let mut attributes = LayerAttributes::named(format!("part {index}").as_str())
                .with_position(Vec2(left, top));
            attributes.view_name = part.view.map(Text::from);
            Layer::new(
                Vec2(width, height),
                attributes,
                part.encoding,
                AnyChannels::sort(channels),
            )
        })
        .collect();
    let frame = IntegerBounds::from_dimensions(Vec2(SIZE[0], SIZE[1]));
    let path =
        std::env::temp_dir().join(format!("opendefocus-ui-{name}-{}.exr", std::process::id()));
    Image::from_layers(ImageAttributes::new(frame), layers)
        .write()
        .to_file(&path)?;
    let mut processor = Processor {
        depth: Some(Array2::from_elem((2, 2), 7.0)),
        ..Default::default()
    };
    let output =
        tokio::runtime::Runtime::new()?.block_on(processor.process(Job::Image(path.clone())));
    std::fs::remove_file(path)?;
    let Output::Image { depth, .. } = output? else {
        panic!("expected an image");
    };
    Ok((processor, depth))
}

/// Returns the values of `channel` in the frame, 0 outside `window`.
fn expected(channel: &str, ([left, top], [width, height]): ([i32; 2], [usize; 2])) -> Array2<f32> {
    Array2::from_shape_fn((SIZE[1], SIZE[0]), |(y, x)| {
        let (x, y) = (x as i32, y as i32);
        let stored =
            (left..left + width as i32).contains(&x) && (top..top + height as i32).contains(&y);
        if stored { value(channel, x, y) } else { 0.0 }
    })
}

/// Checks that depth in the same part or in one of its own is loaded unchanged, for every type of sample and for
/// scanlines and tiles.
#[test]
fn depth_in_the_file_of_the_image_is_loaded_unchanged() -> Result<()> {
    let picture = Part::new(&PICTURE);
    let with = |depth| Part::new(&["R", "G", "B", "A", depth]);
    let tiled = Encoding {
        compression: Compression::ZIP16,
        blocks: Blocks::Tiles(Vec2(16, 16)),
        line_order: LineOrder::Increasing,
    };
    let half = |values: Vec<f32>| FlatSamples::F16(values.into_iter().map(f16::from_f32).collect());
    let whole = |values: Vec<f32>| FlatSamples::U32(values.into_iter().map(|v| v as u32).collect());
    let cases = [
        ("same-part", "Z", vec![with("Z")]),
        ("named", "depth.Z", vec![with("depth.Z")]),
        (
            "half",
            "Z",
            vec![Part {
                samples: half,
                ..with("Z")
            }],
        ),
        (
            "tiles",
            "Z",
            vec![Part {
                encoding: tiled,
                ..with("Z")
            }],
        ),
        (
            "own-part",
            "Z",
            vec![
                picture.clone(),
                Part {
                    samples: whole,
                    ..Part::new(&["Z"])
                },
            ],
        ),
        ("before", "depth.Z", vec![Part::new(&["depth.Z"]), picture]),
        (
            "both",
            "Z",
            vec![Part::new(&["R", "G", "B", "Z", "depth.Z"])],
        ),
    ];
    for (name, channel, parts) in cases {
        let (processor, depth) = load_parts(name, &parts)?;
        assert_eq!(depth, ImageDepth::Loaded(channel.into()), "{name}");
        assert_eq!(
            processor.depth,
            Some(expected(channel, ([0, 0], SIZE))),
            "{name}"
        );
    }
    Ok(())
}

/// Checks that depth stays on its pixel when the file stores less or more than the frame, also when the picture and
/// the depth store different areas.
#[test]
fn depth_of_a_cropped_or_overscanned_file_stays_in_place() -> Result<()> {
    let windows = [
        ([9, 5], [30, 20]),
        ([-8, -6], [90, 60]),
        ([-8, 5], [30, 60]),
    ];
    for (index, window) in windows.into_iter().enumerate() {
        let name = format!("window-{index}");
        let part = Part {
            window,
            ..Part::new(&["R", "G", "B", "A", "Z"])
        };
        let (processor, _) = load_parts(&name, &[part])?;
        let picture = processor.image.unwrap();
        assert_eq!(
            picture.slice(s![.., .., 0]),
            expected("R", window),
            "{window:?}"
        );
        assert_eq!(processor.depth, Some(expected("Z", window)), "{window:?}");

        let depth = Part {
            window,
            ..Part::new(&["Z"])
        };
        let (processor, _) = load_parts(&name, &[Part::new(&PICTURE), depth])?;
        assert_eq!(processor.depth, Some(expected("Z", window)), "{window:?}");
    }
    Ok(())
}

/// Checks that a file without depth opens as before: without channels for it, with the axis of a position and with the
/// depth of the other eye.
#[test]
fn channels_that_are_no_depth_are_not_used() -> Result<()> {
    let eye = |channels: &[&'static str], view| Part {
        view: Some(view),
        ..Part::new(channels)
    };
    let cases = [
        ("plain", vec![Part::new(&PICTURE)]),
        ("position", vec![Part::new(&["R", "G", "B", "X", "Y", "Z"])]),
        (
            "position-part",
            vec![Part::new(&PICTURE), Part::new(&["X", "Y", "Z"])],
        ),
        (
            "other-eye",
            vec![eye(&PICTURE, "left"), eye(&["Z"], "right")],
        ),
    ];
    for (name, parts) in cases {
        let (processor, depth) = load_parts(name, &parts)?;
        assert_eq!(depth, ImageDepth::Absent, "{name}");
        assert!(
            processor.image.is_some() && processor.depth.is_none(),
            "{name}"
        );
    }
    Ok(())
}

/// Checks that an image whose depth is infinite somewhere still opens, without the depth and with the reason.
#[test]
fn an_image_with_infinite_depth_opens_without_it() -> Result<()> {
    let samples = |mut values: Vec<f32>| {
        values[3] = f32::INFINITY;
        FlatSamples::F32(values)
    };
    let depth = Part {
        samples,
        ..Part::new(&["Z"])
    };
    let (processor, depth) = load_parts("infinite", &[Part::new(&PICTURE), depth])?;
    assert_eq!(
        depth,
        ImageDepth::Unusable("Depth contains NaN or infinity".into())
    );
    assert!(processor.image.is_some() && processor.depth.is_none());
    Ok(())
}
