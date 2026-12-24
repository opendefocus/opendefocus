//! What stands in the scene besides the wizard, the pier and the lake: the lamps, the reeds, the village and the boats.
use crate::motion::{LENGTH, STRIKE, gust, smoothstep, strike, swing, turn};
use std::f32::consts::TAU;

/// Where the wizard stands: `x` and `z` in metres.
pub const WIZARD: [f32; 2] = [0.80, 5.35];
/// Height of the lake in metres.
const LAKE: f32 = -0.30;
/// The boats: `x`, `z`, size and seed.
const BOATS: [[f32; 4]; 4] = [
    [-9.2, 22.6, 1.0, 0.13],
    [-3.4, 22.9, 0.85, 0.47],
    [2.2, 22.3, 1.1, 0.71],
    [9.6, 22.7, 0.95, 0.29],
];
/// Number of the tall harbour lamp in [`lights`]. The shader knows it too.
const HARBOUR_LAMP: usize = 4;
/// Lamps farther than this in metres stand on posts of the village.
const VILLAGE: f32 = 23.0;

/// A lamp: place, radius (all in metres), linear RGB light and a spare number.
pub type Light = [f32; 8];
/// A flat thing: place, height, then what its kind needs and the kind, as `card` in the shader reads them.
pub type Card = [f32; 8];

/// A small random number generator, so that the scene is the same on every computer.
struct Random(u32);

impl Random {
    /// The next number from 0 to 1.
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
}

/// Height of the far shore. The same as in the shader.
fn shore(x: f32, z: f32) -> f32 {
    let hill = ((z - 24.0) / 12.0).clamp(0.0, 1.0);
    let edge = ((z - 23.5) / 1.5).clamp(0.0, 1.0);
    -0.34
        + 0.13 * edge * edge * (3.0 - 2.0 * edge)
        + 3.3 * hill * hill
        + hill * (1.1 * (x * 0.23 + 0.6).sin() + 0.5 * (x * 0.61 + z).sin())
        + 0.05 * (x * 1.7 + z * 3.0).sin()
}

/// The lantern and the lamps where they hang without wind, with the flicker of the lantern at `t` seconds.
fn lamps_at_rest(t: f32) -> Vec<Light> {
    let mut lights = Vec::new();
    let mut random = Random(918_273);
    let flicker =
        1.0 + 0.05 * (12.0 * TAU * t / LENGTH).sin() + 0.04 * (31.0 * TAU * t / LENGTH).sin();
    lights.push([
        WIZARD[0] - 0.49,
        0.545,
        WIZARD[1],
        0.040,
        170.0 * flicker,
        74.0 * flicker,
        19.0 * flicker,
        0.0,
    ]);
    // Three lamps along the quay.
    for i in 0..13usize {
        let x = -15.0 + 2.5 * i as f32 + 1.3 * random.next();
        let light = 60.0 * (0.5 + 0.8 * random.next());
        let color = [
            [1.0, 0.47, 0.13],
            [1.0, 0.56, 0.20],
            [1.0, 0.38, 0.10],
            [0.50, 0.72, 1.0],
        ][(random.next() * 3.99) as usize];
        let z = 24.2 + 3.0 * random.next().powi(2);
        if [2, 5, 11].contains(&i) {
            lights.push([
                x,
                shore(x, z) + 0.85,
                z - 0.1,
                0.055,
                light * color[0],
                light * color[1],
                light * color[2],
                0.0,
            ]);
        }
    }
    // The tall harbour lamp in the mist behind the wizard, bright enough to flare on the wet lens.
    lights.push([-4.7, 3.0, 21.0, 0.10, 640.0, 290.0, 78.0, 0.0]);
    // Small street lamps along the quay and up the hill, too weak to flare.
    for i in 0..8usize {
        let x = -13.0 + 3.7 * i as f32 + 1.8 * random.next();
        let z = if i % 3 == 1 {
            28.6 + random.next()
        } else {
            24.35 + 0.4 * random.next()
        };
        let light = 9.0 + 16.0 * random.next();
        lights.push([
            x,
            shore(x, z) + 0.80,
            z,
            0.070,
            light,
            0.50 * light,
            0.15 * light,
            0.0,
        ]);
    }
    // Two lamps on the posts of the pier.
    for (x, z) in [(-0.04, 6.05), (1.28, 3.15)] {
        lights.push([x, 0.76, z, 0.030, 60.0, 26.0, 6.4, 0.0]);
    }
    lights
}

