//! Host-side planning of the post effects: the lateral chromatic aberration, which scatter passes run, how many pyramid levels the halo needs, how far the
//! halo reaches, and the soft threshold that bloom applies. The convolution itself runs on the GPU.
use crate::datamodel::{Settings, render::ResultMode};

/// Most pyramid levels a halo uses; the coarsest texel is then 1024 pixels wide.
pub(crate) const MAX_LEVELS: u32 = 10;
/// Radius, in coarsest texels, at which the halo kernel has fallen below 1e-4 of its peak. Measured on the GPU by
/// `hardware_halo_is_normalised_and_negligible_beyond_its_reach`.
const SUPPORT_TEXELS: u32 = 4;
/// Smallest halo radius in pixels. A smaller radius is a single pyramid level.
const MIN_RADIUS: f32 = 2.0;
#[cfg(feature = "wgpu")]
/// Width of the soft knee on either side of the bloom threshold, as a share of the threshold.
pub(crate) const BLOOM_KNEE: f32 = 0.5;
/// Rec. 709 luminance weights of linear RGB.
#[cfg(test)]
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
/// Keeps the knee division finite when the knee is zero.
#[cfg(test)]
const KNEE_EPSILON: f32 = 1.0e-5;

/// Pixels beyond the nearest 2x2 texels that the Catmull-Rom resample reads.
const CUBIC_REACH: u32 = 2;

/// Lateral chromatic aberration planned for a frame: red and blue sample the image at a radially scaled position about
/// the lens centre, in the physical (pixel aspect corrected) distances the other lens effects use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Aberration {
    /// Share of the frame diagonal that red and blue are apart at the corner, signed.
    pub(crate) amount: f32,
    /// Exponent of the growth with field height.
    pub(crate) gamma: f32,
    /// Lens centre in full-frame pixels, where the pixel centre of column `x` is `x + 0.5`.
    pub(crate) centre: [f32; 2],
    /// Frame size in pixels.
    pub(crate) resolution: [f32; 2],
    /// Factors from pixel offsets (x, y) to physical offsets, at least 1.
    pub(crate) aspect: [f32; 2],
}

impl Aberration {
    /// Plans the effect for `settings`, or `None` when it is off, moves nothing, or the render is a setup overlay.
    pub(crate) fn new(settings: &Settings) -> Option<Self> {
        let lateral = &settings.post.lateral_chromatic_aberration;
        if !lateral.enable || lateral.amount == 0.0 || !post_applies(settings) {
            return None;
        }
        let resolution = &settings.render.resolution;
        let (width, height) = (resolution.x as f32, resolution.y as f32);
        let centre = &settings.render.center;
        let pixel_aspect = settings.defocus.circle_of_confusion.pixel_aspect;
        Some(Self {
            amount: lateral.amount,
            gamma: lateral.gamma,
            // A zero centre means the frame centre, as the hosts and the CLI default it.
            centre: if centre.x == 0.0 && centre.y == 0.0 {
                [width * 0.5, height * 0.5]
            } else {
                [centre.x, centre.y]
            },
            resolution: [width, height],
            aspect: [pixel_aspect.max(1.0), (1.0 / pixel_aspect).max(1.0)],
        })
    }

    /// Physical distance from the lens centre of the farthest frame corner.
    fn farthest_corner(&self) -> f32 {
        let far = |centre: f32, size: f32, aspect: f32| centre.max(size - centre) * aspect;
        far(self.centre[0], self.resolution[0], self.aspect[0]).hypot(far(
            self.centre[1],
            self.resolution[1],
            self.aspect[1],
        ))
    }

    /// Half the physical frame diagonal: the field height of 1.
    pub(crate) fn half_diagonal(&self) -> f32 {
        (self.resolution[0] * self.aspect[0]).hypot(self.resolution[1] * self.aspect[1]) * 0.5
    }

    /// Radial shift in physical pixels of red at field height `height` (distance from the centre over
    /// [`Self::half_diagonal`]); blue shifts by the negative, green not at all.
    pub(crate) fn shift(&self, height: f32) -> f32 {
        self.amount * self.half_diagonal() * height.powf(self.gamma)
    }

    /// Pixels around a pixel that the resample reads: the largest shift in the frame plus the cubic's taps.
    pub(crate) fn reach(&self) -> u32 {
        let corner = self.farthest_corner() / self.half_diagonal();
        self.shift(corner).abs().ceil() as u32 + CUBIC_REACH
    }
}

/// Returns whether the post effects apply to this render: not the bokeh filter preview or the focal plane overlay.
fn post_applies(settings: &Settings) -> bool {
    !crate::is_bokeh_filter_preview(settings)
        && settings.render.result_mode() != ResultMode::FocalPlaneSetup
}

/// What a scatter pass scatters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Scatter {
    /// All light: `out = (1 - amount) * image + amount * halo(image)`.
    All,
    /// The light above `threshold`: `out = image - amount * H + amount * halo(H)`.
    Highlights {
        /// Luminance above which light scatters.
        threshold: f32,
    },
}

