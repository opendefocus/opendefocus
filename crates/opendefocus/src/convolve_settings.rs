//! GPU-facing convolution uniform (`ConvolveSettings`), its global and non-uniform flag sets,
//! and the sample-weight helpers. The struct layout must match the WGSL uniform; a size test guards it.
use bitflags::bitflags;
use bytemuck::{Pod, Zeroable};
use core::f32::consts::PI;
use glam::{IVec4, UVec2, Vec2, Vec4};

use crate::datamodel::non_uniform::Catseye;
/// Upper bound on one sample weight, 2/pi. `compute_sample_weight` never returns more than this.
const LARGEST_WEIGHT: f32 = 1.0 / (PI * 0.5);

/// Base number of sample points added to each ring when the base pattern is used.
const BASE_SAMPLES: u32 = 20;

#[must_use]
#[inline]
/// Calculate the base number of points to distribute along a ring
fn get_points_for_ring(ring_id: u32, samples: u32, use_base_points: bool) -> u32 {
    if ring_id == 0 {
        return 1;
    }
    let mut base_points = 0;
    if use_base_points {
        base_points += BASE_SAMPLES;
    }

    base_points += ring_id * 2;
    ((samples as f32) * 0.1 * (base_points as f32)) as u32
}

bitflags! {
    /// These are the most commonly used flags, to reduce memory reads they are together
    #[derive(Debug, Clone, Copy, Zeroable, Pod, PartialEq)]
    #[repr(C)]
    pub struct GlobalFlags: u32 {
        /// Processing in 2d or using depth map
        const IS_2D                                         = 0b00000001;
        /// Use a simple disc, this prevents reads to the filter kernel
        const SIMPLE_DISC                                   = 0b00000010;
        /// Merge low defocus size over the original image
        const HIGH_RESOLUTION_INTERPOLATION                 = 0b00000100;
        /// Use non uniform bokeh calculations
        const USE_NON_UNIFORM                               = 0b00001000;
        /// Inverse the bokeh shape in the foreground
        const INVERSE_FOREGROUND_BOKEH_SHAPE                = 0b00010000;
        /// Enable offset size of the filter kernel per channel
        const AXIAL_ABERRATION_ENABLE                       = 0b00100000;
        /// Interpret the y from bottom to top
        const INVERSE_Y                                     = 0b01000000;
        /// Let the blurred foreground cut into the bokeh of the background
        const ECLIPSED_BOKEH                                = 0b10000000;
        /// The aperture image holds the same value in every channel, so it weighs every channel alike
        const MONOCHROME_APERTURE                           = 0b1_00000000;
        /// Picture layers in front of this one cut into its bokeh; replaces `ECLIPSED_BOKEH`
        const LAYERED                                       = 0b10_00000000;

    }

    #[derive(Debug, Clone, Copy, Zeroable, Pod, PartialEq)]
    #[repr(C)]
    /// Switches for the non-uniform effects (catseye, astigmatism, barndoors, spherical aberration, shimmer, coma and lens dirt), stored in one word.
    pub struct NonUniformFlags: u32 {
        /// Use Catseye non uniform calculations
        const CATSEYE_ENABLED                               = 0b00000001;
        /// Flag indicating whether to invert catseye for foreground
        const CATSEYE_INVERSE                               = 0b00000010;
        /// Cut the catseye in front of focus on the same side as behind it. Without this flag it is mirrored there, as the
        /// position inside a disc is measured in units of the signed CoC.
        const CATSEYE_KEEPS_SIDE                            = 0b00000100;
        /// Flag indicating whether catseye is screen relative
        const CATSEYE_SCREEN_RELATIVE                       = 0b00001000;
        /// Enable the astigmatism artifact
        const ASTIGMATISM_ENABLED                           = 0b00010000;
        /// Enable the barndoors cutting of bokehs
        const BARNDOORS_ENABLED                             = 0b00100000;
        /// Inverse the entirity of barndoors
        const BARNDOORS_INVERSE                             = 0b01000000;
        /// Cut the barndoors in front of focus on the same side as behind it, as with `CATSEYE_KEEPS_SIDE`
        const BARNDOORS_KEEPS_SIDE                          = 0b10000000;
        /// Astigmatism with a negative amount, which squeezes along the perpendicular axis
        const ASTIGMATISM_TURNED                            = 0b100000000;
        /// Enable the spherical aberration profile of the discs
        const SPHERICAL_ENABLED                             = 0b10_00000000;
        /// Enable the shimmer pattern inside the discs
        const SHIMMER_ENABLED                               = 0b100_00000000;
        /// Enable coma, which makes one side of the discs brighter
        const COMA_ENABLED                                  = 0b1000_00000000;
        /// Catseye that starts away from the lens centre, or that an iris opens past
        const CATSEYE_VARIES                                = 0b10000_00000000;
        /// Enable the dirt on the front glass
        const DIRT_ENABLED                                  = 0b100000_00000000;
        /// Catseye or astigmatism with another Gamma than one, or a catseye that is screen relative
        const POWERS                                        = 0b1000000_00000000;
    }

}

