//! Hardware tests of lens dirt: every disc shows the part of the image that its rays pass, clean and grey glass, regions,
//! proxies, agreement of the qualities, and that a disabled effect changes nothing.
use ndarray::{Array2, Array3, Axis, s};

use crate::{
    Error, OpenDefocusRenderer,
    datamodel::{
        IVector4, Settings, UVector2, Vector2,
        defocus::DefocusMode,
        render::{Quality, RenderSpecs},
    },
};

/// Frame side in pixels.
const SIDE: usize = 384;
/// Radius of the discs in pixels, well above the radius at which the dirt has faded in.
const RADIUS: f32 = 40.0;
/// Peak value of a light.
const LIGHT: f32 = 400.0;
/// Pixels from the middle of a disc within which its dirt is read, clear of the soft edge.
const REACH: i32 = 34;
/// Side of the dirt image in texels.
const IMAGE: usize = 512;
/// Largest difference from the image, whose waves the filter flattens a little.
const TOLERANCE: f32 = 0.02;
/// Largest difference that clean glass makes: the gather of lens effects rounds otherwise than that of plain discs.
const CLEAN_TOLERANCE: f32 = 0.004;
/// Both qualities.
const QUALITIES: [Quality; 2] = [Quality::Accurate, Quality::Unified];

/// Depth-mode settings at `quality` for a frame of `side` pixels, `proxy` times the full size, with lens dirt.
fn settings(quality: Quality, side: usize, proxy: f32) -> Settings {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: side as u32,
        y: side as u32,
    };
    settings.render.center = Vector2 {
        x: side as f32 / 2.0,
        y: side as f32 / 2.0,
    };
    settings.render.gui = false;
    settings.render.set_farm_quality(quality);
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.proxy_scale = Some(proxy);
    settings.defocus.circle_of_confusion.max_size = 1.5 * RADIUS;
    settings.non_uniform.lens_dirt.enable = true;
    settings
}

/// Transmission of the glass at (x, y), from -1 to 1 over the image: another wave for every colour, and no symmetry.
fn glass(x: f32, y: f32) -> [f32; 3] {
    [
        0.6 + 0.4 * (5.0 * x + 0.4).sin(),
        0.6 + 0.4 * (4.0 * y - 0.7).sin(),
        0.6 + 0.4 * (3.0 * (x + y) + 1.1).sin(),
    ]
}

/// The image of [`glass`].
fn dirt() -> Array3<f32> {
    let place = |index: usize| (2.0 * index as f32 + 1.0) / IMAGE as f32 - 1.0;
    Array3::from_shape_fn((IMAGE, IMAGE, 3), |(y, x, channel)| {
        glass(place(x), place(y))[channel]
    })
}

/// Renders `region` of `image` with the CoC `coc`, and `dirt` on the lens when there is some.
async fn render_region(
    mut settings: Settings,
    dirt: Option<&Array3<f32>>,
    mut image: Array3<f32>,
    coc: &Array2<f32>,
    region: Option<IVector4>,
) -> Result<Array3<f32>, Error> {
    let mut renderer = OpenDefocusRenderer::new(&mut settings).await?;
    if let Some(dirt) = dirt {
        renderer = renderer.with_lens_dirt(dirt)?;
    }
    let full = IVector4 {
        x: 0,
        y: 0,
        z: image.dim().1 as i32,
        w: image.dim().0 as i32,
    };
    let specs = RenderSpecs {
        full_region: full,
        render_region: region.unwrap_or(full),
    };
    renderer
        .render_stripe(specs, settings, image.view_mut(), Some(coc.clone()), None)
        .await?;
    Ok(image)
}

/// Renders the whole of `image` with a CoC of `coc` everywhere.
async fn render(
    settings: Settings,
    dirt: Option<&Array3<f32>>,
    image: &Array3<f32>,
    coc: f32,
) -> Array3<f32> {
    let coc = Array2::from_elem((image.dim().0, image.dim().1), coc);
    render_region(settings, dirt, image.clone(), &coc, None)
        .await
        .unwrap()
}

/// Returns `settings` without the effect.
fn clean(mut settings: Settings) -> Settings {
    settings.non_uniform.lens_dirt.enable = false;
    settings
}

