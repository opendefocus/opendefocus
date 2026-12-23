//! Subpixel focus resolution: removes thin crossing artifacts from prepared layers without softening focused surfaces.
use super::AdaptiveLayerPixel;
#[cfg(test)]
use super::PreparedLayers;
use ndarray::Array3;

/// `CoC` one pixel from a crossing above which its focused band is too narrow to resolve: the disc then reaches the
/// visible blur of 0.75 px within half a pixel, inside the footprint of the crossing's own pixel.
const NARROW_BAND_COC: f32 = 1.5;
/// Largest `CoC` magnitude of the pixel at a crossing.
const FOCUSED_COC: f32 = 0.25;
/// Smallest near coverage of the pixel at a crossing.
const FOCUSED_COVERAGE: f32 = 0.999;
/// Pixels on both sides of a crossing whose footprint is reconstructed.
const REPAIR_REACH: usize = 4;
/// Bits of a pixel in the packed result of [`focus_crossing_axes`].
pub(crate) const CROSSING_BITS_PER_PIXEL: usize = 4;
/// A focus band too narrow to resolve crosses the pixel along x.
const CROSSES_X: u32 = 1;
/// A focus band too narrow to resolve crosses the pixel along y.
const CROSSES_Y: u32 = 2;
/// The band along y is the narrower one.
const NARROWER_Y: u32 = 4;

#[cfg(test)]
impl PreparedLayers {
    /// Resolve focus bands narrower than one pixel after either CPU or GPU
    /// gathering. Focused surfaces with a focused neighbor remain sharp.
    pub(crate) fn resolve_subpixel_focus(&self, output: &mut Array3<f32>) {
        super::LayerSummary::of(self, glam::UVec2::ZERO, f32::INFINITY)
            .resolve_subpixel_focus(output, |_, _| true);
    }

    /// Return a source copy with mixed RGB removed from prepared foreground
    /// silhouette pixels. `near_rgba` is coverage-premultiplied, so dividing by
    /// `near_valid` recovers the prepared foreground color used by both gathers.
    pub(crate) fn decontaminated_source(&self, source: &Array3<f32>) -> Option<Array3<f32>> {
        let needs_correction = |index: &usize| {
            let pixel = &self.pixels[*index];
            let coverage = pixel.near_valid;
            let (y, x) = (index / self.width, index % self.width);
            #[allow(
                clippy::float_cmp,
                reason = "exact equality decides whether a pixel needs correction; a tolerance would change which pixels are rewritten"
            )]
            let differs = || {
                (0..4).any(|channel| source[[y, x, channel]] != pixel.near_rgba[channel] / coverage)
            };
            coverage > 0.0 && (coverage < 1.0 || differs())
        };
        let mut corrected = None;
        let bands = crate::parallel::map_bands(self.pixels.len(), self.width, |band| {
            band.filter(needs_correction).collect::<Vec<_>>()
        });
        for index in bands.into_iter().flatten() {
            let pixel = &self.pixels[index];
            let (y, x) = (index / self.width, index % self.width);
            let corrected = corrected.get_or_insert_with(|| source.clone());
            for channel in 0..4 {
                corrected[[y, x, channel]] = pixel.near_rgba[channel] / pixel.near_valid;
            }
        }
        corrected
    }
}

/// Returns the axes along which a focus band too narrow to resolve crosses the pixel at `position` of a frame of `size`
/// pixels, [`CROSSES_X`] and [`CROSSES_Y`], and [`NARROWER_Y`]. `pixel_at` returns the prepared pixel at `(x, y)`.
///
/// Opposite signs on both sides distinguish a focus ramp from an object contour. A gentle side is a real focused band;
/// reconstructing it interpolates across sharp detail and leaves streaks.
// shortcut: linear focus bands; use subpixel CoC samples if curved ramps still alias.
pub(super) fn focus_crossing_axes(
    size: [usize; 2],
    pixel_at: impl Fn(usize, usize) -> AdaptiveLayerPixel,
    position: [usize; 2],
) -> u32 {
    let coc_at = |[x, y]: [usize; 2]| {
        let pixel = pixel_at(x, y);
        if pixel.near_valid > 0.0 {
            pixel.near_coc
        } else {
            pixel.far_coc
        }
    };
    let pixel = pixel_at(position[0], position[1]);
    if pixel.near_valid < FOCUSED_COVERAGE || pixel.near_coc.abs() > FOCUSED_COC {
        return 0;
    }
    let center = coc_at(position).abs();
    // CoC beside the pixel on the side that blurs least, zero without a narrow band along the axis.
    let [along_x, along_y] = [0, 1].map(|axis| {
        if position[axis] < REPAIR_REACH || position[axis] + REPAIR_REACH >= size[axis] {
            return 0.0;
        }
        let sides = |step: usize| {
            let (mut before, mut after) = (position, position);
            before[axis] -= step;
            after[axis] += step;
            [coc_at(before), coc_at(after)]
        };
        let [before, after] = sides(1);
        let least = before.abs().min(after.abs());
        if before * after >= 0.0 || center >= least || least <= NARROW_BAND_COC {
            return 0.0;
        }
        // Do not reach across a nearby focused surface or another depth boundary.
        let continues = (2..=REPAIR_REACH).all(|step| {
            let [far_before, far_after] = sides(step);
            far_before * before > 0.0 && far_after * after > 0.0
        });
        if continues { least } else { 0.0 }
    });
    let flag = |set: bool, bit: u32| if set { bit } else { 0 };
    flag(along_x > 0.0, CROSSES_X)
        | flag(along_y > 0.0, CROSSES_Y)
        | flag(along_y > along_x, NARROWER_Y)
}

