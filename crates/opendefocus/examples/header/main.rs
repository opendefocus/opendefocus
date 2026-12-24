//! Renders the film in the header of the README: a wizard on a pier in a thunderstorm, photographed with OpenDefocus.
//!
//! `cargo run --release -p opendefocus --example header -- [--fast] [--scale 2] [--frames 90 | --frames 0..288] [folder]`
mod lens;
mod motion;
mod picture;
mod props;
mod scene;

use anyhow::{Context, Result, ensure};
use ndarray::Array3;
use opendefocus::{
    OpenDefocusRenderer,
    datamodel::{Settings, render::Quality},
};
use scene::{Moment, Pass, Scene};
use std::{ops::Range, path::PathBuf};

/// Width and height of the header in pixels.
const SIZE: [f32; 2] = [1280.0, 480.0];
/// Number of frames in the film.
const FRAMES: usize = (motion::LENGTH * motion::FPS) as usize;

/// What to render.
struct Options {
    /// Quality of OpenDefocus.
    quality: Quality,
    /// Size of the picture relative to the header.
    scale: f32,
    /// Numbers of the frames.
    frames: Range<usize>,
    /// Folder that gets the pictures.
    folder: PathBuf,
}

impl Options {
    /// Reads the options from the command line.
    ///
    /// # Errors
    /// Returns an error that names the option that is not understood.
    fn read() -> Result<Self> {
        let mut options = Self {
            quality: Quality::Accurate,
            scale: 1.0,
            frames: 0..FRAMES,
            folder: "header-frames".into(),
        };
        let mut arguments = std::env::args().skip(1);
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--fast" => options.quality = Quality::Unified,
                "--scale" => {
                    let scale = arguments.next().context("--scale needs a number")?;
                    options.scale = scale.parse().context("--scale needs a number")?;
                }
                "--frames" => {
                    let frames = arguments.next().context("--frames needs a number")?;
                    let (first, end) = frames.split_once("..").unwrap_or((&frames, ""));
                    let first = first.parse().context("--frames needs a number")?;
                    let end = if end.is_empty() {
                        first + 1
                    } else {
                        end.parse().context("--frames needs a range like 0..288")?
                    };
                    options.frames = first..end;
                }
                option => {
                    ensure!(!option.starts_with('-'), "unknown option {option}");
                    options.folder = option.into();
                }
            }
        }
        ensure!(
            options.scale > 0.0 && options.frames.end <= FRAMES,
            "the scale is above 0 and the film has {FRAMES} frames"
        );
        Ok(options)
    }

    /// Width and height of the pictures in pixels.
    fn size(&self) -> [usize; 2] {
        SIZE.map(|side| (side * self.scale).round() as usize)
    }
}

/// Renders the film at `t` seconds in linear light.
///
/// # Errors
/// Returns an error when the GPU fails.
async fn frame(
    scene: &Scene,
    renderer: &OpenDefocusRenderer,
    options: &Options,
    t: f32,
) -> Result<Array3<f32>> {
    let [width, height] = options.size();
    let moment = Moment::new([width, height], t);
    let camera = motion::camera(t);

    let (mut image, distance) = scene.draw(&moment, Pass::Scene)?;
    lens::photograph(
        renderer,
        &mut image,
        &distance,
        (camera.focus, t),
        options.quality,
    )
    .await?;

    // Drops hang at every distance, in front of what lies behind them. The shader draws them as blurred as they are.
    let wizard = props::WIZARD[1] - camera.place[2];
    for (pass, limit, near) in [
        (Pass::RainBefore, 0.6 * wizard, 0.45 * wizard),
        (Pass::RainBehind, wizard + 1.2, wizard),
    ] {
        let share = picture::seen_past(&distance, limit, near, camera.focus);
        picture::add_rain(&mut image, &scene.draw(&moment, pass)?.0, Some(&share));
    }
    picture::grade(&mut image, motion::logo_shown(t));

    let blur = motion::logo_blur(t);
    if blur < 0.995 {
        let mut logo = picture::logo(width, height)?;
        lens::blur_logo(renderer, &mut logo, blur, options.quality).await?;
        picture::lay_over(&mut image, &logo, blur);
    }
    picture::add_rain(&mut image, &scene.draw(&moment, Pass::RainNear)?.0, None);
    Ok(image)
}

/// Renders the frames that the command line asks for.
///
/// # Errors
/// Returns an error when an option is not understood, the GPU fails or a picture cannot be written.
#[tokio::main]
async fn main() -> Result<()> {
    let options = Options::read()?;
    std::fs::create_dir_all(&options.folder)?;
    let scene = Scene::new().await?;
    let renderer = OpenDefocusRenderer::new(&mut Settings::default()).await?;
    for number in options.frames.clone() {
        let image = frame(&scene, &renderer, &options, number as f32 / motion::FPS).await?;
        let path = options.folder.join(format!("{number:04}.png"));
        picture::save(&image, &path)?;
        println!("{}", path.display());
    }
    Ok(())
}