/// Artifact that is caused by the light rays entering the lens at a different
/// rate at different focal distances.
pub struct AxialAberration {
    /// Flag indicating whether axial aberration is enabled
    pub enable: bool,
    /// Amount of the axial aberration effect
    pub amount: f32,
    /// Color type for the aberration
    pub color_type: AxialAberrationType,
}

#[repr(u32)]
/// Colour pairing used by axial aberration. The discriminant is the value stored in `ConvolveSettings::axial_aberration_type`.
pub enum AxialAberrationType {
    /// Red and blue color combination
    RedBlue = 1,
    /// Blue and yellow color combination
    BlueYellow = 2,
    /// Green and purple color combination
    GreenPurple = 3,
    /// Two colours of the user
    Custom = 4,
}

/// Settings structure for convolution operations.
#[derive(Copy, Clone, Debug, Default, Pod, Zeroable)]
#[repr(C, align(16))]
pub struct ConvolveSettings {
    /// Region to process as (x0, y0, x1, y1) in full-frame pixels; only this region is gathered
    pub process_region: IVec4,
    /// Full frame as (x0, y0, x1, y1) in full-frame pixels
    pub full_region: IVec4,
    /// Resolution of the render (width, height)
    pub resolution: UVec2,
    /// Resolution of the filter (width, height)
    pub filter_resolution: UVec2,
    /// Center point of the convolution
    pub center: Vec2,
    /// Global operation flags
    pub flags: u32,
    /// Bit set of non-uniform effect flags
    pub non_uniform_flags: u32,
    /// Number of samples to use for convolution
    pub samples: u32,
    /// Pixel aspect ratio
    pub pixel_aspect: f32,
    /// Base size for convolution
    pub size: f32,
    /// Maximum size for convolution
    pub max_size: f32,
    /// Amount of catseye effect
    pub catseye_amount: f32,
    /// Gamma correction for catseye
    pub catseye_gamma: f32,
    /// Softness of catseye edges
    pub catseye_softness: f32,
    /// Amount of astigmatism
    pub astigmatism_amount: f32,
    /// Gamma correction for astigmatism
    pub astigmatism_gamma: f32,
    /// Amount of barndoors effect
    pub barndoors_amount: f32,
    /// Gamma correction for barndoors
    pub barndoors_gamma: f32,
    /// Top position of barndoors
    pub barndoors_top: f32,
    /// Bottom position of barndoors
    pub barndoors_bottom: f32,
    /// Left position of barndoors
    pub barndoors_left: f32,
    /// Right position of barndoors
    pub barndoors_right: f32,
    /// Normalization factor for filter aspect ratio
    pub filter_aspect_ratio_normalizer: f32,
    /// Number of image elements supplied by the caller
    pub image_elements: u32,
    /// Distance between rings in the filter
    pub ring_distance: f32,
    /// Aspect ratio of the filter
    pub filter_aspect_ratio: f32,
    /// Normalization factor for pixel aspect
    pub pixel_aspect_normalizer: f32,
    /// Pixels of the full-size frame that one pixel of this render covers: one, or two for the half-size render.
    /// Spherical aberration, shimmer, coma and lens dirt fade in with the radius in full-size pixels.
    pub full_size_scale: f32,
    /// Amount of axial aberration applied to the colour channels
    pub axial_aberration_amount: f32,
    /// Colour pairing: 1 is red-blue, 2 is blue-yellow, 3 is green-purple and 4 is custom. Other values are read as red-blue.
    pub axial_aberration_type: i32,

