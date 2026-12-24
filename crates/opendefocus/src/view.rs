//! The views that show the lens in place of the shot: the bokeh alone, and a grid of points of light that shows how the
//! lens effects change the bokeh across the frame.
use std::borrow::Cow;

use crate::{
    convolve_settings::pixel_aspect_scale,
    datamodel::{HighlightBoost, Settings, defocus::DefocusMode, post, render::ResultMode},
};

/// Points of the grid along the shorter side of the frame.
const SHORT_SIDE_POINTS: f32 = 5.0;
/// Largest radius of a disc of the grid as a share of the distance to the next point. It leaves room for effects that
/// stretch a disc.
const LARGEST_SHARE: f32 = 0.4;

/// Brightness of a disc of the grid. Its ring, the rims of spherical aberration and the discs that catseye makes smaller
/// are brighter, and stay below white.
#[cfg(feature = "wgpu")]
const DISC_BRIGHTNESS: f32 = 0.4;

/// Whether this render shows the lens only, and so needs neither depth nor post effects.
pub(crate) fn shows_lens_only(settings: &Settings) -> bool {
    matches!(
        settings.render.result_mode(),
        ResultMode::Bokeh | ResultMode::BokehGrid
    )
}

/// Returns the settings that draw the chosen view: those of the lens without the effects on the finished picture, and for
/// the grid one blur size for the whole frame. Settings of any other output return as they are.
pub(crate) fn resolved(settings: &Settings) -> Cow<'_, Settings> {
    if !shows_lens_only(settings) {
        return Cow::Borrowed(settings);
    }
    let mut lens = settings.clone();
    lens.post = post::Settings::default();
    lens.defocus.highlight_boost = HighlightBoost::default();
    if settings.render.result_mode() == ResultMode::BokehGrid {
        let largest = Grid::new(settings).largest_radius();
        let size = settings.defocus.get_current_max_size();
        let defocus = &mut lens.defocus;
        // A depth map of blur radii in pixels says which size is drawn, whatever the size in 2D and the camera are.
        let flat = settings.defocus.defocus_mode() == DefocusMode::Twod;
        if flat {
            defocus.circle_of_confusion.camera_data = None;
        }
        defocus.set_defocus_mode(DefocusMode::Depth);
        defocus.use_direct_math = true;
        // In 2D nothing but the grid limits what field curvature and focus tilt make of the size.
        let limit = if flat { largest } else { size.min(largest) };
        let scale = defocus.circle_of_confusion.pixel_aspect
            * defocus.size_multiplier.max(0.0)
            * defocus.proxy_scale();
        let raw = if scale > 0.0 { limit / scale } else { 0.0 };
        defocus.circle_of_confusion.size = size.min(largest);
        defocus.circle_of_confusion.max_size = raw;
        defocus.camera_max_size = raw;
    }
    Cow::Owned(lens)
}

/// The points of light of the grid in one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Grid {
    /// Frame size in pixels (x, y).
    resolution: [u32; 2],
    /// Points along x and y, both odd so that one lies in the middle.
    pub(crate) points: [u32; 2],
    /// Factors from pixel offsets (x, y) to the round lens space.
    aspect: [f32; 2],
}

impl Grid {
    /// Returns the grid of the frame that `settings` describe.
    pub(crate) fn new(settings: &Settings) -> Self {
        let resolution = [
            settings.render.resolution.x.max(1),
            settings.render.resolution.y.max(1),
        ];
        let aspect = pixel_aspect_scale(settings.defocus.circle_of_confusion.pixel_aspect);
        let sides = [0, 1].map(|axis| resolution[axis] as f32 * aspect[axis]);
        let shorter = sides[0].min(sides[1]);
        let points = sides.map(|side| {
            // The nearest odd number.
            2 * ((SHORT_SIDE_POINTS * side / shorter - 1.0) * 0.5).round() as u32 + 1
        });
        Self {
            resolution,
            points,
            aspect,
        }
    }

    /// Returns the largest blur radius at which the discs do not touch.
    fn largest_radius(&self) -> f32 {
        let spacing = [0, 1].map(|axis| {
            self.resolution[axis] as f32 * self.aspect[axis] / self.points[axis] as f32
        });
        spacing[0].min(spacing[1]) * LARGEST_SHARE
    }

