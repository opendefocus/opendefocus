//! Hardware tests of the map of the water drops: maps that change nothing, dry glass, drops at the border of an area, water
//! given as a height, parts of the frame and proxies, and a map that is missing.
use super::post_tests::{HEIGHT, WIDTH, scene, settings};
use super::water_tests::check_proxy_matches_full_frame;
use super::*;
use crate::datamodel::{IVector4, render::Quality};
use crate::error::Error;
use ndarray::{Axis, s};

/// Radius in pixels of the largest drops, and of the water in the height maps.
const RADIUS: f32 = 40.0;
/// Middle (x, y) in pixels of the water in the height maps.
const MIDDLE: [f32; 2] = [330.0, 250.0];
/// The whole frame of the tests.
const FRAME: IVector4 = IVector4 {
    x: 0,
    y: 0,
    z: WIDTH as i32,
    w: HEIGHT as i32,
};

/// Settings with sharp drops of [`RADIUS`] that use the map as `map`.
fn with_map(map: WaterMap) -> Settings {
    let mut settings = settings(Quality::Unified);
    let water = &mut settings.post.water_drops;
    water.enable = true;
    water.auto_blur = false;
    water.size = RADIUS / WIDTH as f32;
    water.amount = 0.8;
    water.running = 0.6;
    water.set_map(map);
    settings
}

/// Renders the test scene with `image` as the map.
async fn drops_with(settings: &Settings, image: Option<&Array3<f32>>) -> Array3<f32> {
    let runner = WgpuRunner::new_adaptive().await.unwrap();
    let runner = image.map_or(runner.clone(), |image| {
        runner.with_water_map(image, None).unwrap()
    });
    let mut rendered = scene();
    let specs = RenderSpecs {
        full_region: FRAME,
        render_region: FRAME,
    };
    let scene = rendered.view_mut();
    let result = super::render(&runner, &specs, settings, scene, None, None);
    result.await.unwrap();
    rendered
}

/// A map of `size` (width, height) with the height of a cap of water whose surface meets the glass at a sine of 0.7.
fn cap(size: [usize; 2]) -> Array3<f32> {
    let scale = WIDTH as f32 / size[0] as f32;
    // The sphere that the cap is cut from.
    let sphere = RADIUS / 0.7;
    Array3::from_shape_fn((size[1], size[0], 1), |(y, x, _)| {
        let at = [x, y].map(|value| (value as f32 + 0.5) * scale);
        let distance = (at[0] - MIDDLE[0]).hypot(at[1] - MIDDLE[1]).min(RADIUS);
        let height = |distance: f32| (sphere * sphere - distance * distance).sqrt();
        (height(distance) - height(RADIUS)) / RADIUS
    })
}