/// Returns an opaque black frame of `side` pixels with a light of `size` pixels at each of the corners `lights` (x, y).
fn frame(side: usize, size: usize, lights: &[(usize, usize)]) -> Array3<f32> {
    let mut image = Array3::zeros((side, side, 4));
    image.index_axis_mut(Axis(2), 3).fill(1.0);
    for &(x, y) in lights {
        image
            .slice_mut(s![y..y + size, x..x + size, ..3])
            .fill(LIGHT / (size * size) as f32);
    }
    image
}

/// An opaque frame of soft colours with a few lights, and a CoC that runs from far to near across it.
fn scene() -> (Array3<f32>, Array2<f32>) {
    let mut image = Array3::from_shape_fn((SIDE, SIDE, 4), |(y, x, channel)| {
        let wave = |scale: f32| 0.5 + 0.4 * (scale * (x as f32 + 0.6 * y as f32)).sin();
        [wave(0.05), wave(0.11), wave(0.023), 1.0][channel]
    });
    for (x, y) in [(90, 80), (300, 120), (120, 290), (280, 300)] {
        image.slice_mut(s![y..y + 2, x..x + 2, ..3]).fill(60.0);
    }
    let coc = Array2::from_shape_fn((SIDE, SIDE), |(_, x)| {
        RADIUS * (2.0 * x as f32 / SIDE as f32 - 1.0)
    });
    (image, coc)
}

/// Returns the largest difference of two renders, relative to values above one.
fn largest_difference(a: &Array3<f32>, b: &Array3<f32>) -> f32 {
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).abs() / b.max(1.0))
        .fold(0.0, f32::max)
}

