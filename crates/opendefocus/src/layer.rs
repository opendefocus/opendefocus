//! The picture layers of a layered render, and the single picture that they add up to.
use crate::error::{Error, Result};
use ndarray::{Array2, Array3, Axis, Zip};

/// Most layers that one render takes.
pub const MAX_LAYERS: usize = 8;
/// Index of the alpha channel.
const ALPHA: usize = 3;
/// Coverage from which the depth of a layer stands for the pixel.
const SHOWS_ITS_DEPTH: f32 = 0.5;

/// One picture layer of a render.
#[derive(Debug, Clone)]
pub struct Layer {
    /// Premultiplied RGBA image, rows by columns by channels.
    pub image: Array3<f32>,
    /// Depth of every pixel, or its circle of confusion with direct math. Only the 2D mode does without.
    pub depth: Option<Array2<f32>>,
}

/// Puts `front` over `back`, both premultiplied RGBA.
pub(crate) fn put_over(front: &Array3<f32>, back: &mut Array3<f32>) {
    Zip::from(back.lanes_mut(Axis(2)))
        .and(front.lanes(Axis(2)))
        .for_each(|mut back, front| {
            let open = 1.0 - front[ALPHA].clamp(0.0, 1.0);
            back.zip_mut_with(&front, |back, front| *back = front + open * *back);
        });
}

/// Returns the picture that `layers`, from back to front, show without defocus, and the depth of what is seen there.
///
/// # Errors
/// Returns `InvalidDimensions` without layers, with more than [`MAX_LAYERS`], or when they are not RGBA images and
/// depth maps of one size.
pub(crate) fn flatten(layers: &[Layer]) -> Result<Layer> {
    let (back, fronts) = layers.split_first().ok_or(Error::InvalidDimensions)?;
    let (rows, columns, channels) = back.image.dim();
    let fits = |layer: &Layer| {
        layer.image.dim() == (rows, columns, channels)
            && layer
                .depth
                .as_ref()
                .is_none_or(|depth| depth.dim() == (rows, columns))
    };
    if channels != ALPHA + 1 || layers.len() > MAX_LAYERS || !layers.iter().all(fits) {
        return Err(Error::InvalidDimensions);
    }
    let mut flat = back.clone();
    for layer in fronts {
        put_over(&layer.image, &mut flat.image);
        flat.depth = match (flat.depth, &layer.depth) {
            (Some(mut depth), Some(nearer)) => {
                Zip::from(&mut depth)
                    .and(nearer)
                    .and(layer.image.index_axis(Axis(2), ALPHA))
                    .for_each(|depth, nearer, alpha| {
                        if *alpha >= SHOWS_ITS_DEPTH {
                            *depth = *nearer;
                        }
                    });
                Some(depth)
            }
            _ => None,
        };
    }
    Ok(flat)
}
