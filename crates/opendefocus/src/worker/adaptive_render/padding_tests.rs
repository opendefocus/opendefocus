//! Hardware tests on random scenes in Depth mode: a region rendered with the padding the renderer asks for equals the full frame, and alpha stays between zero and one.
use super::*;
use crate::{
    OpenDefocusRenderer,
    datamodel::{
        IVector4, UVector2,
        defocus::DefocusMode,
        render::{Quality, RenderSpecs},
    },
};
use ndarray::{Axis, s};

/// Frame size of the scenes in pixels, width then height.
const SIZE: [usize; 2] = [420, 340];

/// Largest difference between the region and the full frame, for colours up to 6. Float rounding and the bounded
/// approximation of the integral trees, whose nodes lie elsewhere in a cropped frame, stay below it.
const TOLERANCE: f32 = 1.0e-4;

/// Returns the next value in 0..1 of a small linear congruential generator.
fn random(state: &mut u64) -> f32 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 40) as f32 / (1u64 << 24) as f32
}

/// Builds scene `seed`: overlapping discs and boxes on a background, each textured, with its own CoC up to `radius` on
/// either side of focus or exactly in focus, and some slanted. The depth of some misses the colour by a pixel.
fn scene(seed: u64, radius: f32) -> (Array3<f32>, Array2<f32>) {
    let [width, height] = SIZE;
    let mut state = seed.wrapping_mul(7919) + 1;
    let mut image = Array3::from_elem((height, width, 4), 1.0);
    let mut coc = Array2::from_elem((height, width), -radius * random(&mut state));
    for shape in 0..40 {
        let center = [
            random(&mut state) * width as f32,
            random(&mut state) * height as f32,
        ];
        let half = [
            4.0 + random(&mut state) * 40.0,
            4.0 + random(&mut state) * 40.0,
        ];
        let round = random(&mut state) < 0.5;
        let level = match shape % 4 {
            0 => 0.0,
            _ => (random(&mut state) * 2.0 - 1.0) * radius,
        };
        let slope = if shape % 3 == 0 {
            random(&mut state) * 0.2
        } else {
            0.0
        };
        let miss = if shape % 5 == 0 { 1.0 } else { 0.0 };
        let color: [f32; 3] =
            std::array::from_fn(|_| random(&mut state) * if shape % 7 == 0 { 6.0 } else { 1.0 });
        for ((y, x), value) in coc.indexed_iter_mut() {
            let offset = [
                (x as f32 - center[0]) / half[0],
                (y as f32 - center[1]) / half[1],
            ];
            let grown = [(x as f32 - miss - center[0]) / half[0], offset[1]];
            let inside = |o: [f32; 2]| {
                if round {
                    o[0] * o[0] + o[1] * o[1] < 1.0
                } else {
                    o[0].abs().max(o[1].abs()) < 1.0
                }
            };
            if inside(offset) {
                let texture = 0.8 + 0.2 * ((x * 3 + y * 5) % 7) as f32 / 6.0;
                for channel in 0..3 {
                    image[[y, x, channel]] = color[channel] * texture;
                }
            }
            if inside(grown) {
                *value = level + slope * (x as f32 - center[0]);
            }
        }
    }
    (image, coc)
}

/// Settings of a depth render of the scenes at `quality`, where the depth is the CoC in pixels, up to `radius`.
fn settings(quality: Quality, radius: f32) -> Settings {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: SIZE[0] as u32,
        y: SIZE[1] as u32,
    };
    settings.render.gui = true;
    settings.render.quality = quality as i32;
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    settings.defocus.use_direct_math = true;
    settings.defocus.circle_of_confusion.max_size = radius;
    settings
}

/// Copies `region` out of `frame`.
fn cut(frame: &Array3<f32>, region: &IVector4) -> Array3<f32> {
    frame
        .slice(s![
            region.y as usize..region.w as usize,
            region.x as usize..region.z as usize,
            ..
        ])
        .to_owned()
}

/// Renders a region of random scenes with only the padding the renderer asks for around it, in both qualities, and
/// compares it with the full frame.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_padded_region_matches_the_full_frame_in_depth_mode() {
    for quality in [Quality::Accurate, Quality::Unified] {
        for radius in [5.0_f32, 10.0] {
            let mut settings = settings(quality, radius);
            let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
            let padding = renderer.padding(&settings) as i32;
            for seed in 0..16 {
                let (image, coc) = scene(seed, radius);
                let region = IVector4 {
                    x: 173 + (seed % 5) as i32,
                    y: 141 + (seed % 7) as i32,
                    z: 245,
                    w: 199,
                };
                let window = IVector4 {
                    x: (region.x - padding).max(0),
                    y: (region.y - padding).max(0),
                    z: (region.z + padding).min(SIZE[0] as i32),
                    w: (region.w + padding).min(SIZE[1] as i32),
                };
                let mut part = cut(&image, &window);
                let depth = coc
                    .slice(s![
                        window.y as usize..window.w as usize,
                        window.x as usize..window.z as usize
                    ])
                    .to_owned();
                let specs = RenderSpecs {
                    full_region: window,
                    render_region: region,
                };
                renderer
                    .render_stripe(specs, settings.clone(), part.view_mut(), Some(depth), None)
                    .await
                    .unwrap();
                let mut full = image;
                renderer
                    .render(settings.clone(), full.view_mut(), Some(coc), None)
                    .await
                    .unwrap();
                let inside = IVector4 {
                    x: region.x - window.x,
                    y: region.y - window.y,
                    z: region.z - window.x,
                    w: region.w - window.y,
                };
                let difference = (cut(&part, &inside) - cut(&full, &region))
                    .iter()
                    .fold(0.0_f32, |largest, value| largest.max(value.abs()));
                assert!(
                    difference < TOLERANCE,
                    "{quality:?}, radius {radius}, scene {seed}: {difference}"
                );
            }
        }
    }
}

/// Shapes of random opacity, premultiplied, never render with an alpha outside 0..1, in both qualities.
#[tokio::test]
#[ignore = "requires an available hardware GPU"]
async fn hardware_alpha_stays_between_zero_and_one() {
    /// Overshoot that float rounding of a composite may leave.
    const ROUNDING: f32 = 1.0e-6;
    for quality in [Quality::Accurate, Quality::Unified] {
        for seed in 0..12 {
            let mut settings = settings(quality, 10.0);
            let (mut image, coc) = scene(seed, 10.0);
            for mut pixel in image.lanes_mut(Axis(2)) {
                // Shapes keep their colour's fraction as opacity, a different one for each.
                let alpha = (pixel[0] * 3.0).fract();
                pixel.mapv_inplace(|value| value * alpha);
            }
            let renderer = OpenDefocusRenderer::new(&mut settings).await.unwrap();
            renderer
                .render(settings, image.view_mut(), Some(coc), None)
                .await
                .unwrap();
            let alpha = image.slice(s![.., .., 3]);
            let lowest = alpha.iter().copied().fold(f32::INFINITY, f32::min);
            let highest = alpha.iter().copied().fold(0.0, f32::max);
            assert!(
                lowest >= -ROUNDING && highest <= 1.0 + ROUNDING,
                "{quality:?}, scene {seed}: alpha from {lowest} to {highest}"
            );
        }
    }
}