/// Pixels of `a` that are not the bits of `b`.
fn changed(a: &Array3<f32>, b: &Array3<f32>) -> Array2<bool> {
    let differs = ndarray::Zip::from(a)
        .and(b)
        .map_collect(|a, b| a.to_bits() != b.to_bits());
    differs.map_axis(Axis(2), |pixel| pixel.iter().any(|differs| *differs))
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// White leaves all drops as they are without a map, and black or water without height leaves the picture alone.
async fn hardware_white_keeps_the_drops_and_black_the_picture() {
    let random = drops_with(&with_map(WaterMap::None), None).await;
    let mut dry = with_map(WaterMap::None);
    dry.post.water_drops.enable = false;
    let picture = drops_with(&dry, None).await;
    let even = |value| Array3::from_elem((HEIGHT, WIDTH, 1), value);
    for (map, value, expected) in [
        (WaterMap::Placement, 1.0, &random),
        (WaterMap::Placement, 0.0, &picture),
        (WaterMap::Height, 0.0, &picture),
    ] {
        let rendered = drops_with(&with_map(map), Some(&even(value))).await;
        let pixels = changed(&rendered, expected).iter().filter(|c| **c).count();
        assert_eq!(pixels, 0, "{map:?} at {value}");
    }
    assert!(changed(&random, &picture).iter().any(|changed| *changed));
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A map that is black on the right dries that side. A drop at the border stays whole: what sticks out over it is what
/// that drop shows without the map, so no pixel there is anything else than dry or as before.
async fn hardware_drops_at_the_border_of_an_area_stay_whole() {
    let mut settings = with_map(WaterMap::None);
    // Running drops wipe others, which would change what is left.
    settings.post.water_drops.running = 0.0;
    let random = drops_with(&settings, None).await;
    settings.post.water_drops.set_map(WaterMap::Placement);
    let border = WIDTH / 2;
    let half = Array3::from_shape_fn((HEIGHT, WIDTH, 1), |(_, x, _)| {
        f32::from(u8::from(x < border))
    });
    let rendered = drops_with(&settings, Some(&half)).await;
    let mut off = settings.clone();
    off.post.water_drops.enable = false;
    let picture = drops_with(&off, None).await;
    let (wet, moved) = (changed(&rendered, &picture), changed(&rendered, &random));
    let reach = (2.7 * RADIUS) as usize;
    let any = |map: &Array2<bool>, columns: std::ops::Range<usize>| {
        map.slice(s![.., columns]).iter().any(|value| *value)
    };
    assert!(!any(&wet, border + reach..WIDTH), "water on the dry side");
    assert!(any(&wet, border..border + reach), "no drop over the border");
    assert!(!any(&moved, 0..border - reach), "the wet side changed");
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Water given as a height bends the view as a lens: a light beside it shows on the far side of its middle, and nothing
/// outside it changes. A map of half the size shows the same.
async fn hardware_a_height_map_is_a_lens() {
    let mut settings = with_map(WaterMap::Height);
    settings.post.water_drops.dispersion = 0.0;
    let full = drops_with(&settings, Some(&cap([WIDTH, HEIGHT]))).await;
    let mut off = settings.clone();
    off.post.water_drops.enable = false;
    let picture = drops_with(&off, None).await;
    for ((y, x), wet) in changed(&full, &picture).indexed_iter() {
        let distance = (x as f32 + 0.5 - MIDDLE[0]).hypot(y as f32 + 0.5 - MIDDLE[1]);
        assert!(!wet || distance < RADIUS + 2.0, "({x}, {y}) is not water");
    }
    // The brightest point of the scene lies to the lower right, at (512, 384).
    let (mut sum, mut place) = (0.0, [0.0; 2]);
    for ((y, x), value) in full.slice(s![.., .., 0]).indexed_iter() {
        let offset = [x as f32 + 0.5 - MIDDLE[0], y as f32 + 0.5 - MIDDLE[1]];
        if offset[0].hypot(offset[1]) < 0.8 * RADIUS {
            sum += value;
            place = [place[0] + value * offset[0], place[1] + value * offset[1]];
        }
    }
    let place = place.map(|value| value / sum);
    assert!(place[0] < -2.0 && place[1] < -2.0, "upright: {place:?}");
    let half = drops_with(&settings, Some(&cap([WIDTH / 2, HEIGHT / 2]))).await;
    let around = s![210..290, 290..370, 0..3];
    let (half, full) = (half.slice(around), full.slice(around));
    let difference = (&half - &full).mapv(f32::abs).sum() / full.sum();
    assert!(difference < 0.1, "a smaller map differs by {difference}");
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A part of the frame shows the same water as all of it, and a map that covers a part of the frame the water of that
/// part.
async fn hardware_a_map_keeps_its_place() {
    let map = cap([WIDTH, HEIGHT]);
    let runner = WgpuRunner::new_adaptive().await.unwrap();
    for (use_of_map, image) in [
        (WaterMap::Height, map.clone()),
        (
            WaterMap::Placement,
            map.mapv(|height| (3.0 * height).min(1.0)),
        ),
    ] {
        let settings = with_map(use_of_map);
        let full = drops_with(&settings, Some(&image)).await;
        let part = IVector4 {
            x: 200,
            y: 150,
            z: 460,
            w: 350,
        };
        let cut = image.slice(s![150..350, 200..460, ..]).to_owned();
        for (map, region) in [(&image, None), (&cut, Some(part))] {
            let runner = runner.with_water_map(map, region).unwrap();
            let mut rendered = scene();
            let specs = RenderSpecs {
                full_region: FRAME,
                render_region: part,
            };
            let target = rendered.view_mut();
            super::render(&runner, &specs, &settings, target, None, None)
                .await
                .unwrap();
            let inside = s![152..348, 202..458, ..];
            let worst = (&rendered.slice(inside) - &full.slice(inside))
                .fold(0.0f32, |worst, value| worst.max(value.abs()));
            let peak = full.iter().copied().fold(0.0, f32::max);
            assert!(
                worst < 1.0e-3 * peak,
                "{use_of_map:?} {region:?}: {worst} of {peak}"
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// A half-size proxy shows the same water as the full frame, with either use of the map.
async fn hardware_a_map_looks_the_same_in_a_proxy() {
    let map = cap([WIDTH, HEIGHT]);
    check_proxy_matches_full_frame(&with_map(WaterMap::Height), Some(&map)).await;
    let area = map.mapv(|height| (3.0 * height).min(1.0));
    check_proxy_matches_full_frame(&with_map(WaterMap::Placement), Some(&area)).await;
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Drops that need a map fail by name without one, and a map must have pixels and a place.
async fn hardware_a_missing_map_is_an_error() {
    let runner = WgpuRunner::new_adaptive().await.unwrap();
    let mut rendered = scene();
    let specs = RenderSpecs {
        full_region: FRAME,
        render_region: FRAME,
    };
    let settings = with_map(WaterMap::Height);
    let target = rendered.view_mut();
    let result = super::render(&runner, &specs, &settings, target, None, None).await;
    assert!(matches!(result, Err(Error::NoWaterMapProvided)));
    let map = Array3::zeros((4, 4, 1));
    let nowhere = Some(IVector4::default());
    assert!(matches!(
        runner.with_water_map(&map, nowhere),
        Err(Error::InvalidDimensions)
    ));
}
