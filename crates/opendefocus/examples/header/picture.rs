//! What happens to a frame after the lens: the falling rain, the colour grading, the logo and the file.
use crate::{
    lens::blur_per_diopter,
    motion::{ease, mix},
};
use anyhow::Result;
use image::{Rgb, RgbImage};
use ndarray::{Array2, Array3};
use std::path::Path;

/// Share of the light per channel, red first, that the eye sees as brightness.
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
/// Colour of the shadows, relative to grey: a camera sees a wet night cooler than the lamps.
const SHADOWS: [f32; 3] = [0.86, 1.0, 1.22];
/// Exposure of the film before the filmic curve.
const EXPOSURE: f32 = 1.55;
/// Samples per side of a pixel of the logo.
const LOGO_SAMPLES: usize = 4;

/// Share of the lens that sees past the things nearer than `limit` metres, for each pixel: their silhouette, softened as
/// the lens blurs it at `near` metres with the focus at one over `focus`.
pub fn seen_past(distance: &Array2<f32>, limit: f32, near: f32, focus: f32) -> Array2<f32> {
    let mut share = distance.mapv(|distance| f32::from(distance > limit));
    let radius = blur_per_diopter(distance.dim().1 as f32) * (1.0 / near - focus);
    let half = (0.6 * radius.abs().min(110.0)).round() as i64;
    if half == 0 {
        return share;
    }
    for _ in 0..2 {
        for axis in [1, 0] {
            for mut line in share.lanes_mut(ndarray::Axis(axis)) {
                let old = line.to_vec();
                let at = |i: i64| old[i.clamp(0, old.len() as i64 - 1) as usize];
                let mut sum: f32 = (-half..=half).map(at).sum();
                for (value, i) in line.iter_mut().zip(0..) {
                    *value = (sum / (2 * half + 1) as f32).clamp(0.0, 1.0);
                    sum += at(i + half + 1) - at(i - half);
                }
            }
        }
    }
    share
}

/// Adds the `light` of the rain to `image`, for the `share` of it that is not hidden, if any is.
pub fn add_rain(image: &mut Array3<f32>, light: &Array3<f32>, share: Option<&Array2<f32>>) {
    for ((y, x, channel), value) in image.indexed_iter_mut() {
        if channel < 3 {
            *value += light[[y, x, channel]] * share.map_or(1.0, |share| share[[y, x]]);
        }
    }
}

/// Grades `image`: deep shadows, a little cooler than the lamps. `logo` is how far the logo is there, from 0 to 1: the
/// picture steps back behind it, most in the middle.
pub fn grade(image: &mut Array3<f32>, logo: f32) {
    let (height, width, _) = image.dim();
    for ((y, x), pixel) in ndarray::indices((height, width))
        .into_iter()
        .zip(image.rows_mut())
    {
        let mut pixel = pixel;
        let across = (x as f32 / width as f32 - 0.5) * 2.0;
        let down = (y as f32 / height as f32 - 0.5) * 2.0;
        let middle = (-(across * across * 5.0 + down * down * 0.9)).exp();
        let light = (1.0 - 0.80 * logo * middle) * (1.0 - 0.25 * logo);
        let color = [0, 1, 2].map(|n| pixel[n] * light);
        let luma: f32 = color
            .iter()
            .zip(LUMA)
            .map(|(color, share)| color * share)
            .sum();
        let toe = mix(0.0115, 0.0145, logo);
        let depth = (luma + 0.0015) / (luma + toe);
        let shade = 0.2 * (1.0 - (luma / 0.05).clamp(0.0, 1.0));
        for n in 0..3 {
            pixel[n] = mix(color[n], SHADOWS[n] * luma, shade) * depth;
        }
    }
}

