//! Hardware tests of the steps from a draft to the final picture: that nothing moves between them, that tiles add up to
//! the whole render, that a render stops soon, and how long each step takes.

use super::super::*;
use opendefocus::datamodel::render::{FilterMode, Quality};
use std::fmt::Write;

/// Sets one lens effect.
type SetUp = fn(&mut Settings);
/// Effects whose steps are compared and timed.
const EFFECTS: [(&str, SetUp); 8] = [
    ("disc", |_| {}),
    ("blades", |settings| {
        settings.render.filter.set_mode(FilterMode::BokehCreator);
    }),
    ("catseye", |settings| {
        settings.non_uniform.catseye.enable = true;
    }),
    ("axial", |settings| {
        settings.non_uniform.axial_aberration.enable = true;
    }),
    ("coma", |settings| {
        settings.non_uniform.coma.enable = true;
        settings.non_uniform.coma.amount = 0.5;
    }),
    ("astigmatism", |settings| {
        settings.non_uniform.astigmatism.enable = true;
    }),
    ("shimmer", |settings| {
        settings.non_uniform.shimmer.enable = true;
    }),
    ("bloom", |settings| {
        settings.post.bloom.enable = true;
    }),
];
/// Largest move of the picture between a step and Accurate, in pixels of the full size.
const LARGEST_SHIFT: f64 = 0.25;
/// Largest relative change in brightness between a step and Accurate.
const LARGEST_GAIN: f64 = 0.005;

/// Returns a processor with the scene of glossy spheres, `enlarged` times, and its settings.
async fn scene(enlarged: usize) -> Result<(Processor, Settings)> {
    let sample = crate::samples::SAMPLES
        .iter()
        .find(|sample| sample.name.starts_with("Glossy"))
        .context("the scene is bundled")?;
    let mut processor = Processor::default();
    processor.process(Job::Sample(sample)).await?;
    let mut settings = crate::evaluation_settings();
    settings.defocus.set_defocus_mode(DefocusMode::Depth);
    sample.lens.context("the scene has a lens")?(&mut settings);
    if enlarged > 1 {
        let image = processor.image.take().context("an image")?;
        let depth = processor.depth.take().context("a depth")?;
        let (height, width, channels) = image.dim();
        let size = (height * enlarged, width * enlarged);
        processor.image = Some(Array3::from_shape_fn(
            (size.0, size.1, channels),
            |(y, x, channel)| image[[y / enlarged, x / enlarged, channel]],
        ));
        processor.depth = Some(Array2::from_shape_fn(size, |(y, x)| {
            depth[[y / enlarged, x / enlarged]]
        }));
        let coc = &mut settings.defocus.circle_of_confusion;
        coc.size *= enlarged as f32;
        coc.max_size *= enlarged as f32;
    }
    let (height, width, _) = processor.image.as_ref().context("an image")?.dim();
    settings.render.center.x = width as f32 * 0.5;
    settings.render.center.y = height as f32 * 0.5;
    Ok((processor, settings))
}

/// Renders `pass` in `quality` and returns the picture, put together from its parts, and the time until the last part.
async fn picture(
    processor: &mut Processor,
    settings: &Settings,
    quality: Quality,
    pass: Pass,
) -> Result<(ColorImage, Duration)> {
    let mut settings = settings.clone();
    settings.render.set_quality(quality);
    let mut parts = Vec::new();
    let start = Instant::now();
    let job = Job::Render {
        settings,
        region: None,
        pass,
    };
    let last = processor
        .process_with_updates(job, |part| {
            parts.push(part);
            Ok(())
        })
        .await?;
    let elapsed = start.elapsed();
    parts.push(last);
    let mut parts = parts.into_iter().filter_map(|part| match part {
        Output::Render(part) => Some(part),
        _ => None,
    });
    let first = parts.next().context("a render")?;
    if first.progress >= 1.0 {
        return Ok((first.preview, elapsed));
    }
    let size = [first.requested.z as usize, first.requested.w as usize];
    let mut pixels = vec![eframe::egui::Color32::TRANSPARENT; size[0] * size[1]];
    for part in std::iter::once(first).chain(parts) {
        let width = part.preview.resolution()[0];
        for (row, line) in part.preview.pixels().chunks(width).enumerate() {
            let start = (part.region.y as usize + row) * size[0] + part.region.x as usize;
            pixels[start..start + width].copy_from_slice(line);
        }
    }
    Ok((ColorImage::new(size, pixels), elapsed))
}

/// Returns the green channel of `image`, averaged over blocks of `factor` pixels.
fn reduced(image: &ColorImage, factor: usize) -> Array2<f64> {
    let [width, height] = image.resolution();
    let mut out = Array2::zeros((height / factor, width / factor));
    for ((y, x), value) in out.indexed_iter_mut() {
        for (dy, dx) in (0..factor * factor).map(|index| (index / factor, index % factor)) {
            let pixel = image.pixels()[(y * factor + dy) * width + x * factor + dx];
            *value += f64::from(pixel.g()) / (factor * factor) as f64;
        }
    }
    out
}

