//! Spherical aberration: the radial brightness profile of a defocused disc. The shader's `spherical_profile` repeats this
//! maths, and tests compare the two.

#[cfg(test)]
/// Largest magnitude of the profile coefficient `k`, reached at an amount of one. `6 |k| < 1` keeps the rays of
/// the pupil from folding, so the map from pupil radius to disc radius stays monotone.
pub const SPHERICAL_K_MAX: f32 = 0.15;
#[cfg(test)]
/// Newton steps that solve the pupil radius from the disc radius, from the start `u (1 + 2 k) / (1 + 2 k u^2)`,
/// which is exact at the centre and at the rim.
pub const SPHERICAL_NEWTON_STEPS: u32 = 3;
/// Radius in full-size pixels below which a disc keeps its plain profile. The rim of the profile is a few percent
/// of the radius wide, which pixels sample poorly on small discs.
pub const SPHERICAL_FADE_FROM: f32 = 2.0;
#[cfg(test)]
/// Returns the pupil radius `rho` that lands at the share `u` (0 to 1) of the disc radius for the coefficient `k`:
/// the root of `rho + 2 k rho^3 = u (1 + 2 k)` from `SPHERICAL_NEWTON_STEPS` Newton steps.
#[must_use]
pub fn pupil_radius(u: f32, k: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let target = u * (1.0 + 2.0 * k);
    let mut rho = target / (1.0 + 2.0 * k * u * u);
    for _ in 0..SPHERICAL_NEWTON_STEPS {
        let rho2 = rho * rho;
        rho -= (rho * (1.0 + 2.0 * k * rho2) - target) / (1.0 + 6.0 * k * rho2);
    }
    rho
}

#[cfg(test)]
/// Returns the brightness of a disc at the share `u` of its radius, relative to its mean of one over the disc, for
/// the coefficient `k`.
#[must_use]
pub fn profile(u: f32, k: f32) -> f32 {
    if k == 0.0 {
        return 1.0;
    }
    let rho2 = pupil_radius(u, k).powi(2);
    (1.0 + 2.0 * k).powi(2) / ((1.0 + 2.0 * k * rho2) * (1.0 + 6.0 * k * rho2))
}

#[cfg(test)]
/// Tests for the spherical aberration profile.
mod tests {
    use super::*;

    /// Coefficients the amount range reaches, both signs.
    const EXTREMES: [f32; 5] = [-SPHERICAL_K_MAX, -0.075, 0.0, 0.075, SPHERICAL_K_MAX];

    #[test]
    /// The mean of the profile over the unit disc is one, so a disc keeps its energy.
    fn profile_has_unit_mean() {
        const STEPS: usize = 200_000;
        for k in EXTREMES {
            let mean: f64 = (0..STEPS)
                .map(|step| {
                    let u = (step as f32 + 0.5) / STEPS as f32;
                    f64::from(profile(u, k)) * 2.0 * f64::from(u) / STEPS as f64
                })
                .sum();
            assert!((mean - 1.0).abs() < 1.0e-4, "k {k}: mean {mean}");
        }
    }

    #[test]
    /// The Newton steps leave a residual far below a pixel of a large disc, and the pupil stays inside the disc.
    fn newton_solves_the_pupil_radius() {
        for k in EXTREMES {
            for step in 0..=1000 {
                let u = step as f32 / 1000.0;
                let rho = pupil_radius(u, k);
                let residual = rho + 2.0 * k * rho.powi(3) - u * (1.0 + 2.0 * k);
                assert!(residual.abs() < 1.0e-5, "k {k} u {u}: residual {residual}");
                assert!((0.0..=1.0 + 1.0e-5).contains(&rho));
            }
        }
    }

    #[test]
    /// The profile is monotone in the disc radius: rising with a negative coefficient (a rim), falling with a positive
    /// one (a core). Its edge value is `(1 + 2k) / (1 + 6k)`.
    fn profile_is_monotone_with_the_expected_edge() {
        for k in EXTREMES.into_iter().filter(|k| *k != 0.0) {
            let mut last = profile(0.0, k);
            for step in 1..=1000 {
                let value = profile(step as f32 / 1000.0, k);
                assert!(
                    if k < 0.0 {
                        value >= last
                    } else {
                        value <= last
                    },
                    "k {k} step {step}"
                );
                last = value;
            }
            let edge = (1.0 + 2.0 * k) / (1.0 + 6.0 * k);
            assert!((profile(1.0, k) - edge).abs() < 1.0e-3 * edge, "k {k}");
        }
    }
}