    /// Amount of spherical aberration, from -1 to 1; it also aligns the axial scales to 16 bytes.
    pub spherical_amount: f32,
    /// Radius of each channel (red, green, blue, alpha) of a near disc of CoC one under axial aberration, from
    /// `with_axial_scales`.
    pub axial_near_scale: Vec4,
    /// Radius of each channel of a far disc of CoC minus one under axial aberration, made positive.
    pub axial_far_scale: Vec4,
    /// Direction of the shimmer bands, as long as the texels of the pattern per pixel, from `shimmer::axis`
    pub shimmer_axis: Vec2,
    /// Amount of shimmer, from 0 to 1
    pub shimmer_amount: f32,
    /// Seed of the shimmer pattern
    pub shimmer_seed: u32,
    /// Strength of the colours of shimmer, from 0 to 1
    pub shimmer_color: f32,
    /// Share of the soft look in the shimmer pattern, from 0 (thin lines) to 1 (broad bands)
    pub shimmer_softness: f32,
    /// Amount of coma, from -1 to 1
    pub coma_amount: f32,
    /// Field height, the distance from the lens centre over half the frame diagonal, at which the catseye starts
    pub catseye_start: f32,
    /// Growth of the catseye per field height from there, from `with_catseye`; zero for a full catseye everywhere
    pub catseye_slope: f32,
    /// One over the squared radius of the circle that cuts the bokeh, in units of half the bokeh's radius: a quarter for
    /// an iris that is wide open, less when it is stopped down
    pub catseye_edge: f32,
    /// Strength of the lens dirt, from 0 to 1
    pub dirt_amount: f32,
    /// Part of the dirt image that one disc covers, as a share of its shorter side
    pub dirt_size: f32,
    /// How far that part moves for a light at field height 1, as a share of half that side
    pub dirt_shift: f32,
    /// How far the colours of shimmer part, from 0 to 1; `shimmer::Pattern` holds it already
    pub shimmer_rainbow: f32,
    /// Fills the uniform up to a multiple of 16 bytes
    pub padding: [u32; 2],
}

#[cfg(feature = "wgpu")]
/// Returns whether `pixel_aspect` is exactly one, the only value at which the
/// gather does not squeeze the bokeh. The plain-circle pipelines and the Fast
/// highlight scatter draw round discs, so they serve square pixels only.
#[must_use]
pub(crate) fn is_square_pixel_aspect(pixel_aspect: f32) -> bool {
    pixel_aspect.total_cmp(&1.0).is_eq()
}

/// Returns the factors (x, y) that map pixel offsets into the round lens space at `pixel_aspect`, as
/// `pixel_aspect_scale` in the gather: the disc is squeezed along the wide axis of the pixels.
pub(crate) fn pixel_aspect_scale(pixel_aspect: f32) -> [f32; 2] {
    [pixel_aspect.max(1.0), 1.0 / pixel_aspect.min(1.0)]
}

/// Share of a source's distance by which the astigmatic warp moves it per unit of amount (`0.4` times the
/// kernel's `2` in the gather).
pub const ASTIGMATIC_WARP: f32 = 0.8;
/// Smallest share of a source's distance the astigmatic warp may leave, below which `astigmatic_reach` gives up:
/// a reach of ten times the CoC is the whole search anyway.
pub const MIN_ASTIGMATIC_SQUEEZE: f32 = 0.1;

/// Shortest field height over which the catseye grows, which keeps the slope of a sudden start finite.
const SHORTEST_CATSEYE_RAMP: f32 = 1.0e-6;

impl ConvolveSettings {
    /// Returns the weight of one sample for a CoC radius in pixels.
    /// The ring point counts are summed until the radius is covered, and the result is `1 / total_points`, capped at `LARGEST_WEIGHT`.
    pub fn compute_sample_weight(&self, coc: f32) -> f32 {
        let mut total_points = 1;
        let mut ring_id = 0;
        let mut remaining_coc = coc;

        while remaining_coc > 0.0 {
            total_points += get_points_for_ring(ring_id, self.samples, true);
            remaining_coc -= self.ring_distance;
            ring_id += 1;
        }
        (1.0 / (total_points as f32)).min(LARGEST_WEIGHT)
    }

    /// Precomputes `compute_sample_weight` for every whole CoC radius from 0 up to `max_size`, rounded up.
    /// Entries beyond that range stay zero.
    pub fn get_sample_weights(&self) -> [f32; 2048] {
        let mut weights = [0.0; 2048];
        for coc in 0..=(self.max_size.ceil() as i32) {
            weights[coc as usize] = self.compute_sample_weight(coc as f32);
        }
        weights
    }

