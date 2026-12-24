//! Hardware tests of several picture layers: one layer, sharp layers, the cut that a layer makes in the lights behind
//! it, coverage that adds up, regions, blocks and streamed chunks, empty layers and the limits of the input.
use ndarray::{Array2, Array3, Axis, s};

use crate::{
    Error, Layer, MAX_LAYERS, OpenDefocusRenderer,
    datamodel::{
        IVector4, Settings, UVector2, Vector2,
        defocus::DefocusMode,
        render::{Quality, RenderSpecs},
    },
};

/// Frame side in pixels.
const SIDE: usize = 256;
/// Column and row of the light.
const LIGHT: usize = 128;
/// CoC of the light, which lies behind focus.
const BACK: f32 = -40.0;
/// Peak value of the light.
const PEAK: f32 = 5000.0;
/// Both qualities.
const QUALITIES: [Quality; 2] = [Quality::Accurate, Quality::Unified];

/// Settings at `quality` that read the CoC from the depth maps.
fn settings(quality: Quality) -> Settings {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: SIDE as u32,
        y: SIDE as u32,
    };
    settings.render.center = Vector2 {
        x: SIDE as f32 / 2.0,
        y: SIDE as f32 / 2.0,
    };
    settings.render.gui = false;
    settings.render.set_farm_quality(quality);
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = -BACK;
    settings
}

/// Returns the whole frame as a region.
fn whole() -> IVector4 {
    IVector4 {
        x: 0,
        y: 0,
        z: SIDE as i32,
        w: SIDE as i32,
    }
}

/// Renders `region` of `layers`, from back to front.
async fn render(
    mut settings: Settings,
    layers: Vec<Layer>,
    region: IVector4,
) -> Result<Array3<f32>, Error> {
    let renderer = OpenDefocusRenderer::new(&mut settings).await?;
    let specs = RenderSpecs {
        full_region: whole(),
        render_region: region,
    };
    renderer.render_layers(specs, settings, layers, None).await
}

/// Returns a layer of CoC `coc` whose premultiplied pixels `at` gives for (x, y).
fn layer(coc: f32, at: impl Fn(usize, usize) -> [f32; 4]) -> Layer {
    Layer {
        image: Array3::from_shape_fn((SIDE, SIDE, 4), |(y, x, channel)| at(x, y)[channel]),
        depth: Some(Array2::from_elem((SIDE, SIDE), coc)),
    }
}

/// An opaque black layer with one light behind focus.
fn light() -> Layer {
    light_at(BACK)
}

/// An opaque black layer of CoC `coc` with one light.
fn light_at(coc: f32) -> Layer {
    layer(coc, |x, y| {
        let value = if (LIGHT..LIGHT + 2).contains(&x) && (LIGHT..LIGHT + 2).contains(&y) {
            PEAK
        } else {
            0.0
        };
        [value, value, value, 1.0]
    })
}

/// A black layer of CoC `coc` that covers the columns for which `covers` holds.
fn mask(coc: f32, covers: impl Fn(usize) -> bool) -> Layer {
    layer(coc, |x, _| [0.0, 0.0, 0.0, f32::from(u8::from(covers(x)))])
}

/// Soft colours with coverage between a third and one, a few lights, and a CoC that runs through focus.
fn textured(phase: f32) -> Layer {
    let mut layer = layer(0.0, |x, y| {
        let (x, y) = (x as f32, y as f32);
        let alpha = 0.66 + 0.34 * (0.05 * x + phase).sin() * (0.04 * y).cos();
        let glow = if (x as usize * 7 + y as usize * 13).is_multiple_of(1999) {
            40.0
        } else {
            0.4
        };
        [
            alpha * glow,
            alpha * 0.5,
            alpha * (0.3 + 0.2 * (0.1 * y).sin()),
            alpha,
        ]
    });
    layer.depth = Some(Array2::from_shape_fn((SIDE, SIDE), |(y, _)| {
        30.0 * (y as f32 / SIDE as f32 - 0.5) + 8.0 * phase
    }));
    layer
}

/// Returns the largest difference between two pictures.
fn difference(one: &Array3<f32>, other: &Array3<f32>) -> f32 {
    one.iter().zip(other).fold(0.0, |largest, (one, other)| {
        largest.max((one - other).abs())
    })
}

/// One layer is an ordinary render, and layers that show nothing change nothing.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_one_layer_is_the_ordinary_render() {
    for quality in QUALITIES {
        let Layer { image, depth } = textured(0.0);
        let mut expected = image;
        let mut plain = settings(quality);
        let renderer = OpenDefocusRenderer::new(&mut plain).await.unwrap();
        renderer
            .render(plain, expected.view_mut(), depth, None)
            .await
            .unwrap();
        let single = render(settings(quality), vec![textured(0.0)], whole())
            .await
            .unwrap();
        assert_eq!(single, expected, "{quality:?}");
        let empty = || mask(20.0, |_| false);
        let layers = vec![empty(), textured(0.0), empty()];
        let among_empty = render(settings(quality), layers, whole()).await.unwrap();
        assert_eq!(among_empty, expected, "{quality:?}, empty layers");
    }
}