    /// Returns the frame positions (x, y) of the points, row by row.
    #[cfg(feature = "wgpu")]
    pub(crate) fn positions(self) -> impl Iterator<Item = [i32; 2]> {
        let at = move |axis: usize, index: u32| {
            let share = (index as f32 + 0.5) / self.points[axis] as f32;
            (share * self.resolution[axis] as f32) as i32
        };
        (0..self.points[1])
            .flat_map(move |row| (0..self.points[0]).map(move |column| [at(0, column), at(1, row)]))
    }

    /// Returns the light of a point whose blur radius is `radius`: the area of its disc in pixels, so that discs of every
    /// size are equally bright.
    #[cfg(feature = "wgpu")]
    pub(crate) fn light(&self, radius: f32) -> f32 {
        let area = core::f32::consts::PI * radius * radius / (self.aspect[0] * self.aspect[1]);
        area.max(1.0) * DISC_BRIGHTNESS
    }
}

/// Returns the signed blur radius that the grid draws with `resolved` settings: positive in front of focus.
#[cfg(feature = "wgpu")]
pub(crate) fn grid_radius(resolved: &Settings) -> f32 {
    let radius = resolved.defocus.circle_of_confusion.size;
    if resolved.render.bokeh_grid_in_front {
        radius
    } else {
        -radius
    }
}

#[cfg(all(test, feature = "wgpu"))]
/// Tests of the layout of the grid and of its settings.
mod tests {
    use super::*;
    use crate::datamodel::UVector2;

    /// Settings of a grid in a frame of `width` by `height` pixels of `pixel_aspect`.
    fn settings(width: u32, height: u32, pixel_aspect: f32) -> Settings {
        let mut settings = Settings::default();
        settings.render.resolution = UVector2 {
            x: width,
            y: height,
        };
        settings.render.set_result_mode(ResultMode::BokehGrid);
        settings.defocus.circle_of_confusion.pixel_aspect = pixel_aspect;
        settings
    }

    #[test]
    /// Verifies the points per side, that they stay inside the frame, and that one lies in its middle.
    fn points_follow_the_shape_of_the_frame() {
        for (width, height, aspect, points) in [
            (1920, 1080, 1.0, [9, 5]),
            (1080, 1920, 1.0, [5, 9]),
            (1000, 1000, 1.0, [5, 5]),
            (960, 1080, 2.0, [9, 5]),
            (1, 1, 1.0, [5, 5]),
        ] {
            let grid = Grid::new(&settings(width, height, aspect));
            assert_eq!(grid.points, points, "{width} x {height}, {aspect}");
            let positions: Vec<_> = grid.positions().collect();
            assert_eq!(positions.len(), (points[0] * points[1]) as usize);
            assert_eq!(
                positions[positions.len() / 2],
                [(width / 2) as i32, (height / 2) as i32]
            );
            assert!(positions.iter().all(|&[x, y]| {
                (0..width as i32).contains(&x) && (0..height as i32).contains(&y)
            }));
        }
    }

    #[test]
    /// Verifies the discs have the size of the shot where they fit, that they never touch, and that no effect on the
    /// finished picture is left.
    fn the_size_is_that_of_the_shot_but_never_too_large() {
        for mode in [DefocusMode::Twod, DefocusMode::Depth] {
            for aspect in [1.0, 2.0] {
                let mut shot = settings(1920, 1080, aspect);
                shot.defocus.set_defocus_mode(mode);
                shot.post.bloom.enable = true;
                shot.defocus.highlight_boost.enable = true;
                for (size, fits) in [(20.0, true), (400.0, false)] {
                    shot.defocus.circle_of_confusion.size = size;
                    shot.defocus.circle_of_confusion.max_size = size;
                    let expected = if fits {
                        shot.defocus.get_current_max_size()
                    } else {
                        Grid::new(&shot).largest_radius()
                    };
                    let drawn = resolved(&shot);
                    assert!((grid_radius(&drawn) + expected).abs() < 1.0e-3, "{mode:?}");
                    let largest = crate::focus_shape::largest_radius(&drawn);
                    assert!(largest >= expected * 0.999, "{largest} for {expected}");
                    assert!(!drawn.post.bloom.enable && !drawn.defocus.highlight_boost.enable);
                }
            }
        }
        let mut shot = settings(1920, 1080, 1.0);
        shot.render.set_result_mode(ResultMode::Result);
        assert!(matches!(resolved(&shot), Cow::Borrowed(_)));
    }
}