    /// Returns the full frame size in pixels, computed as `full_region` (z - x) by (w - y).
    pub fn get_image_resolution(&self) -> UVec2 {
        UVec2::new(
            (self.full_region.z - self.full_region.x) as u32,
            (self.full_region.w - self.full_region.y) as u32,
        )
    }

    /// Get the coordinates in screen-space based on the full region
    pub fn get_real_coordinates(&self, coordinates: UVec2) -> UVec2 {
        UVec2::new(
            (self.full_region.x as u32) + coordinates.x,
            (self.full_region.y as u32) + coordinates.y,
        )
    }

    /// Returns how many times its CoC a source in the frame rectangle from `low` to `high` (frame positions, x and
    /// y) can reach through the astigmatic warp, 1 without astigmatism. The warp moves a source at distance `d` by
    /// `ASTIGMATIC_WARP * amount * d` scaled per axis by the source's screen position, along rows of a rotation that
    /// may be parallel, so it shortens `d` by at most that times the length of the scaled screen position. Infinite
    /// where the warp may fold a distant source onto the destination.
    #[must_use]
    pub fn astigmatic_reach(&self, low: Vec2, high: Vec2) -> f32 {
        let lens_effects =
            GlobalFlags::from_bits_truncate(self.flags).contains(GlobalFlags::USE_NON_UNIFORM);
        let astigmatic = NonUniformFlags::from_bits_truncate(self.non_uniform_flags)
            .contains(NonUniformFlags::ASTIGMATISM_ENABLED);
        if !lens_effects || !astigmatic || self.astigmatism_amount == 0.0 {
            return 1.0;
        }
        // shortcut: anamorphic pixels warp an aspect-corrected distance, which this bound leaves out; it keeps
        // the full reach there until someone needs astigmatism with a pixel aspect faster.
        if (self.pixel_aspect - 1.0).abs() > f32::EPSILON {
            return f32::INFINITY;
        }
        let from_centre = (low - self.center).abs().max((high - self.center).abs());
        let screen = (from_centre / self.screen_normalizer()).length();
        let strength = screen.powf(1.0 / self.astigmatism_gamma);
        let squeeze = 1.0 - ASTIGMATIC_WARP * self.astigmatism_amount.abs() * strength;
        if squeeze < MIN_ASTIGMATIC_SQUEEZE {
            f32::INFINITY
        } else {
            1.0 / squeeze
        }
    }

    /// Returns the pixels from the lens centre to the edge of the screen per axis.
    pub(crate) fn screen_normalizer(&self) -> Vec2 {
        let half = self.resolution.as_vec2() * 0.5;
        Vec2::select(self.center.cmpeq(Vec2::ZERO), half, self.center)
    }

    /// Returns half the diagonal of the frame in pixels of the round lens space, over which coma grows.
    pub(crate) fn half_diagonal(&self) -> f32 {
        let scale = Vec2::from_array(pixel_aspect_scale(self.pixel_aspect));
        (self.resolution.as_vec2() * scale).length() * 0.5
    }

    /// Returns the coma of a source at the frame position `real` (x, y) of a disc without fade, zero without coma. See
    /// `coma::vector`.
    pub(crate) fn coma_vector(&self, real: Vec2) -> Vec2 {
        let lens_effects =
            GlobalFlags::from_bits_truncate(self.flags).contains(GlobalFlags::USE_NON_UNIFORM);
        let coma = NonUniformFlags::from_bits_truncate(self.non_uniform_flags)
            .contains(NonUniformFlags::COMA_ENABLED);
        if !lens_effects || !coma {
            return Vec2::ZERO;
        }
        let scale = Vec2::from_array(pixel_aspect_scale(self.pixel_aspect));
        let from_centre = (real - self.center) * scale;
        crate::coma::vector(self.coma_amount, from_centre, self.half_diagonal())
    }

    /// Returns how many times its CoC a source in the frame rectangle from `low` to `high` (frame positions, x and
    /// y) can reach through astigmatism and coma. Infinite where [`Self::astigmatic_reach`] is.
    #[must_use]
    pub fn lens_reach(&self, low: Vec2, high: Vec2) -> f32 {
        let corners = [
            low,
            high,
            Vec2::new(low.x, high.y),
            Vec2::new(high.x, low.y),
        ];
        let strength = corners.map(|corner| self.coma_vector(corner).length());
        self.astigmatic_reach(low, high)
            * crate::coma::reach(strength.into_iter().fold(0.0, f32::max))
    }

