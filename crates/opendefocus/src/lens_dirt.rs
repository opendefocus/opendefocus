//! Mip chain of the dirt on the front glass, with how much the dirt varies inside every texel.
use crate::error::{Error, Result};
use ndarray::ArrayView3;

/// Longest side in texels that the renderer keeps; a disc hardly shows more.
const LONGEST_SIDE: usize = 2048;

/// Transmission of red, green and blue, and the largest standard deviation of the three inside the texel.
type Texel = [f32; 4];

/// The dirt image at every size down to one texel along its shorter side.
#[derive(Debug, PartialEq)]
pub(crate) struct DirtLevels {
    /// Width and height of the first level in texels.
    pub(crate) size: [usize; 2],
    /// Texels of every level, row by row; each has half the width and height of the one before, rounded down.
    pub(crate) levels: Vec<Vec<Texel>>,
}

/// Mean and mean square per colour of the first level's texels inside one texel.
#[derive(Clone, Copy)]
struct Moments([[f32; 2]; 3]);

impl Moments {
    /// Returns the moments of one pixel of the image: its first channel for a grey image, otherwise its colour. Values
    /// that no glass has are limited to 0 to 1, and one that is not a number counts as clean glass.
    fn of(pixel: &[f32]) -> Self {
        let transmission = |channel: usize| {
            let value = if pixel.len() < 3 {
                pixel[0]
            } else {
                pixel[channel]
            };
            if value.is_nan() {
                1.0
            } else {
                value.clamp(0.0, 1.0)
            }
        };
        Self([0, 1, 2].map(|channel| {
            let value = transmission(channel);
            [value, value * value]
        }))
    }

    /// Returns the moments of the four texels together.
    fn mean(four: [Self; 4]) -> Self {
        Self([0, 1, 2].map(|channel| {
            [0, 1].map(|moment| four.iter().map(|one| one.0[channel][moment]).sum::<f32>() / 4.0)
        }))
    }

    /// Returns the texel that the gather samples.
    fn texel(self) -> Texel {
        let deviation = |[mean, square]: [f32; 2]| (square - mean * mean).max(0.0).sqrt();
        let [red, green, blue] = self.0;
        let most = deviation(red).max(deviation(green)).max(deviation(blue));
        [red[0], green[0], blue[0], most]
    }
}

impl DirtLevels {
    /// Builds the chain of `image`, rows by columns by channels: one or two channels are grey, the first three are
    /// colour. White passes the light and black blocks it.
    ///
    /// # Errors
    /// Returns `InvalidDimensions` for an image without pixels or channels.
    pub(crate) fn new(image: &ArrayView3<'_, f32>) -> Result<Self> {
        let (mut height, mut width, channels) = image.dim();
        if height == 0 || width == 0 || channels == 0 {
            return Err(Error::InvalidDimensions);
        }
        let image = image.as_standard_layout();
        let values = image.as_slice().ok_or(Error::NonContiguousArray)?;
        let mut moments: Vec<Moments> = values.chunks_exact(channels).map(Moments::of).collect();
        let mut size = None;
        let mut levels = Vec::new();
        loop {
            if width.max(height) <= LONGEST_SIDE {
                size.get_or_insert([width, height]);
                levels.push(moments.iter().map(|one| one.texel()).collect());
            }
            if width == 1 || height == 1 {
                break;
            }
            let row = width;
            (width, height) = (width / 2, height / 2);
            moments = (0..width * height)
                .map(|index| {
                    let first = index / width * 2 * row + index % width * 2;
                    Moments::mean(
                        [first, first + 1, first + row, first + row + 1].map(|at| moments[at]),
                    )
                })
                .collect();
        }
        // A long image that is only a pixel or so high runs out of rows before it is short enough.
        let size = size.ok_or(Error::InvalidDimensions)?;
        Ok(Self { size, levels })
    }
}

/// Tests for the chain of the dirt image.
#[cfg(test)]
mod tests {
    use super::*;
    use ndarray::Array3;

    /// Every level halves the one before, and a texel holds the mean and the deviation of all it covers.
    #[test]
    fn levels_hold_the_mean_and_the_deviation() {
        let image = Array3::from_shape_fn(
            (4, 8, 3),
            |(_, x, channel)| {
                if channel == 1 && x < 2 { 0.0 } else { 1.0 }
            },
        );
        let dirt = DirtLevels::new(&image.view()).unwrap();
        assert_eq!(dirt.size, [8, 4]);
        assert_eq!(
            dirt.levels.iter().map(Vec::len).collect::<Vec<_>>(),
            [32, 8, 2]
        );
        assert_eq!(dirt.levels[1][0], [1.0, 0.0, 1.0, 0.0]);
        assert_eq!(dirt.levels[2][0], [1.0, 0.5, 1.0, 0.5]);
        assert_eq!(dirt.levels[2][1], [1.0, 1.0, 1.0, 0.0]);
    }

    /// Grey images dim every colour alike, and values that no glass has are limited.
    #[test]
    fn grey_and_impossible_values_are_understood() {
        let image = Array3::from_shape_vec((1, 4, 1), vec![0.25, -1.0, 7.0, f32::NAN]).unwrap();
        let dirt = DirtLevels::new(&image.view()).unwrap();
        let reds: Vec<f32> = dirt.levels[0].iter().map(|texel| texel[0]).collect();
        assert_eq!(reds, [0.25, 0.0, 1.0, 1.0]);
        assert_eq!(dirt.levels[0][0], [0.25, 0.25, 0.25, 0.0]);
    }

    /// A very large image keeps the size that a disc can show, and one without pixels is refused.
    #[test]
    fn the_size_is_limited() {
        let dirt = DirtLevels::new(&Array3::<f32>::ones((3, 4100, 1)).view());
        assert!(matches!(dirt, Err(Error::InvalidDimensions)));
        let dirt = DirtLevels::new(&Array3::<f32>::ones((16, 4100, 1)).view()).unwrap();
        assert_eq!(dirt.size, [1025, 4]);
        let empty = Array3::<f32>::ones((0, 4, 1));
        assert!(matches!(
            DirtLevels::new(&empty.view()),
            Err(Error::InvalidDimensions)
        ));
    }
}
