//! How the film moves: the wind, the blow of the staff, the lightning, the camera and the focus at every moment. Every
//! movement ends where it began, so that the film loops.
use crate::props::WIZARD;
use std::f32::consts::TAU;

/// Frames per second.
pub const FPS: f32 = 24.0;
/// Seconds that the film lasts.
pub const LENGTH: f32 = 12.0;
/// Seconds at which the staff hits the pier.
pub const STRIKE: f32 = 3.75;
/// Focus on the logo, in 1/m.
const LOGO_FOCUS: f32 = 0.62;
/// Focus on the village, in 1/m.
const VILLAGE_FOCUS: f32 = 1.0 / 26.0;

/// Where the camera is, what it looks at (both in metres) and where it is focused (in 1/m).
pub struct Camera {
    /// Position of the camera.
    pub place: [f32; 3],
    /// Point in the middle of the picture.
    pub target: [f32; 3],
    /// One over the distance of the sharp plane.
    pub focus: f32,
}

/// The value a share `k` of the way from `a` to `b`.
pub fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// Goes from 0 at `a` to 1 at `b` seconds with a soft start and end, which suits a camera.
pub fn ease(a: f32, b: f32, t: f32) -> f32 {
    let x = ((t - a) / (b - a)).clamp(0.0, 1.0);
    x * x * x * (x * (6.0 * x - 15.0) + 10.0)
}

/// Goes from 0 at `a` to 1 at `b`, as `smoothstep` in WGSL.
pub fn smoothstep(a: f32, b: f32, t: f32) -> f32 {
    let k = ((t - a) / (b - a)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Angle that goes round once in the film: a wave of a whole multiple of it loops.
pub fn turn(t: f32) -> f32 {
    TAU * t / LENGTH
}

/// Strength of the wind from 0 to 1 at `t` seconds for what the gusts reach `lag` later. The same as in the shader.
pub fn gust(t: f32, lag: f32) -> f32 {
    0.5 + 0.30 * (2.0 * turn(t) - lag).sin() + 0.20 * (5.0 * turn(t) - 2.0 * lag + 1.0).sin()
}

/// How far a lamp on a chain of `long` metres swings in the wind, `beats` times per film: aside and up.
pub fn swing(t: f32, long: f32, beats: f32, lag: f32) -> [f32; 2] {
    let wind = gust(t, lag);
    let angle = 0.10 + 0.30 * wind + (0.10 + 0.22 * wind) * (beats * turn(t) + lag * 3.0).sin();
    [long * angle.sin(), long * (1.0 - angle.cos())]
}

/// Light of the lightning in the sky: two strikes of two soft pulses each.
pub fn lightning(t: f32) -> f32 {
    /// Start in seconds, height and duration of every pulse.
    const PULSES: [[f32; 3]; 4] = [
        [6.62, 0.55, 0.10],
        [6.88, 1.0, 0.24],
        [10.02, 0.45, 0.08],
        [10.20, 0.75, 0.42],
    ];
    let light: f32 = PULSES
        .iter()
        .map(|&[start, high, long]| {
            if t < start - 0.03 {
                0.0
            } else {
                high * ((t - start + 0.03) / 0.03).min(1.0) * (-(t - start).max(0.0) / long).exp()
            }
        })
        .sum();
    light.min(1.2) * 0.34
}

/// Light of the lightning out of the staff.
pub fn strike(t: f32) -> f32 {
    let light = [[0.0, 1.0, 0.20], [0.34, 0.80, 0.30]]
        .iter()
        .map(|&[start, high, long]: &[f32; 3]| {
            let since = t - STRIKE - start;
            if since < 0.0 {
                0.0
            } else {
                high * (-since / long).exp()
            }
        })
        .fold(0.0, f32::max);
    if light > 0.01 { light } else { 0.0 }
}

/// How the blow of the staff shakes the camera, in metres.
fn shake(t: f32) -> [f32; 2] {
    let since = t - STRIKE;
    if since <= 0.0 {
        return [0.0; 2];
    }
    let strength = 0.030 * (-since / 0.42).exp() * (since / 0.03).min(1.0);
    [
        strength * ((since * 47.0).sin() + 0.6 * (since * 83.0 + 1.0).sin()),
        strength * ((since * 59.0 + 0.6).sin() + 0.5 * (since * 101.0).sin()),
    ]
}

/// How far the logo is there, from 0 to 1. The light of the scene steps back behind it.
pub fn logo_shown(t: f32) -> f32 {
    1.0 - ease(0.6, 1.6, t) * (1.0 - ease(10.0, 11.0, t))
}

/// How far the logo is out of focus, from 0 to 1.
pub fn logo_blur(t: f32) -> f32 {
    if t < 5.0 {
        ease(0.5, 1.7, t)
    } else {
        1.0 - ease(9.9, 11.1, t)
    }
}

/// The camera at `t` seconds: one crane move out of the reeds, up over the pier and back, with the focus going from the
/// logo to the wizard, the village, the rain near the lens and back to the logo.
pub fn camera(t: f32) -> Camera {
    let turn = turn(t);
    let along = 0.5 - 0.5 * turn.cos();
    let up = 0.5 - 0.5 * (turn - 0.7).cos();
    let [mut x, mut y] = shake(t);
    x += 0.0030 * gust(t, 0.0) * ((13.0 * turn).sin() + 0.7 * (19.0 * turn + 1.0).sin());
    y += 0.0022 * gust(t, 0.4) * ((11.0 * turn + 2.0).sin() + 0.7 * (23.0 * turn).sin());
    let place = [
        mix(-0.95, -0.15, along) + 0.3 * x,
        mix(0.78, 1.52, up) + 0.3 * y,
        mix(-0.55, 0.95, along),
    ];
    let target = [
        mix(0.10, 0.36, along) + 1.6 * x,
        mix(0.86, 1.10, along) + 1.6 * y,
        7.0,
    ];
    let wizard = 1.0 / (WIZARD[1] - place[2]);
    let mut focus = mix(LOGO_FOCUS, wizard, ease(0.7, 2.1, t));
    focus = mix(focus, VILLAGE_FOCUS, ease(5.0, 6.3, t));
    focus = mix(focus, LOGO_FOCUS * 0.9, ease(7.7, 9.0, t));
    focus = mix(focus, LOGO_FOCUS, ease(9.8, 11.0, t));
    Camera {
        place,
        target,
        focus,
    }
}