    /// Returns the radius of each channel (red, green, blue, alpha) of a disc of signed `coc` under axial aberration, from
    /// the scales of [`Self::with_axial_scales`]. Every channel keeps `coc` without axial aberration.
    #[must_use]
    pub fn axial_radii(&self, coc: f32) -> [f32; 4] {
        if !self.has_axial_aberration() {
            return [coc; 4];
        }
        let scale = if coc < 0.0 {
            self.axial_far_scale
        } else {
            self.axial_near_scale
        };
        (scale * coc).to_array()
    }

    /// Returns the settings with the fields of `catseye`, for an iris that lets the bokeh be `opening` times smaller than
    /// wide open. The barrel that cuts it keeps its size and place, and so grows by as much in units of the bokeh.
    #[must_use]
    pub(crate) fn with_catseye(mut self, catseye: &Catseye, opening: f32) -> Self {
        self.catseye_amount = catseye.amount * opening;
        self.catseye_gamma = catseye.gamma;
        self.catseye_softness = catseye.softness;
        self.catseye_start = catseye.start;
        self.catseye_slope = if catseye.start > 0.0 || catseye.end > 0.0 {
            1.0 / (catseye.end - catseye.start).max(SHORTEST_CATSEYE_RAMP)
        } else {
            0.0
        };
        self.catseye_edge = 0.25 / (opening * opening);
        if self.catseye_slope > 0.0 || opening > 1.0 {
            self.non_uniform_flags |= NonUniformFlags::CATSEYE_VARIES.bits();
        }
        self
    }

    /// Whether axial aberration is on.
    fn has_axial_aberration(&self) -> bool {
        GlobalFlags::from_bits_truncate(self.flags).contains(GlobalFlags::AXIAL_ABERRATION_ENABLE)
    }

    /// Returns the settings with `axial_near_scale` and `axial_far_scale` derived from the amount and the RGB of the
    /// fringes that a positive amount gives behind and in front of focus, so that the shader scales a CoC instead of
    /// choosing the channel offsets for every source. A channel shrinks by up to a quarter of the amount where the fringe
    /// lacks it. No channel of a fringe is above 1, so none grows past the CoC.
    #[must_use]
    pub(crate) fn with_axial_scales(mut self, [behind, front]: [[f32; 3]; 2]) -> Self {
        let offset = if self.has_axial_aberration() {
            (self.axial_aberration_amount * 0.25).abs()
        } else {
            0.0
        };
        let scale = |fringe: [f32; 3]| {
            let [red, green, blue] = fringe.map(|channel| 1.0 - offset * (1.0 - channel));
            Vec4::new(red, green, blue, 1.0)
        };
        let (near, far) = if self.axial_aberration_amount < 0.0 {
            (behind, front)
        } else {
            (front, behind)
        };
        self.axial_near_scale = scale(near);
        self.axial_far_scale = scale(far);
        self
    }

    /// Decodes the axial aberration fields. `enable` is read from the `AXIAL_ABERRATION_ENABLE` bit of `flags`,
    /// and unknown colour types map to red-blue.
    pub fn get_axial_aberration_settings(&self) -> AxialAberration {
        AxialAberration {
            enable: GlobalFlags::from_bits_retain(self.flags)
                .contains(GlobalFlags::AXIAL_ABERRATION_ENABLE),
            amount: self.axial_aberration_amount,
            color_type: match self.axial_aberration_type {
                2 => AxialAberrationType::BlueYellow,
                3 => AxialAberrationType::GreenPurple,
                4 => AxialAberrationType::Custom,
                _ => AxialAberrationType::RedBlue,
            },
        }
    }
}

#[cfg(test)]
/// Unit tests for the convolution uniform layout.
mod tests {
    use super::*;
    use crate::datamodel::non_uniform::AxialAberration;

    /// Struct size must stay aligned with the WGSL uniform layout
    #[test]
    fn test_struct_size() {
        assert_eq!(core::mem::size_of::<ConvolveSettings>(), 256);
    }

