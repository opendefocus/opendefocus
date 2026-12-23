//! Aperture image of scattered highlights, sampled as the gather samples its aperture texture: trilinear between mip
//! levels with clamped edges.
use crate::renders::resize::MipmapBuffer;
use ndarray::Array3;

/// The mip levels of a frame's aperture image, finest first, each height by width by RGBA.
pub(in crate::worker::adaptive_render) struct Aperture {
    /// Mip levels, finest first, in standard layout.
    levels: Vec<Array3<f32>>,
}

/// Returns the bilinear sample of `level` at `uv`, with texel centres at half-integers and clamped edges.
fn bilinear(level: &Array3<f32>, uv: [f32; 2]) -> [f32; 4] {
    let (height, width, _) = level.dim();
    let x = uv[0] * width as f32 - 0.5;
    let y = uv[1] * height as f32 - 0.5;
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let clamp = |value: f32, size: usize| (value.max(0.0) as usize).min(size - 1);
    let columns = [clamp(x0, width), clamp(x0 + 1.0, width)];
    let rows = [clamp(y0, height), clamp(y0 + 1.0, height)];
    let texels = level.as_slice().unwrap_or_default().as_chunks::<4>().0;
    let mut result = [0.0; 4];
    for (row, row_weight) in rows.into_iter().zip([1.0 - fy, fy]) {
        for (column, column_weight) in columns.into_iter().zip([1.0 - fx, fx]) {
            let weight = row_weight * column_weight;
            for (value, texel) in result.iter_mut().zip(texels[row * width + column]) {
                *value += texel * weight;
            }
        }
    }
    result
}

impl Aperture {
    /// Copies the levels of `mips`, the aperture the gather samples.
    pub(in crate::worker::adaptive_render) fn new(mips: &MipmapBuffer) -> Self {
        Self {
            levels: mips
                .get_images_view()
                .into_iter()
                .map(|level| level.as_standard_layout().into_owned())
                .collect(),
        }
    }

    /// Returns the RGBA sample at `uv` (x, y in 0 to 1) and mip level `lod`, blending the two nearest levels.
    pub(super) fn sample(&self, uv: [f32; 2], lod: f32) -> [f32; 4] {
        let last = self.levels.len() - 1;
        let lod = lod.clamp(0.0, last as f32);
        let lower = lod.floor() as usize;
        let fine = bilinear(&self.levels[lower], uv);
        let blend = lod - lower as f32;
        if blend <= 0.0 || lower == last {
            return fine;
        }
        let coarse = bilinear(&self.levels[lower + 1], uv);
        std::array::from_fn(|channel| fine[channel] + (coarse[channel] - fine[channel]) * blend)
    }
}

#[cfg(test)]
/// Tests for aperture sampling.
mod tests {
    use super::*;

    #[test]
    /// A texel centre returns its texel, and a level between two blends them.
    fn samples_texels_and_blends_levels() {
        let mut fine = Array3::zeros((2, 2, 4));
        fine[[0, 1, 0]] = 1.0;
        let coarse = Array3::from_elem((1, 1, 4), 0.5);
        let aperture = Aperture {
            levels: vec![fine, coarse],
        };
        assert!((aperture.sample([0.75, 0.25], 0.0)[0] - 1.0).abs() < 1.0e-6);
        assert!((aperture.sample([0.25, 0.25], 0.0)[0]).abs() < 1.0e-6);
        assert!((aperture.sample([0.75, 0.25], 0.5)[0] - 0.75).abs() < 1.0e-6);
        assert!((aperture.sample([0.75, 0.25], 7.0)[0] - 0.5).abs() < 1.0e-6);
    }
}