/// One scatter pass: a share of the light moves into a wide halo of geometrically growing Gaussian-like levels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ScatterPass {
    /// Which light scatters.
    pub(crate) scatter: Scatter,
    /// Share of the scattered light that moves into the halo, 0 to 1.
    pub(crate) amount: f32,
    /// Number of pyramid levels, 1 to [`MAX_LEVELS`].
    pub(crate) levels: u32,
    /// Weight of the coarsest level in 0 to 1, which makes the halo radius continuous in `size`.
    pub(crate) top_share: f32,
}

impl ScatterPass {
    /// Builds a pass whose halo radius is `size` times the frame `width`.
    pub(crate) fn new(scatter: Scatter, amount: f32, size: f32, width: u32) -> Self {
        let radius = (size * width as f32).max(MIN_RADIUS);
        let octaves = radius.log2();
        let levels = (octaves.ceil() as u32).clamp(1, MAX_LEVELS);
        let top_share = (octaves - (levels - 1) as f32).clamp(0.0, 1.0);
        Self {
            scatter,
            amount,
            levels,
            top_share,
        }
    }

    #[cfg(feature = "wgpu")]
    /// Weight of pyramid level `level` (1 is the finest) in the halo. Every level but the last weighs the same, which
    /// gives equal energy per octave like a real glare; the weights add up to 1.
    pub(crate) fn weight(&self, level: u32) -> f32 {
        let full_levels = (self.levels - 1) as f32;
        let total = full_levels + self.top_share;
        if level == self.levels {
            self.top_share / total
        } else {
            1.0 / total
        }
    }

    /// Edge in pixels of the coarsest texel.
    pub(crate) fn top_texel(&self) -> u32 {
        1 << self.levels
    }

    /// Pixels around a pixel that the halo reads: the kernel is negligible beyond this.
    pub(crate) fn reach(&self) -> u32 {
        // shortcut: light further away than SUPPORT_TEXELS coarsest texels is not scattered, which loses under 1e-4 of the peak kernel value per pixel; widen the support if a visible edge shows.
        SUPPORT_TEXELS * self.top_texel()
    }
}

/// Returns the scatter passes that `settings` enable, in the order they run. Passes that move no light are left out.
pub(crate) fn scatter_passes(settings: &Settings) -> Vec<ScatterPass> {
    if !post_applies(settings) {
        return Vec::new();
    }
    let width = settings.render.resolution.x;
    let diffusion = &settings.post.diffusion;
    let bloom = &settings.post.bloom;
    let mut passes = Vec::new();
    if diffusion.enable && diffusion.amount > 0.0 && diffusion.size > 0.0 {
        passes.push(ScatterPass::new(
            Scatter::All,
            diffusion.amount,
            diffusion.size,
            width,
        ));
    }
    if bloom.enable && bloom.amount > 0.0 && bloom.size > 0.0 {
        let scatter = Scatter::Highlights {
            threshold: bloom.threshold.max(0.0),
        };
        passes.push(ScatterPass::new(scatter, bloom.amount, bloom.size, width));
    }
    passes
}

/// Edge in pixels that a widened render region aligns to, so that every pyramid level lines up with the global grid.
pub(crate) fn alignment(passes: &[ScatterPass]) -> u32 {
    passes.iter().map(ScatterPass::top_texel).max().unwrap_or(1)
}

/// Pixels around a requested region that the passes need rendered: each pass reads its reach, one after the other,
/// and the region start aligns down to the coarsest texel.
pub(crate) fn halo_margin(passes: &[ScatterPass]) -> u32 {
    passes.iter().map(ScatterPass::reach).sum::<u32>() + alignment(passes)
}

/// Extra source context in pixels that a caller must supply around a region for these settings: the resample's reach
/// and the halo margin.
pub(crate) fn extra_padding(settings: &Settings) -> u32 {
    let passes = scatter_passes(settings);
    let halo = if passes.is_empty() {
        0
    } else {
        halo_margin(&passes)
    };
    halo + Aberration::new(settings).map_or(0, |aberration| aberration.reach())
}

#[cfg(test)]
/// Returns the share of a pixel with linear RGB luminance `luma` that bloom scatters: 0 below the knee, rising
/// smoothly across it and then as `(luma - threshold) / luma`. The shader repeats this formula.
pub(crate) fn highlight_share(luma: f32, threshold: f32) -> f32 {
    if luma <= 0.0 {
        return 0.0;
    }
    let knee = threshold * BLOOM_KNEE;
    let soft = (luma - threshold + knee).clamp(0.0, 2.0 * knee);
    let scattered = (soft * soft / (4.0 * knee + KNEE_EPSILON)).max(luma - threshold);
    (scattered / luma).min(1.0)
}

/// Rec. 709 luminance of linear RGB.
#[cfg(test)]
pub(crate) fn luminance(rgb: [f32; 3]) -> f32 {
    rgb.iter()
        .zip(LUMA)
        .map(|(value, weight)| value * weight)
        .sum()
}

#[cfg(test)]
/// Tests for the halo planning and the soft threshold.
mod tests;