    #[test]
    /// Verifies ring point counts: the centre is one point and later rings scale with samples and base points.
    fn ring_point_counts_scale_with_samples_and_base_points() {
        assert_eq!(get_points_for_ring(0, 50, true), 1);
        assert_eq!(get_points_for_ring(0, 50, false), 1);
        assert_eq!(get_points_for_ring(1, 50, true), 110);
        assert_eq!(get_points_for_ring(2, 50, false), 20);
    }

    #[test]
    /// Verifies the sample weight steps down when a ring is added, with the zero-radius weight capped at the largest weight.
    fn sample_weight_counts_rings_covering_the_radius() {
        let settings = ConvolveSettings {
            samples: 50,
            ring_distance: 10.0,
            ..Default::default()
        };
        assert!((settings.compute_sample_weight(0.0) - LARGEST_WEIGHT).abs() < f32::EPSILON);
        assert!((settings.compute_sample_weight(5.0) - 0.5).abs() < f32::EPSILON);
        assert!((settings.compute_sample_weight(10.0) - 0.5).abs() < f32::EPSILON);
        assert!((settings.compute_sample_weight(10.5) - 1.0 / 112.0).abs() < 1e-7);
    }

    #[test]
    /// Verifies the precomputed table covers whole radii up to the rounded-up max size and leaves the rest zero.
    fn sample_weight_table_covers_rounded_up_max_size() {
        let settings = ConvolveSettings {
            samples: 50,
            ring_distance: 10.0,
            max_size: 10.2,
            ..Default::default()
        };
        let weights = settings.get_sample_weights();
        assert!((weights[0] - LARGEST_WEIGHT).abs() < f32::EPSILON);
        assert!((weights[5] - 0.5).abs() < f32::EPSILON);
        assert!((weights[11] - 1.0 / 112.0).abs() < 1e-7);
        assert!(weights[12].abs() < f32::EPSILON);
        assert_eq!(weights.len(), 2048);
    }

    #[test]
    /// Verifies the image size and coordinate mapping use the full region origin.
    fn image_size_and_coordinates_use_full_region_origin() {
        let settings = ConvolveSettings {
            full_region: IVec4::new(100, 200, 2020, 1280),
            ..Default::default()
        };
        assert_eq!(settings.get_image_resolution(), UVec2::new(1920, 1080));
        assert_eq!(
            settings.get_real_coordinates(UVec2::new(3, 4)),
            UVec2::new(103, 204)
        );
    }

    #[test]
    /// Verifies axial aberration decoding reads the enable bit from flags and maps unknown colour types to red-blue.
    fn axial_aberration_decodes_enable_bit_and_colour_type() {
        let mut settings = ConvolveSettings {
            flags: GlobalFlags::AXIAL_ABERRATION_ENABLE.bits(),
            axial_aberration_amount: 0.75,
            axial_aberration_type: 2,
            ..Default::default()
        };
        let decoded = settings.get_axial_aberration_settings();
        assert!(decoded.enable);
        assert!((decoded.amount - 0.75).abs() < f32::EPSILON);
        assert!(matches!(
            decoded.color_type,
            AxialAberrationType::BlueYellow
        ));

        settings.axial_aberration_type = 3;
        assert!(matches!(
            settings.get_axial_aberration_settings().color_type,
            AxialAberrationType::GreenPurple
        ));
        settings.axial_aberration_type = 1;
        assert!(matches!(
            settings.get_axial_aberration_settings().color_type,
            AxialAberrationType::RedBlue
        ));
        settings.axial_aberration_type = 99;
        assert!(matches!(
            settings.get_axial_aberration_settings().color_type,
            AxialAberrationType::RedBlue
        ));

        settings.flags = GlobalFlags::IS_2D.bits();
        assert!(!settings.get_axial_aberration_settings().enable);
    }