/// The logo for a picture of `width` by `height` pixels: the emblem of `resources/header.png` and the name in white, as
/// premultiplied RGBA in linear light.
///
/// # Errors
/// Returns an error when the picture with the logo cannot be read.
pub fn logo(width: usize, height: usize) -> Result<Array3<f32>> {
    /// Middle of the emblem in the picture, and its radius.
    const EMBLEM: [f32; 3] = [956.5, 224.0, 146.0];
    let source = image::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../resources/header.png"
    ))?
    .into_rgba32f();
    let scale = 0.98 * width as f32 / 1280.0;
    let at = |x: f32, y: f32| -> [f32; 3] {
        let (x, y) = ((x - 0.5).max(0.0), (y - 0.5).max(0.0));
        let pixel = |i: f32, j: f32| {
            source
                .get_pixel(
                    (i as u32).min(source.width() - 1),
                    (j as u32).min(source.height() - 1),
                )
                .0
        };
        let (left, top) = (x.floor(), y.floor());
        let (u, v) = (x - left, y - top);
        std::array::from_fn(|n| {
            let upper = mix(pixel(left, top)[n], pixel(left + 1.0, top)[n], u);
            let lower = mix(
                pixel(left, top + 1.0)[n],
                pixel(left + 1.0, top + 1.0)[n],
                u,
            );
            mix(upper, lower, v)
        })
    };
    let mut logo = Array3::zeros((height, width, 4));
    for ((row, column, channel), value) in logo.indexed_iter_mut() {
        for sample in 0..LOGO_SAMPLES * LOGO_SAMPLES {
            let inside = |i: usize| (i as f32 + 0.5) / LOGO_SAMPLES as f32;
            let x = (column as f32 + inside(sample % LOGO_SAMPLES) - 0.5 * width as f32) / scale;
            let y = (row as f32 + inside(sample / LOGO_SAMPLES) - 0.5 * height as f32) / scale;
            let (x, y) = (x + EMBLEM[0], y + EMBLEM[1] + 47.0);
            *value += if (x - EMBLEM[0]).hypot(y - EMBLEM[1]) < EMBLEM[2] - 0.5 {
                if channel < 3 {
                    linear(at(x, y)[channel])
                } else {
                    1.0
                }
            } else if y > 418.0 && y < 478.0 && (x - EMBLEM[0]).abs() < 150.0 {
                // The name is dark on light in the picture.
                ((0.90 - at(x, y)[0]) / 0.36).clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
        *value /= (LOGO_SAMPLES * LOGO_SAMPLES) as f32;
    }
    Ok(logo)
}

/// Lays `logo` over `image`, fading it with how far it is out of focus.
pub fn lay_over(image: &mut Array3<f32>, logo: &Array3<f32>, blur: f32) {
    let fade = 1.0 - ease(0.55, 1.0, blur);
    for (mut below, above) in image.rows_mut().into_iter().zip(logo.rows()) {
        for n in 0..3 {
            below[n] = below[n] * (1.0 - above[3] * fade) + above[n] * fade * 0.95;
        }
    }
}

/// Linear light of an sRGB value.
fn linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// Writes `image` to `path` with a filmic curve, as sRGB with fine noise against banding.
///
/// # Errors
/// Returns an error when the file cannot be written.
pub fn save(image: &Array3<f32>, path: &Path) -> Result<()> {
    let (height, width, _) = image.dim();
    RgbImage::from_fn(width as u32, height as u32, |x, y| {
        let random = (x.wrapping_mul(1_664_525) ^ y.wrapping_mul(1_013_904_223))
            .wrapping_mul(2_654_435_761)
            >> 16;
        let noise = (random & 255) as f32 / 255.0 - 0.5;
        Rgb([0, 1, 2].map(|channel| {
            let light = EXPOSURE * image[[y as usize, x as usize, channel]].max(0.0);
            let film = (light * (2.51 * light + 0.03)) / (light * (2.43 * light + 0.59) + 0.14);
            let value = if film <= 0.0031308 {
                12.92 * film
            } else {
                1.055 * film.powf(1.0 / 2.4) - 0.055
            };
            (value.clamp(0.0, 1.0) * 255.0 + 0.5 + 0.9 * noise).clamp(0.0, 255.0) as u8
        }))
    })
    .save(path)?;
    Ok(())
}