/// A layer with content in one corner renders there only, and gives the picture of a render of the whole layer.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_the_empty_part_of_a_layer_is_skipped() {
    /// Side of the content in pixels.
    const CONTENT: usize = 50;
    for quality in QUALITIES {
        let mut settings = settings(quality);
        settings.defocus.circle_of_confusion.max_size = 20.0;
        let mut corner = textured(1.0);
        corner.image.slice_mut(s![CONTENT.., .., ..]).fill(0.0);
        corner.image.slice_mut(s![.., CONTENT.., ..]).fill(0.0);
        let mut spread = corner.clone();
        // Far too dark to see, but it has the whole layer rendered.
        spread.image[[SIDE - 1, SIDE - 1, 0]] = f32::MIN_POSITIVE;
        let layers = [corner, spread].map(|front| vec![textured(0.0), front]);
        let [skipped, all] = layers.map(|layers| render(settings.clone(), layers, whole()));
        let off = difference(&skipped.await.unwrap(), &all.await.unwrap());
        assert!(off < 1.0e-4, "{quality:?}: {off}");
    }
}

/// Layers in focus are composited as they are.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_sharp_layers_are_the_over_of_the_layers() {
    for quality in QUALITIES {
        let mut layers = vec![textured(0.0), textured(1.0), textured(2.0)];
        let mut expected = Array3::<f32>::zeros((SIDE, SIDE, 4));
        for layer in &mut layers {
            layer.depth = Some(Array2::zeros((SIDE, SIDE)));
            for (back, front) in expected
                .lanes_mut(Axis(2))
                .into_iter()
                .zip(layer.image.lanes(Axis(2)))
            {
                for (back, front_value) in back.into_iter().zip(front) {
                    *back = front_value + (1.0 - front[3]) * *back;
                }
            }
        }
        let picture = render(settings(quality), layers, whole()).await.unwrap();
        let off = difference(&picture, &expected);
        assert!(off < 1.0e-4, "{quality:?}: {off}");
    }
}

/// An edge in front of a light cuts its disc where the rays pass that edge, on either side of focus, and what is left
/// keeps its brightness. Two edges leave the slit between them.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_layers_cut_the_lights_behind_them() {
    /// First covered column of the right edge and last one of the left edge.
    const EDGES: [usize; 2] = [138, 120];
    for quality in QUALITIES {
        let open = render(settings(quality), vec![light()], whole())
            .await
            .unwrap();
        // The left edge lies behind focus and, as the order says, behind the right one.
        for (front, behind) in [(20.0, -10.0), (8.0, -4.0), (-8.0, -16.0), (-20.0, -28.0)] {
            let right = || mask(front, |x| x >= EDGES[0]);
            let left = mask(behind, |x| x <= EDGES[1]);
            let layers = vec![light(), right()];
            let one = render(settings(quality), layers, whole()).await.unwrap();
            let layers = vec![light(), left, right()];
            let two = render(settings(quality), layers, whole()).await.unwrap();
            // How far inside each edge a ray crosses its layer.
            let in_right = |x: f32| crossing(x, BACK, front) - (EDGES[0] as f32 - 0.5);
            let in_left = |x: f32| EDGES[1] as f32 + 0.5 - crossing(x, BACK, behind);
            let context = format!("{quality:?}, front {front}");
            assert_cut(&one, &open, in_right, &context);
            assert_cut(&two, &open, |x| in_right(x).max(in_left(x)), &context);
        }
    }
}

/// Returns the column where the ray from the light, on a layer of CoC `source`, to the pixel at column `x` crosses a
/// layer of CoC `coc`: at its share of the CoC.
fn crossing(x: f32, source: f32, coc: f32) -> f32 {
    x + (LIGHT as f32 + 0.5 - x) * coc / source
}

/// Asserts that the disc of the light in `picture` is gone where `inside` is positive and as in `open` where it is not,
/// away from the edge itself.
fn assert_cut(
    picture: &Array3<f32>,
    open: &Array3<f32>,
    inside: impl Fn(f32) -> f32,
    context: &str,
) {
    let columns = (LIGHT - 34..LIGHT + 34).step_by(2);
    for x in columns.filter(|x| inside(*x as f32).abs() >= 1.5) {
        let share = picture[[LIGHT, x, 0]] / open[[LIGHT, x, 0]];
        let expected = f32::from(u8::from(inside(x as f32) <= 0.0));
        assert!(
            (share - expected).abs() < 0.03,
            "{context}, column {x}: {share}, not {expected}"
        );
    }
}