/// Checks that the discs of `lights` in `on` show [`glass`] where their rays pass it: moved towards the light, and turned
/// half around in front of focus.
fn check_discs(on: &Array3<f32>, off: &Array3<f32>, lights: &[(usize, usize)], coc: f32) {
    let settings = crate::datamodel::non_uniform::LensDirt::default();
    let (middle, diagonal) = (SIDE as f32 / 2.0, SIDE as f32 / 2.0 * 2.0_f32.sqrt());
    for &(light_x, light_y) in lights {
        for y in (-REACH..=REACH).step_by(3) {
            for x in (-REACH..=REACH).step_by(3) {
                if x * x + y * y > REACH * REACH {
                    continue;
                }
                let place = |light: usize, offset: i32| {
                    let ray = -offset as f32 / coc * settings.size;
                    ray + (light as f32 + 0.5 - middle) / diagonal * settings.shift
                };
                let expected = glass(place(light_x, x), place(light_y, y));
                let at = [light_y as i32 + y, light_x as i32 + x].map(|index| index as usize);
                for channel in 0..3 {
                    let index = [at[0], at[1], channel];
                    let shown = on[index] / off[index];
                    assert!(
                        (shown - expected[channel]).abs() < TOLERANCE,
                        "{shown} for {} at ({x}, {y}) of the light at ({light_x}, {light_y}), CoC {coc}",
                        expected[channel]
                    );
                }
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Each light shows its own part of the image, on both sides of focus and in both qualities, and alpha stays whole.
async fn hardware_every_disc_shows_its_own_part_of_the_dirt() {
    let lights = [(80, 70), (190, 200), (310, 150)];
    let (image, dirt) = (frame(SIDE, 1, &lights), dirt());
    for quality in QUALITIES {
        for coc in [-RADIUS, RADIUS] {
            let with = settings(quality, SIDE, 1.0);
            let on = render(with.clone(), Some(&dirt), &image, coc).await;
            let off = render(clean(with), None, &image, coc).await;
            check_discs(&on, &off, &lights, coc);
            assert_eq!(on.index_axis(Axis(2), 3), off.index_axis(Axis(2), 3));
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Clean glass changes nothing, grey glass dims what is blurred by its grey and leaves what is sharp, and a disabled
/// effect gives the render without it, bit for bit. Astigmatism, also streamed, coma and coloured fringes keep that.
async fn hardware_clean_and_grey_glass() {
    let (image, coc) = scene();
    let glass = |value: f32| Array3::from_elem((64, 96, 1), value);
    let (white, grey) = (glass(1.0), glass(0.5));
    for quality in QUALITIES {
        for lens in 0..4 {
            let mut with = settings(quality, SIDE, 1.0);
            with.non_uniform.astigmatism.enable = lens == 1 || lens == 2;
            with.non_uniform.astigmatism.amount = lens as f32 - 0.6;
            with.non_uniform.coma.enable = lens == 3;
            with.non_uniform.axial_aberration.enable = lens == 3;
            let run = |settings, dirt| render_region(settings, dirt, image.clone(), &coc, None);
            let off = run(clean(with.clone()), None).await.unwrap();
            assert_eq!(off, run(clean(with.clone()), Some(&grey)).await.unwrap());
            let on = run(with.clone(), Some(&white)).await.unwrap();
            let difference = largest_difference(&on, &off);
            assert!(
                difference < CLEAN_TOLERANCE,
                "{quality:?} lens {lens}: {difference}"
            );
            let on = run(with, Some(&grey)).await.unwrap();
            for ((y, x, channel), &value) in on.indexed_iter() {
                let (blur, before) = (coc[[y, x]].abs(), off[[y, x, channel]]);
                let share = value / before;
                let place = format!("{quality:?} lens {lens} at ({x}, {y}, {channel}): {share}");
                if channel == 3 || blur < 1.0 {
                    assert!((share - 1.0).abs() < 0.02, "{place}");
                } else if blur > 14.0 {
                    assert!((share - 0.5).abs() < 0.02, "{place}");
                }
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A region shows the dirt of the full frame, a proxy the same picture, and Unified that of Accurate.
async fn hardware_dirt_is_the_same_in_regions_proxies_and_qualities() {
    let (image, coc) = scene();
    let dirt = dirt();
    let mut renders = Vec::new();
    for quality in QUALITIES {
        let with = settings(quality, SIDE, 1.0);
        let run = |region| render_region(with.clone(), Some(&dirt), image.clone(), &coc, region);
        let full = run(None).await.unwrap();
        let region = IVector4 {
            x: 100,
            y: 130,
            z: 260,
            w: 250,
        };
        let part = run(Some(region)).await.unwrap();
        let window = s![130..250, 100..260, ..];
        let difference = largest_difference(
            &part.slice(window).to_owned(),
            &full.slice(window).to_owned(),
        );
        assert!(difference < 1.0 / 255.0, "{quality:?} region: {difference}");
        renders.push(full);

        let lights = [(80, 70), (190, 200), (310, 150)];
        let on = render(with.clone(), Some(&dirt), &frame(SIDE, 2, &lights), -RADIUS).await;
        let half = render(
            settings(quality, SIDE / 2, 0.5),
            Some(&dirt),
            &frame(SIDE / 2, 1, &lights.map(|(x, y)| (x / 2, y / 2))),
            -RADIUS / 2.0,
        )
        .await;
        for (x, y) in lights {
            for (dx, dy) in [(-20, 0), (0, 20), (14, -14), (0, 0)] {
                let at = |light: usize, offset: i32| (light as i32 + offset) as usize;
                let (x, y) = (at(x, dx), at(y, dy));
                for channel in 0..3 {
                    // The larger light spreads as much light as the one pixel of the proxy, over four times the area.
                    let (full, proxy) = (on[[y, x, channel]], half[[y / 2, x / 2, channel]]);
                    let ratio = 4.0 * full / proxy;
                    assert!((ratio - 1.0).abs() < 0.06, "{quality:?} proxy: {ratio}");
                }
            }
        }
    }
    let count = renders[0].len() as f32;
    let mean = renders[0]
        .iter()
        .zip(&renders[1])
        .map(|(a, b)| (a - b).abs())
        .sum::<f32>()
        / count;
    assert!(mean < 0.5 / 255.0, "qualities: {mean}");
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// The effect without an image is refused, and so is an image without pixels.
async fn hardware_dirt_needs_an_image() {
    let coc = Array2::from_elem((SIDE, SIDE), RADIUS);
    let run = |dirt| {
        render_region(
            settings(Quality::Accurate, SIDE, 1.0),
            dirt,
            frame(SIDE, 1, &[]),
            &coc,
            None,
        )
    };
    assert!(matches!(run(None).await, Err(Error::NoLensDirtProvided)));
    let empty = Array3::zeros((0, 4, 3));
    assert!(matches!(
        run(Some(&empty)).await,
        Err(Error::InvalidDimensions)
    ));
}