    #[test]
    /// Verifies the channel radii of every colour pair for both sides of focus and both signs of the amount: a channel
    /// shrinks by a quarter of the amount times the share that the fringe lacks of it.
    fn axial_radii_follow_the_fringe_colours() {
        let pairs = [
            (0, [0.0, 0.5, 1.0], [1.0, 0.5, 0.0]),
            (1, [1.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            (2, [0.0, 1.0, 0.0], [1.0, 0.5, 1.0]),
        ];
        for (kind, behind, front) in pairs {
            // The same colours as a custom pair, darker, as only their ratios count.
            let custom = AxialAberration {
                color_type: 3,
                front_color: front.map(|channel| channel * 0.25),
                back_color: behind.map(|channel| channel * 0.25),
                ..Default::default()
            };
            let pair = AxialAberration {
                color_type: kind,
                ..Default::default()
            };
            for (amount, coc) in [
                (0.75, 6.5),
                (0.75, -6.5),
                (-1.5, 6.5),
                (-1.5, -6.5),
                (8.0, 2.0),
            ] {
                let fringe = if (coc < 0.0) == (amount > 0.0) {
                    behind
                } else {
                    front
                };
                for aberration in [pair, custom] {
                    let radii = axial_settings(amount, &aberration).axial_radii(coc);
                    for channel in 0..3 {
                        let lost = f32::abs(amount * 0.25) * (1.0 - fringe[channel]);
                        let expected = coc * (1.0 - lost);
                        assert!(
                            (radii[channel] - expected).abs() < 1.0e-5,
                            "{kind} {amount} {coc}: {radii:?}"
                        );
                    }
                    assert_eq!(radii[3].to_bits(), coc.to_bits());
                }
            }
        }
    }

    #[test]
    /// Verifies white and black fringes leave every channel its CoC, and no colour lets a channel grow past it.
    fn colourless_fringes_change_nothing() {
        for color in [[1.0; 3], [0.0; 3], [0.2; 3]] {
            let aberration = AxialAberration {
                color_type: 3,
                front_color: color,
                back_color: color,
                ..Default::default()
            };
            for coc in [-5.0, 5.0] {
                assert_eq!(axial_settings(2.0, &aberration).axial_radii(coc), [coc; 4]);
            }
        }
        let bright = AxialAberration {
            color_type: 3,
            front_color: [9.0, 3.0, 0.5],
            ..Default::default()
        };
        let radii = axial_settings(1.0, &bright).axial_radii(5.0);
        assert!(radii.iter().all(|radius| *radius <= 5.0), "{radii:?}");
        let plain = ConvolveSettings::default().with_axial_scales(bright.fringes());
        assert_eq!(plain.axial_near_scale, Vec4::ONE);
        assert_eq!(plain.axial_far_scale, Vec4::ONE);
    }

    /// Returns the uniform with axial aberration of `amount` and the colours of `aberration`.
    fn axial_settings(amount: f32, aberration: &AxialAberration) -> ConvolveSettings {
        ConvolveSettings {
            flags: GlobalFlags::AXIAL_ABERRATION_ENABLE.bits(),
            axial_aberration_amount: amount,
            ..Default::default()
        }
        .with_axial_scales(aberration.fringes())
    }

    #[test]
    /// Verifies the astigmatic reach: none at the lens centre, the bound `1 / (1 - 0.8 * amount * |screen|)` at the
    /// corner, unbounded where the warp folds and for anamorphic pixels, and 1 without astigmatism.
    fn astigmatic_reach_bounds_the_warp() {
        let lens = ConvolveSettings {
            flags: GlobalFlags::USE_NON_UNIFORM.bits(),
            non_uniform_flags: NonUniformFlags::ASTIGMATISM_ENABLED.bits(),
            resolution: UVec2::new(200, 100),
            center: Vec2::new(100.0, 50.0),
            astigmatism_amount: 0.5,
            astigmatism_gamma: 1.0,
            pixel_aspect: 1.0,
            ..Default::default()
        };
        assert_eq!(lens.astigmatic_reach(lens.center, lens.center), 1.0);
        let corner = lens.astigmatic_reach(Vec2::ZERO, Vec2::ZERO);
        assert!(
            (corner - 1.0 / (1.0 - 0.4 * 2.0f32.sqrt())).abs() < 1.0e-5,
            "{corner}"
        );
        let folding = ConvolveSettings {
            astigmatism_amount: 2.0,
            ..lens
        };
        assert_eq!(
            folding.astigmatic_reach(Vec2::ZERO, Vec2::ZERO),
            f32::INFINITY
        );
        let anamorphic = ConvolveSettings {
            pixel_aspect: 2.0,
            ..lens
        };
        assert_eq!(
            anamorphic.astigmatic_reach(lens.center, lens.center),
            f32::INFINITY
        );
        let plain = ConvolveSettings {
            non_uniform_flags: 0,
            ..lens
        };
        assert_eq!(plain.astigmatic_reach(Vec2::ZERO, Vec2::ZERO), 1.0);
    }
}