/// Resolves the narrow focus bands of a frame of `size` pixels in `output`, its region from `origin` on, reading the
/// prepared pixels through `pixel_at`. Streamed callers can read neighbouring prepared cores without a full-frame copy.
pub(crate) fn resolve_subpixel_focus_with(
    size: [usize; 2],
    origin: [usize; 2],
    pixel_at: impl Fn(usize, usize) -> AdaptiveLayerPixel + Sync,
    output: &mut Array3<f32>,
) {
    let axes = |x: usize, y: usize| focus_crossing_axes(size, &pixel_at, [x, y]);
    repair_crossings(size, origin, axes, |_, _| true, output);
}

/// Reconstructs the footprint of every crossing that `axes_at` reports for a pixel `(x, y)` of a frame of `size` pixels
/// in `output`, the region of the frame from `origin` on, whose pixels hold a gathered value where `written`. A crossing
/// that would read a pixel outside the output or an unwritten one stays as it is.
pub(super) fn repair_crossings(
    size: [usize; 2],
    origin: [usize; 2],
    axes_at: impl Fn(usize, usize) -> u32 + Sync,
    written: impl Fn(usize, usize) -> bool + Sync,
    output: &mut Array3<f32>,
) {
    let (height, width, channels) = output.dim();
    if channels < 4
        || size.contains(&0)
        || origin[0].saturating_add(width) > size[0]
        || origin[1].saturating_add(height) > size[1]
    {
        return;
    }
    // Rows are scanned in bands at the same time; each band only reads the output.
    let gathered = output.view();
    let bands = crate::parallel::map_bands(height * width, width, |band| {
        let mut corrections = Vec::new();
        for index in band {
            let (y, x) = (index / width, index % width);
            let axes = axes_at(origin[0] + x, origin[1] + y);
            if axes & (CROSSES_X | CROSSES_Y) == 0 || !written(x, y) {
                continue;
            }
            let readable = |flag: u32, (dx, dy): (usize, usize)| {
                axes & flag != 0
                    && x >= REPAIR_REACH * dx
                    && y >= REPAIR_REACH * dy
                    && x + REPAIR_REACH * dx < width
                    && y + REPAIR_REACH * dy < height
                    && written(x - REPAIR_REACH * dx, y - REPAIR_REACH * dy)
                    && written(x + REPAIR_REACH * dx, y + REPAIR_REACH * dy)
            };
            let along_x = readable(CROSSES_X, (1, 0));
            let along_y = readable(CROSSES_Y, (0, 1));
            let (dx, dy) = match (along_x, along_y) {
                (false, false) => continue,
                (true, true) if axes & NARROWER_Y != 0 => (0, 1),
                (true, _) => (1, 0),
                (false, true) => (0, 1),
            };
            // Layer preparation and bilinear filtering spread the isolated
            // column into its neighbors. Reconstruct that footprint too;
            // retaining sharp source color leaves a visible residual ridge.
            for step in 1..2 * REPAIR_REACH {
                let px = x - REPAIR_REACH * dx + step * dx;
                let py = y - REPAIR_REACH * dy + step * dy;
                let t = step as f32 / 8.0;
                let weight = (step.min(2 * REPAIR_REACH - step) as f32 * 0.5).min(1.0);
                let rgba = std::array::from_fn::<_, 4, _>(|channel| {
                    let reconstructed = gathered
                        [[y - REPAIR_REACH * dy, x - REPAIR_REACH * dx, channel]]
                        * (1.0 - t)
                        + gathered[[y + REPAIR_REACH * dy, x + REPAIR_REACH * dx, channel]] * t;
                    gathered[[py, px, channel]] * (1.0 - weight) + reconstructed * weight
                });
                corrections.push((px, py, rgba));
            }
        }
        corrections
    });
    // Read every neighbor before writing so vertical/horizontal scans agree.
    for (x, y, rgba) in bands.into_iter().flatten() {
        for channel in 0..4 {
            output[[y, x, channel]] = rgba[channel];
        }
    }
}
