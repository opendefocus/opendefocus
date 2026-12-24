//! Coma: where the rays of an off-axis disc land. The shader's `coma_warp` and `coma_vector` repeat this maths, and
//! tests compare the two.
#[cfg(all(test, feature = "wgpu"))]
use glam::Mat2;
use glam::Vec2;

/// Largest strength of the coma, at an amount of one in the corner of the frame. The map of the rays folds at a sixth.
/// It stays well below that because the tip of a disc is brighter by `1 / ((1 - 6 k) (1 - 2 k))`, which pixels sample
/// too coarsely when it is steeper: at 0.15 a disc of 16 pixels lost 3 % of its light and moved by half a pixel.
pub const COMA_MAX: f32 = 0.1;
#[cfg(all(test, feature = "wgpu"))]
/// Radius in full-size pixels up to which a disc has no coma, as pixels cannot show the tip of a small one.
pub const COMA_FADE_FROM: f32 = 4.0;
#[cfg(all(test, feature = "wgpu"))]
/// Radius in full-size pixels from which a disc has all of its coma; in between it fades in smoothly.
pub const COMA_FADE_TO: f32 = 16.0;
/// Returns how much of its coma a disc of `radius` pixels shows, 0 to 1, for pixels that are `full_size_scale` pixels
/// of the full-size frame wide.
#[must_use]
#[cfg(all(test, feature = "wgpu"))]
pub fn fade(radius: f32, full_size_scale: f32) -> f32 {
    let t = ((radius.abs() * full_size_scale - COMA_FADE_FROM) / (COMA_FADE_TO - COMA_FADE_FROM))
        .clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Returns the coma of a source at `from_centre` from the lens centre for `amount` (-1 to 1): its length is the
/// strength `k h` and it points to the tail of the disc. `half_diagonal` is half the diagonal of the frame.
#[must_use]
pub fn vector(amount: f32, from_centre: Vec2, half_diagonal: f32) -> Vec2 {
    COMA_MAX * amount * (from_centre / half_diagonal.max(1.0)).clamp_length_max(1.0)
}

/// Returns how many times its radius the disc of a source can reach whose coma is at most `strength` long.
#[must_use]
pub fn reach(strength: f32) -> f32 {
    1.0 + 2.0 * strength
}

/// Returns the pupil position of the ray that brings a source to a pixel, and its brightness relative to a disc without
/// coma. `offset` points from the pixel to the source, as a share of the radius of the disc, and `coma` is the
/// [`vector`] of the source, faded for that radius.
///
/// The ray through the pupil position `b` lands at `b - 2 (coma . b) b - (|b|^2 - 1) coma`: third-order coma, moved by
/// its mean so that the light stays centred. The brightness is the inverse of its Jacobian. The rim of the pupil lands
/// at `1 - 2 coma . d` in the direction `d`. Beyond the rim the position goes on in a straight line, so that the soft
/// edge of a disc never meets the fold of the map.
#[must_use]
#[cfg(all(test, feature = "wgpu"))]
pub fn warp(offset: Vec2, coma: Vec2) -> (Vec2, f32) {
    let length = offset.length();
    let direction = offset / length.max(1.0e-12);
    let rim = 1.0 - 2.0 * coma.dot(direction);
    let target = if length > rim {
        direction * rim
    } else {
        offset
    };
    // Two rounds of `b = target + ...` and one Newton step: a second Newton step instead costs a third more time.
    let round = |b: Vec2| target + 2.0 * coma.dot(b) * b + (b.length_squared() - 1.0) * coma;
    let mut pupil = round(round(target));
    pupil -= slope(pupil, coma) * (pupil - round(pupil));
    let slope = slope(pupil, coma);
    (pupil + slope * (offset - target), slope.determinant())
}

#[cfg(all(test, feature = "wgpu"))]
/// Returns the change of the pupil position with the offset at `pupil`. Its determinant is the brightness there.
fn slope(pupil: Vec2, coma: Vec2) -> Mat2 {
    // The Jacobian of the map: (1 - 2 along) I - 2 (pupil coma^T + coma pupil^T).
    let diagonal = Vec2::splat(1.0 - 2.0 * coma.dot(pupil)) - 4.0 * pupil * coma;
    let across = -2.0 * (pupil.x * coma.y + pupil.y * coma.x);
    let determinant = diagonal.x * diagonal.y - across * across;
    Mat2::from_cols_array(&[
        diagonal.y / determinant,
        -across / determinant,
        -across / determinant,
        diagonal.x / determinant,
    ])
}

#[cfg(all(test, feature = "wgpu"))]
/// Tests for the map of the rays.
mod tests {
    use super::*;

    /// Largest error of the solved pupil position, as a share of the radius: at the tip of a disc in the corner.
    const SOLVER_ERROR: f32 = 2.7e-3;

    /// Returns where the ray through the pupil position `b` lands, seen from the pixel.
    fn landing(b: Vec2, coma: Vec2) -> Vec2 {
        b - 2.0 * coma.dot(b) * b - (b.length_squared() - 1.0) * coma
    }

    /// Returns the light, relative to a disc without coma, and the shift in pixels of a disc of `radius` whose centre
    /// lies at `centre`.
    fn disc(radius: f32, centre: Vec2, coma: Vec2) -> (f32, Vec2) {
        let side = (radius * reach(coma.length())).ceil() as i32 + 2;
        let (mut plain, mut light, mut moment) = (0.0_f64, 0.0_f64, glam::DVec2::ZERO);
        let coverage = |share: f32| (radius - share * radius + 0.5).clamp(0.0, 1.0);
        for y in -side..=side {
            for x in -side..=side {
                let offset = Vec2::new(x as f32, y as f32) - centre;
                plain += f64::from(coverage(offset.length() / radius));
                let (pupil, brightness) = warp(offset / radius, coma);
                let weight = f64::from(coverage(pupil.length()) * brightness);
                light += weight;
                moment += weight * offset.as_dvec2();
            }
        }
        ((light / plain) as f32, (moment / light).as_vec2())
    }

    #[test]
    /// The solved pupil position lands where the pixel is, over the whole disc and in every direction of the coma.
    fn warp_inverts_the_map() {
        for turn in 0..8 {
            let coma = COMA_MAX * Vec2::from_angle(turn as f32 * 0.7);
            for step in 0..=20 {
                for angle in 0..32 {
                    let b = step as f32 / 20.0 * Vec2::from_angle(angle as f32 * 0.2);
                    let (pupil, brightness) = warp(landing(b, coma), coma);
                    assert!((pupil - b).length() < SOLVER_ERROR, "{b} {pupil}");
                    assert!((0.4..=3.2).contains(&brightness), "{brightness}");
                }
            }
        }
    }

    #[test]
    /// Discs keep their light within half a percent and their centre within a tenth of a pixel, wherever they lie on
    /// the pixels, and the soft edge does not add light beyond the rim.
    fn discs_keep_their_light_and_centre() {
        for radius in [5.0, 8.0, 12.0, 16.0, 24.0, 40.0] {
            for centre in [Vec2::ZERO, Vec2::new(0.3, 0.2), Vec2::splat(0.5)] {
                for angle in [0.0, 0.5, 0.785, 3.0] {
                    let coma = COMA_MAX * fade(radius, 1.0) * Vec2::from_angle(angle);
                    let (light, shift) = disc(radius, centre, coma);
                    let (_, plain) = disc(radius, centre, Vec2::ZERO);
                    let shift = (shift - plain).length();
                    assert!((light - 1.0).abs() < 0.0055, "{radius} {angle}: {light}");
                    assert!(shift < 0.1, "{radius} {angle}: {shift}");
                }
            }
        }
    }

    #[test]
    /// The disc reaches furthest towards its tail: `1 + 2 k` there and `1 - 2 k` at the tip. Beyond the rim the solver's
    /// error grows with the distance.
    fn rim_is_long_at_the_tail() {
        let coma = Vec2::new(COMA_MAX, 0.0);
        for (offset, share) in [(-1.2, 1.0), (0.8, 1.0), (-1.3, 1.0625), (1.0, 1.5)] {
            let (pupil, _) = warp(Vec2::new(offset, 0.0), coma);
            assert!(
                (pupil.length() - share).abs() < 2.0 * SOLVER_ERROR,
                "{offset}: {pupil}"
            );
        }
    }

    #[test]
    /// Without coma nothing changes, exactly.
    fn no_coma_is_exact() {
        for offset in [Vec2::ZERO, Vec2::new(0.3, -0.7), Vec2::new(2.0, 1.0)] {
            let (pupil, brightness) = warp(offset, Vec2::ZERO);
            assert!((pupil - offset).length() < 1.0e-6);
            assert_eq!(brightness, 1.0);
        }
    }
}