/// How far the wizard's hand carries the lantern aside and forward. The figure in the shader moves the same way.
fn lantern_offset(t: f32) -> [f32; 2] {
    let turn = turn(t);
    let since = t - STRIKE;
    let blast = if since > 0.0 {
        (-1.5 * since).exp() * (9.0 * since).sin()
    } else {
        0.0
    };
    let weight = smoothstep(3.52, 3.76, t) * (1.0 - smoothstep(4.0, 5.3, t))
        - 0.75 * smoothstep(2.45, 3.45, t) * (1.0 - smoothstep(3.50, 3.72, t));
    let wind = gust(t, 0.0);
    let height = 0.42f32;
    let aside = 0.030 * wind
        + (0.012 + 0.030 * wind) * (8.0 * turn).sin()
        + 0.022 * wind * height * height
        + (0.02 + 0.09 * wind) * (1.0f32 - height / 0.55).powi(2)
        + 0.045 * blast
        + (0.020 * (2.0 * turn + 0.6).sin() + 0.007 * (5.0 * turn).sin() + 0.060 * weight)
            * height
            * (0.6 + 0.5 * height);
    [aside, 0.10 * weight * height * height]
}

/// Every lamp at `t` seconds, the lantern of the wizard first.
pub fn lights(t: f32) -> Vec<Light> {
    let mut lights = lamps_at_rest(t);
    // Everything that hangs swings in the wind, and flickers.
    for (i, light) in lights.iter_mut().enumerate().skip(1) {
        let lag = 0.16 * light[0];
        let (long, beats) = if i == HARBOUR_LAMP {
            (0.85, 5.0)
        } else if light[2] > 20.0 {
            (0.30, 7.0 + (i % 3) as f32)
        } else {
            (0.11, 11.0 + (i % 2) as f32)
        };
        let [x, y] = swing(t, long, beats, lag);
        light[0] += x;
        light[1] += y;
        let glow =
            1.0 + 0.10 * ((17 + i % 5) as f32 * TAU * t / LENGTH + i as f32).sin() * gust(t, lag);
        for color in &mut light[4..7] {
            *color *= glow;
        }
    }
    for [x, z, size, seed] in BOATS {
        let turn = turn(t);
        let up = 0.050 * (5.0 * turn + seed * 9.0).sin() + 0.020 * (9.0 * turn + seed * 31.0).sin();
        let lean = -(0.10 * (5.0 * turn + seed * 9.0 + 1.3).sin()
            + 0.045 * (8.0 * turn + seed * 17.0).sin());
        let (mast, high) = (-0.55 * 0.95 * size, 1.0 * size);
        lights.push([
            x + mast * lean.cos() + high * lean.sin(),
            LAKE + up - mast * lean.sin() + high * lean.cos(),
            z - 0.05,
            0.060,
            24.0,
            12.5,
            4.0,
            0.0,
        ]);
    }
    let [aside, forward] = lantern_offset(t);
    lights[0][0] += aside;
    lights[0][2] += forward;
    let strike = strike(t);
    if strike > 0.0 {
        for (y, light) in [(1.42, 820.0), (0.16, 160.0)] {
            lights.push([
                WIZARD[0] + 0.38,
                y,
                WIZARD[1] + 0.05,
                0.045,
                0.50 * light * strike,
                0.68 * light * strike,
                1.25 * light * strike,
                0.0,
            ]);
        }
    }
    lights
}

