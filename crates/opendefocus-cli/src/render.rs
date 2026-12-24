//! Frame rendering for the CLI, including the striped path that renders padded bands
//! and copies back only each band's own rows, and the cancellation check.

use anyhow::{Context, Result, ensure};
use ndarray::{Array3, s};
use opendefocus::{
    Layer, OpenDefocusRenderer, abort,
    datamodel::{IVector4, Settings, render::RenderSpecs},
};
use std::time::{Duration, Instant};

/// Returns an error once the user has requested cancellation, so no output is saved.
///
/// # Errors
///
/// Returns an error with the message "Render cancelled; output was not saved" when an abort
/// has been requested.
pub fn check_cancelled() -> Result<()> {
    ensure!(
        !abort::get_aborted(),
        "Render cancelled; output was not saved"
    );
    Ok(())
}

/// The rows `top` to `bottom` of the layers of a shot, to render `y` to `end` of them.
struct Band {
    /// First row of the source context.
    top: usize,
    /// Row after the last one of the source context.
    bottom: usize,
    /// First rendered row.
    y: usize,
    /// Row after the last rendered one.
    end: usize,
}

/// Renders `band` of `layers`, listed from back to front, and returns it with its context.
///
/// # Errors
///
/// Returns an error if the renderer call fails.
async fn render_band(
    renderer: &OpenDefocusRenderer,
    settings: &Settings,
    layers: &[Layer],
    filter: Option<&Array3<f32>>,
    band: &Band,
) -> Result<(Array3<f32>, Duration)> {
    // Every padded band reads the original source, including depth.
    let rows = band.top..band.bottom;
    let mut layers: Vec<Layer> = layers
        .iter()
        .map(|layer| Layer {
            image: layer.image.slice(s![rows.clone(), .., ..]).to_owned(),
            depth: layer
                .depth
                .as_ref()
                .map(|depth| depth.slice(s![rows.clone(), ..]).to_owned()),
        })
        .collect();
    let width = layers.first().map_or(0, |layer| layer.image.dim().1) as i32;
    let specs = RenderSpecs {
        full_region: IVector4 {
            x: 0,
            y: band.top as i32,
            z: width,
            w: band.bottom as i32,
        },
        render_region: IVector4 {
            x: 0,
            y: band.y as i32,
            z: width,
            w: band.end as i32,
        },
    };
    let filter = filter.cloned();
    let call = Instant::now();
    let image = match layers.pop() {
        Some(Layer { mut image, depth }) if layers.is_empty() => {
            renderer
                .render_stripe(specs, settings.clone(), image.view_mut(), depth, filter)
                .await?;
            image
        }
        front => {
            layers.extend(front);
            renderer
                .render_layers(specs, settings.clone(), layers, filter)
                .await?
        }
    };
    Ok((image, call.elapsed()))
}

/// Renders one frame of `layers`, listed from back to front, optionally in horizontal stripes, and returns the result
/// with timings.
///
/// With `stripe_height`, each stripe is rendered from a padded band of the original layers
/// and only its own rows are copied to the output. Without it, the
/// whole frame is rendered in one call. The returned tuple is the output, the total wall
/// time, and the time spent inside renderer calls.
///
/// # Errors
///
/// Returns an error if there is no layer, cancellation is requested or any renderer call fails.
pub async fn render_frame(
    renderer: &OpenDefocusRenderer,
    settings: &Settings,
    layers: &[Layer],
    filter: Option<&Array3<f32>>,
    stripe_height: Option<u32>,
) -> Result<(Array3<f32>, Duration, Duration)> {
    let start = Instant::now();
    let (height, width, channels) = layers.first().context("Input is required")?.image.dim();
    let (step, padding) = match stripe_height {
        Some(stripe_height) => (stripe_height as usize, renderer.padding(settings) as usize),
        None => (height, 0),
    };
    let mut output = Array3::zeros((height, width, channels));
    let mut calls = Duration::ZERO;
    for y in (0..height).step_by(step) {
        check_cancelled()?;
        let end = y.saturating_add(step).min(height);
        let top = y.saturating_sub(padding);
        let band = Band {
            top,
            bottom: end.saturating_add(padding).min(height),
            y,
            end,
        };
        let (image, call) = render_band(renderer, settings, layers, filter, &band).await?;
        calls += call;
        if step == height {
            output = image;
        } else {
            let own = image.slice(s![y - top..end - top, .., ..]);
            output.slice_mut(s![y..end, .., ..]).assign(&own);
        }
    }
    check_cancelled()?;
    Ok((output, start.elapsed(), calls))
}