/// Returns how far `picture` lies from `target` along both axes, in pixels, by least squares on the slopes of `target`,
/// and how much brighter it is, as a share.
fn compare(picture: &Array2<f64>, target: &Array2<f64>) -> ([f64; 2], f64) {
    let (height, width) = target.dim();
    let mut slopes = [0.0; 3];
    let mut products = [0.0; 2];
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            let along_x = (target[[y, x + 1]] - target[[y, x - 1]]) * 0.5;
            let along_y = (target[[y + 1, x]] - target[[y - 1, x]]) * 0.5;
            let difference = target[[y, x]] - picture[[y, x]];
            slopes[0] += along_x * along_x;
            slopes[1] += along_y * along_y;
            slopes[2] += along_x * along_y;
            products[0] += along_x * difference;
            products[1] += along_y * difference;
        }
    }
    let [xx, yy, xy] = slopes;
    let determinant = xx * yy - xy * xy;
    let shift = [
        (yy * products[0] - xy * products[1]) / determinant,
        (xx * products[1] - xy * products[0]) / determinant,
    ];
    (shift, picture.sum() / target.sum() - 1.0)
}

/// Checks that no step moves the picture or changes its brightness visibly, for a plain disc and for every effect.
#[test]
#[ignore = "requires a WGPU adapter; run with the shared validation lock"]
fn hardware_steps_do_not_move_or_brighten_the_picture() -> Result<()> {
    tokio::runtime::Runtime::new()?.block_on(async {
        let (mut processor, base) = scene(1).await?;
        for (name, set_up) in EFFECTS {
            let mut settings = base.clone();
            set_up(&mut settings);
            let accurate = Pass::Tiles { from: [960, 540] };
            let (target, _) =
                picture(&mut processor, &settings, Quality::Accurate, accurate).await?;
            for factor in [1, 2, 4] {
                let pass = match factor {
                    1 => Pass::Whole,
                    factor => Pass::Draft { factor },
                };
                let (step, _) = picture(&mut processor, &settings, Quality::Unified, pass).await?;
                let (shift, gain) = compare(&reduced(&step, 1), &reduced(&target, factor));
                let shift = shift.map(|shift| shift * factor as f64);
                eprintln!("{name} 1/{factor}: shift {shift:.3?} px, brightness {gain:+.5}");
                assert!(
                    shift.iter().all(|shift| shift.abs() < LARGEST_SHIFT),
                    "{name}"
                );
                assert!(gain.abs() < LARGEST_GAIN, "{name}");
            }
        }
        Ok(())
    })
}

/// Checks that `draft` matches the whole Unified render of the image of `processor`.
async fn check_draft(processor: &mut Processor, settings: &Settings, name: &str) -> Result<()> {
    let whole = picture(processor, settings, Quality::Unified, Pass::Whole).await?;
    let pass = Pass::Draft { factor: 2 };
    let draft = picture(processor, settings, Quality::Unified, pass).await?;
    let (draft, whole) = (reduced(&draft.0, 1), reduced(&whole.0, 2));
    let (shift, gain) = compare(&draft, &whole);
    let shift = shift.map(|shift| shift * 2.0);
    let error = (&draft - &whole).mapv(f64::abs).mean().context("pixels")?;
    eprintln!(
        "{name}: shift {shift:.3?} px, brightness {gain:+.5}, mean difference {error:.2} of 255"
    );
    assert!(shift.iter().all(|shift| shift.abs() < LARGEST_SHIFT));
    assert!(gain.abs() < LARGEST_GAIN && error < 2.0);
    Ok(())
}

/// Checks that a map of the blur itself, in pixels of the full size, gives a draft that matches.
#[test]
#[ignore = "requires a WGPU adapter; run with the shared validation lock"]
fn hardware_draft_of_a_direct_map_matches() -> Result<()> {
    tokio::runtime::Runtime::new()?.block_on(async {
        let (mut processor, mut settings) = scene(1).await?;
        let coc = settings.defocus.circle_of_confusion;
        let depth = processor.depth.as_mut().context("a depth")?;
        depth.mapv_inplace(|depth| coc.max_size * (coc.focal_plane / depth - 1.0).clamp(-1.0, 1.0));
        settings.defocus.use_direct_math = true;
        check_draft(&mut processor, &settings, "direct map").await
    })
}

/// Checks that a camera, a wet lens and other effects of the whole frame give a draft that matches.
#[test]
#[ignore = "requires a WGPU adapter; run with the shared validation lock"]
fn hardware_draft_of_the_rainy_night_matches() -> Result<()> {
    tokio::runtime::Runtime::new()?.block_on(async {
        let sample = &crate::samples::SAMPLES[0];
        let mut processor = Processor::default();
        processor.process(Job::Sample(sample)).await?;
        let mut settings = crate::evaluation_settings();
        settings.defocus.set_defocus_mode(DefocusMode::Depth);
        sample.lens.context("the scene has a lens")?(&mut settings);
        settings.render.center.x = 640.0;
        settings.render.center.y = 240.0;
        check_draft(&mut processor, &settings, "rainy night").await
    })
}