/// The reeds and the grass on the banks near the camera.
fn reeds(random: &mut Random) -> Vec<Card> {
    let mut cards = Vec::new();
    for i in 0..150 {
        let left = i % 5 < 3;
        let z = 1.25 + 4.2 * random.next().powf(1.3);
        let reach = 0.60 * z;
        let x = if left {
            -reach * (1.02 - 0.75 * random.next().powi(2)) - 0.18
        } else {
            reach * (1.04 - 0.36 * random.next().powi(2)) + 0.32
        };
        let cattail = random.next() < 0.20;
        let size = if cattail {
            0.62 + 0.25 * random.next()
        } else {
            0.35 + 0.45 * random.next()
        } * (0.75 + 0.10 * z);
        cards.push([
            x,
            -0.22 + 0.04 * random.next(),
            z,
            size,
            0.42 * (random.next() - 0.45),
            0.0075 + 0.006 * random.next(),
            random.next(),
            f32::from(cattail),
        ]);
    }
    for i in 0..420 {
        let left = i % 5 < 3;
        let z = 2.0 + 5.0 * random.next();
        let x = if left {
            -1.45 - 2.6 * random.next() - 0.12 * z
        } else {
            3.4 + 2.2 * random.next()
        };
        cards.push([
            x,
            0.0 + 0.08 * random.next(),
            z,
            0.13 + 0.17 * random.next(),
            0.7 * (random.next() - 0.5),
            0.007 + 0.005 * random.next(),
            random.next(),
            0.0,
        ]);
    }
    cards
}

/// The houses in three rows up the hill, with two towers above them.
fn village(random: &mut Random, cards: &mut Vec<Card>) {
    for (count, z0, x0, step) in [
        (12usize, 26.0, -13.4, 2.25),
        (11, 29.4, -12.4, 2.25),
        (7, 32.6, -9.0, 2.6),
    ] {
        for i in 0..count {
            let x = x0 + step * i as f32 + 0.7 * (random.next() - 0.5);
            let z = z0 + 0.9 * random.next();
            let wall = if random.next() < 0.45 { 1.95 } else { 1.12 };
            cards.push([
                x,
                shore(x, z) - 0.08,
                z,
                wall + 0.75 + 0.45 * random.next(),
                0.78 + 0.30 * random.next(),
                wall,
                random.next(),
                3.0,
            ]);
        }
    }
    for [x, z, high, wide, seed] in [[-2.3, 33.4, 3.4, 0.52, 0.37], [8.2, 30.8, 2.6, 0.42, 0.71]] {
        cards.push([x, shore(x, z) - 0.1, z, high, wide, 0.0, seed, 4.0]);
    }
}

/// Every flat thing at `t` seconds, and the number of the first one on the lake or beyond it.
pub fn cards(t: f32) -> (Vec<Card>, usize) {
    let mut random = Random(5_551);
    let mut cards = reeds(&mut random);
    let far = cards.len();
    village(&mut random, &mut cards);
    // Every lamp of the village stands on a post, and the harbour lamp hangs from a tall one.
    for lamp in lamps_at_rest(0.0).iter().filter(|lamp| lamp[2] > VILLAGE) {
        let foot = shore(lamp[0], lamp[2]).min(0.02);
        cards.push([
            lamp[0],
            foot,
            lamp[2] + 0.12,
            lamp[1] - foot + 0.20,
            0.018,
            0.0,
            0.0,
            6.0,
        ]);
    }
    let lamp = lights(t)[HARBOUR_LAMP];
    let foot = -5.32;
    cards.push([
        foot,
        LAKE,
        21.05,
        3.0 + 0.85 - LAKE,
        lamp[0] - foot,
        lamp[1] - LAKE,
        0.0,
        7.0,
    ]);
    for [x, z, size, seed] in BOATS {
        cards.push([x, LAKE, z, size, 0.95 * size, 0.0, seed, 5.0]);
    }
    // Conifers on the hill.
    for _ in 0..90 {
        let z = 30.0 + 6.5 * random.next();
        let x = (random.next() * 2.0 - 1.0) * 23.0;
        let size = 1.5 + 2.6 * random.next().powi(2);
        cards.push([
            x,
            shore(x, z) - 0.05,
            z,
            size,
            0.21 * size,
            0.0,
            random.next(),
            2.0,
        ]);
    }
    (cards, far)
}
