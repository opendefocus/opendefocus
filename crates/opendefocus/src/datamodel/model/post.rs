//! Settings of the post effects that scatter light across the rendered frame: diffusion and bloom.

/// Fraction of the light that diffusion moves into the halo by default.
const DEFAULT_DIFFUSION_AMOUNT: f32 = 0.2;
/// Halo radius of diffusion by default, as a share of the frame width.
const DEFAULT_DIFFUSION_SIZE: f32 = 0.02;
/// Fraction of the light above the threshold that bloom moves into the halo by default.
const DEFAULT_BLOOM_AMOUNT: f32 = 0.1;
/// Halo radius of bloom by default, as a share of the frame width.
const DEFAULT_BLOOM_SIZE: f32 = 0.05;
/// Luminance above which bloom scatters light by default, in linear scene units.
const DEFAULT_BLOOM_THRESHOLD: f32 = 1.0;

/// A diffusion filter or veiling glare: `out = (1 - amount) * image + amount * (image convolved with the halo)`.
///
/// The total light is unchanged. Alpha does not scatter.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Diffusion {
    /// Whether the effect runs.
    pub enable: bool,
    /// Share of the light that scatters into the halo, from 0 to 1.
    pub amount: f32,
    /// Halo radius as a share of the frame width, from 0.001 to 0.5. A proxy or ROI render looks the same.
    pub size: f32,
}

impl Default for Diffusion {
    fn default() -> Self {
        Self {
            enable: false,
            amount: DEFAULT_DIFFUSION_AMOUNT,
            size: DEFAULT_DIFFUSION_SIZE,
        }
    }
}

/// Glare around highlights: the light above a threshold, softened by a knee, scatters into the halo while the total
/// light stays the same.
#[derive(Clone, Debug, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Bloom {
    /// Whether the effect runs.
    pub enable: bool,
    /// Share of the light above the threshold that scatters into the halo, from 0 to 1.
    pub amount: f32,
    /// Halo radius as a share of the frame width, from 0.001 to 0.5.
    pub size: f32,
    /// Luminance above which light scatters, from 0 up, in linear scene units. The change is gradual over a knee
    /// of half the threshold on either side.
    pub threshold: f32,
}

impl Default for Bloom {
    fn default() -> Self {
        Self {
            enable: false,
            amount: DEFAULT_BLOOM_AMOUNT,
            size: DEFAULT_BLOOM_SIZE,
            threshold: DEFAULT_BLOOM_THRESHOLD,
        }
    }
}

/// All post effects, applied to the defocused image in this order: diffusion, then bloom.
#[derive(Clone, Debug, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Settings {
    /// Diffusion filter settings
    pub diffusion: Diffusion,
    /// Bloom settings
    pub bloom: Bloom,
}