/// A light in front of focus is cut by the layers in front of it as well, and keeps its brightness where it shows.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_layers_cut_the_lights_in_front_of_focus() {
    /// First covered column.
    const EDGE: usize = 138;
    let source = -BACK;
    for quality in QUALITIES {
        let open = render(settings(quality), vec![light_at(source)], whole())
            .await
            .unwrap();
        for front in [28.0, 14.0, -12.0] {
            let layers = vec![light_at(source), mask(front, |x| x >= EDGE)];
            let picture = render(settings(quality), layers, whole()).await.unwrap();
            let inside = |x: f32| crossing(x, source, front) - (EDGE as f32 - 0.5);
            assert_cut(&picture, &open, inside, &format!("{quality:?}, {front}"));
        }
    }
}

/// White layers of any coverage over a white one stay white: every layer dims those behind it by what it covers.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_coverage_adds_up() {
    let white = |coc: f32, phase: f32| {
        layer(coc, move |x, y| {
            let alpha = 0.5 + 0.5 * (0.09 * x as f32 + phase).sin() * (0.07 * y as f32).cos();
            [alpha; 4]
        })
    };
    for quality in QUALITIES {
        for astigmatism in [false, true] {
            let mut settings = settings(quality);
            settings.non_uniform.astigmatism.enable = astigmatism;
            let layers = vec![
                layer(BACK, |_, _| [1.0; 4]),
                white(-15.0, 0.0),
                white(12.0, 2.0),
                white(25.0, 1.0),
            ];
            let picture = render(settings, layers, whole()).await.unwrap();
            let off = difference(&picture, &Array3::ones((SIDE, SIDE, 4)));
            assert!(
                off < 2.0e-3,
                "{quality:?}, astigmatism {astigmatism}: {off}"
            );
        }
    }
}

/// A region, and stripes that hold only their own context, match the whole frame, with effects on the whole picture.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_regions_match_the_whole_frame() {
    for quality in QUALITIES {
        let mut settings = settings(quality);
        settings.non_uniform.catseye.enable = true;
        settings.post.vignetting.enable = true;
        settings.post.bloom.enable = true;
        let layers = || vec![textured(0.0), textured(1.0)];
        let full = render(settings.clone(), layers(), whole()).await.unwrap();
        let region = IVector4 {
            x: 70,
            y: 90,
            z: 201,
            w: 173,
        };
        let part = render(settings, layers(), region).await.unwrap();
        let window = s![90..173, 70..201, ..];
        let off = difference(
            &part.slice(window).to_owned(),
            &full.slice(window).to_owned(),
        );
        assert!(off < 2.0e-3, "{quality:?}: {off}");
    }
}

/// Blocks and streamed source chunks match a render in one piece.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_split_renders_match_the_whole() {
    /// Largest radius, small enough for several blocks in the frame.
    const RADIUS: f32 = 12.0;
    /// Source pixels per operation: several blocks for a plain disc, and none with the context of astigmatism, whose
    /// sources are streamed instead.
    const PIXEL_LIMIT: usize = 20_000;
    for (astigmatism, [x, y, z, w]) in [(false, [72, 104, 184, 152]), (true, [160, 160, 184, 176])]
    {
        let mut settings = settings(Quality::Accurate);
        settings.defocus.circle_of_confusion.max_size = RADIUS;
        settings.non_uniform.astigmatism.enable = astigmatism;
        settings.non_uniform.astigmatism.amount = 1.0;
        let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
        let specs = RenderSpecs {
            full_region: whole(),
            render_region: IVector4 { x, y, z, w },
        };
        let mut pictures = Vec::new();
        for limit in [usize::MAX, PIXEL_LIMIT] {
            let mut image = Array3::zeros((SIDE, SIDE, 4));
            let scene = super::Scene {
                depth: None,
                layers: vec![textured(0.0), textured(1.0), textured(2.0)],
            };
            super::render_scene(
                &renderer.runner,
                &specs,
                &settings,
                image.view_mut(),
                scene,
                None,
                limit,
            )
            .await
            .unwrap();
            pictures.push(image);
        }
        let off = difference(&pictures[0], &pictures[1]);
        assert!(off < 2.0e-3, "astigmatism {astigmatism}: {off}");
    }
}

/// Without layers, with too many, or with layers of different sizes there is no picture.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_malformed_layers_are_errors() {
    let small = Layer {
        image: Array3::zeros((8, 8, 4)),
        depth: None,
    };
    let too_many = vec![light(); MAX_LAYERS + 1];
    for layers in [Vec::new(), too_many, vec![light(), small]] {
        let result = render(settings(Quality::Unified), layers, whole()).await;
        assert!(matches!(result, Err(Error::InvalidDimensions)));
    }
    let mut without_depth = light();
    without_depth.depth = None;
    let result = render(settings(Quality::Unified), vec![without_depth], whole()).await;
    assert!(matches!(result, Err(Error::DepthNotFound)));
}