/// Checks that the tiles of the last step add up to the picture of a render in one go.
#[test]
#[ignore = "requires a WGPU adapter; run with the shared validation lock"]
fn hardware_tiles_add_up_to_the_whole_render() -> Result<()> {
    tokio::runtime::Runtime::new()?.block_on(async {
        let quality = Quality::Accurate;
        for enlarged in [1, 2] {
            let (mut processor, settings) = scene(enlarged).await?;
            let whole = picture(&mut processor, &settings, quality, Pass::Whole).await?;
            let pass = Pass::Tiles { from: [300, 200] };
            let tiled = picture(&mut processor, &settings, quality, pass).await?;
            let channels = |image: &ColorImage| {
                let pixels = image.pixels().iter();
                pixels.flat_map(eframe::egui::Color32::to_array).collect::<Vec<_>>()
            };
            let (whole, tiled) = (channels(&whole.0), channels(&tiled.0));
            let steps = whole.iter().zip(&tiled).map(|(a, b)| a.abs_diff(*b));
            let mut counts = [0_usize; 256];
            steps.for_each(|step| counts[usize::from(step)] += 1);
            let other = whole.len() - counts[0];
            let beyond: usize = counts[2..].iter().sum();
            let largest = counts.iter().rposition(|&count| count > 0).unwrap_or(0);
            eprintln!(
                "{enlarged}x: {other} of {} values differ, {beyond} by more than 1, largest {largest}",
                whole.len()
            );
            assert_eq!(beyond, 0, "rounding may differ, the picture may not");
            assert!(other * 100 < whole.len());
        }
        Ok(())
    })
}

/// Prints the time of each step on the scene `enlarged` times, with drafts `factor` times smaller, for the effects
/// `names`, and the time from a change during a step to the first picture after it.
fn print_times(enlarged: usize, factor: usize, names: &[&str]) -> Result<()> {
    tokio::runtime::Runtime::new()?.block_on(async {
        let (mut processor, base) = scene(enlarged).await?;
        let from = [900 * enlarged as i32, 500 * enlarged as i32];
        let steps = [
            ("draft", Quality::Unified, Pass::Draft { factor }, 4),
            ("unified", Quality::Unified, Pass::Interruptible, 3),
            ("accurate", Quality::Accurate, Pass::Tiles { from }, 2),
        ];
        for (name, set_up) in EFFECTS.into_iter().filter(|(name, _)| names.contains(name)) {
            let mut settings = base.clone();
            set_up(&mut settings);
            let mut line = format!("{}p {name}:", enlarged * 1080);
            for (label, quality, pass, runs) in steps {
                let mut times = Vec::new();
                for _ in 0..runs {
                    times.push(picture(&mut processor, &settings, quality, pass).await?.1);
                }
                // The first one compiles shaders and makes the smaller inputs.
                let time = times.split_off(1).into_iter().max().context("a time")?;
                write!(line, " {label} {:.0} ms", time.as_secs_f64() * 1e3)?;
                if label == "draft" {
                    continue;
                }
                let change = Pass::Draft { factor: factor * 2 };
                line += " (change:";
                for share in [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9] {
                    let step = (quality, pass);
                    let after = time.mul_f64(share);
                    let wait =
                        time_to_draft(&mut processor, &settings, step, after, change).await?;
                    write!(line, " {:.0}", wait.as_secs_f64() * 1e3)?;
                }
                line += ")";
            }
            eprintln!("{line}");
        }
        Ok(())
    })
}

/// Prints the times at 1920x1080 with every effect.
#[test]
#[ignore = "measures times on a WGPU adapter; run alone with the shared validation lock"]
fn hardware_times_at_1080p() -> Result<()> {
    print_times(1, 2, &EFFECTS.map(|(name, _)| name))
}

/// Prints the times at 3840x2160 with the plain disc and the effects that take longest.
#[test]
#[ignore = "measures times on a WGPU adapter; run alone with the shared validation lock"]
fn hardware_times_at_4k() -> Result<()> {
    print_times(2, 4, &["disc", "blades", "coma", "astigmatism", "bloom"])
}

/// Starts `step`, raises the abort flag `after` a while and returns the time from then until the draft `change` is ready.
async fn time_to_draft(
    processor: &mut Processor,
    settings: &Settings,
    (quality, pass): (Quality, Pass),
    after: Duration,
    change: Pass,
) -> Result<Duration> {
    let mut stepped = settings.clone();
    stepped.render.set_quality(quality);
    let raise = std::thread::spawn(move || {
        std::thread::sleep(after);
        opendefocus::abort::set_aborted(true);
        Instant::now()
    });
    let job = Job::Render {
        settings: stepped,
        region: None,
        pass,
    };
    processor.process(job).await?;
    let changed = raise
        .join()
        .map_err(|_| anyhow::anyhow!("the timer panicked"))?;
    opendefocus::abort::set_aborted(false);
    picture(processor, settings, Quality::Unified, change).await?;
    Ok(changed.elapsed())
}
