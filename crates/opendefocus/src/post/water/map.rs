//! The map of the water drops as the shader reads it: the height of the water with its slopes.
use crate::error::{Error, Result};
use crate::parallel;
use crate::runners::adaptive::to_half;
use ndarray::ArrayView3;

/// Largest height that is read, far above any water, so that no slope overflows.
const LARGEST_HEIGHT: f32 = 1000.0;

/// One texel in half floats: the height, how much it grows per texel to the right and down, and how much those slopes
/// change per texel. The shader needs the slopes smooth, and half floats are too coarse to take them from the heights.
pub(crate) type Texel = [u16; 4];

/// Returns the texels of `image` (rows by columns by channels), whose first channel is the height. Values that are not a
/// number and those below zero count as dry.
///
/// # Errors
/// Returns `InvalidDimensions` for an image without pixels.
pub(crate) fn texels(image: &ArrayView3<'_, f32>) -> Result<Vec<Texel>> {
    let (height, width, channels) = image.dim();
    if height == 0 || width == 0 || channels == 0 {
        return Err(Error::InvalidDimensions);
    }
    let at = |x: usize, y: usize| {
        let value = image[[y, x, 0]];
        if value > 0.0 {
            value.min(LARGEST_HEIGHT)
        } else {
            0.0
        }
    };
    let mut texels = vec![[0; 4]; width * height];
    parallel::fill_bands(&mut texels, width, |start, texels| {
        for (index, texel) in (start..).zip(texels) {
            let (x, y) = (index % width, index / width);
            let (left, right) = (x.saturating_sub(1), (x + 1).min(width - 1));
            let (up, down) = (y.saturating_sub(1), (y + 1).min(height - 1));
            let middle = at(x, y);
            let slope = [
                0.5 * (at(right, y) - at(left, y)),
                0.5 * (at(x, down) - at(x, up)),
            ];
            let along = at(right, y) - 2.0 * middle + at(left, y);
            let across = at(x, down) - 2.0 * middle + at(x, up);
            let twist = 0.25 * (at(right, down) - at(left, down) - at(right, up) + at(left, up));
            let curve = (f32::midpoint(along * along, across * across) + twist * twist).sqrt();
            *texel = [middle, slope[0], slope[1], curve].map(to_half);
        }
    });
    Ok(texels)
}

#[cfg(test)]
/// Tests for the texels of the map.
mod tests {
    use super::*;
    use ndarray::Array3;

    /// A plane has its slopes everywhere inside and no curve; its own values are the heights.
    #[test]
    fn a_plane_has_even_slopes() {
        let image = Array3::from_shape_fn((8, 6, 2), |(y, x, _)| 0.25 * x as f32 + 0.5 * y as f32);
        let texels = texels(&image.view()).unwrap();
        assert_eq!(texels.len(), 48);
        assert_eq!(texels[2 * 6 + 3], [1.75, 0.25, 0.5, 0.0].map(to_half));
    }

    /// Bad values are dry glass, and an image without pixels is refused.
    #[test]
    fn bad_values_are_dry() {
        let image = Array3::from_shape_vec((1, 3, 1), vec![f32::NAN, -2.0, f32::NEG_INFINITY]);
        let dry = texels(&image.unwrap().view()).unwrap();
        assert!(dry.iter().flatten().all(|value| *value == 0));
        let empty = Array3::<f32>::zeros((0, 3, 1));
        assert!(matches!(
            texels(&empty.view()),
            Err(Error::InvalidDimensions)
        ));
    }
}
