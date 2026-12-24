// Lamps in the wet air, mist, sparks, waves and rain.

// Lights along a ray before `most`: colour, and how much of what lies behind they hide. Kind 1 is a paper lantern.
struct Glow {
    col: vec3<f32>, cover: f32, t: f32
}

// How much taller than wide the reflection of a lamp is on ripples too fine for a pixel.
var<private> tall: f32 = 1.0;

// The lamps and boats along a ray, as the lens sees them: discs of light.
fn glow(o: vec3<f32>, d: vec3<f32>, most: f32, pixel: f32) -> Glow {
    var g = Glow(vec3<f32>(0.0), 0.0, most);
    for (var i = 0u; i < arrayLength(&lights); i++) {
        let l = lights[i];
        let v = l.pos.xyz - o;
        let t = dot(v, d);
        if t < 0.05 || t > most {
            continue;
        }
        let e = o + d * t - l.pos.xyz;
        let r = max(l.pos.w, pixel * t);
        if l.col.w > 0.5 && l.pos.w > 2.0 * pixel * t {
            let s = l.pos.w;
            let u = vec2<f32>(length(vec2<f32>(e.x, e.z)) * sign(e.x), e.y) / s;
            let y = u.y;
            if abs(y) > 1.25 {
                continue;
            }
            let w = mix(0.70, 0.95, smoothstep(-1.25, 0.9, y))
                * sqrt(max(1.0 - pow(max(y - 0.55, 0.0) / 0.70, 2.0), 0.0));
            if abs(u.x) > w {
                continue;
            }
            let a = u.x / w;
            let fire = exp(-(a * a * 0.8 + (y + 1.0) * (y + 1.0) * 0.55) * 1.5);
            let rib = 0.88 + 0.12 * smoothstep(0.02, 0.08, abs(fract(asin(clamp(a, -1.0, 1.0)) * 1.9 + 0.5) - 0.5));
            let paper = 0.92 + 0.16 * noise(u * 9.0 + f32(i));
            let col = l.col.rgb * mix(vec3<f32>(0.90, 0.60, 0.40), vec3<f32>(1.0, 1.10, 1.30), fire * fire)
                * (0.10 + 1.5 * fire * fire) * rib * paper * (0.55 + 0.45 * sqrt(max(1.0 - a * a, 0.0)));
            g.col = g.col * 0.0 + col;
            g.cover = 1.0;
            g.t = min(g.t, t);
            continue;
        }
        let len = length(vec3<f32>(e.x, e.y / tall, e.z));
        if len > r {
            continue;
        }
        let share = l.pos.w * l.pos.w / (r * r * tall);
        g.col += l.col.rgb * share * smoothstep(r, 0.6 * r, len) * (1.0 - g.cover * step(g.t, t));
        g.t = min(g.t, t);
    }
    return g;
}

// Light that the mist scatters towards the camera from the lamps along the ray.
fn halo(o: vec3<f32>, d: vec3<f32>, most: f32) -> vec3<f32> {
    var c = vec3<f32>(0.0);
    for (var i = 0u; i < arrayLength(&lights); i++) {
        let l = lights[i];
        let v = l.pos.xyz - o;
        let t = dot(v, d);
        let h = sqrt(max(dot(v, v) - t * t, 1e-4));
        let reach = 1.2 + 0.085 * t;
        if h > 5.0 * reach {
            continue;
        }
        let along = (atan((most - t) / h) + atan(t / h)) / h;
        c += l.col.rgb * l.pos.w * l.pos.w * along * exp(-h / reach) * smoothstep(5.0, 2.0, h / reach);
    }
    return c * 0.020;
}

// Colour of the mist at elevation `el` and azimuth `x`, `t` metres deep: warm above the village.
fn mist_color(el: f32, x: f32, t: f32) -> vec3<f32> {
    let warm = smoothstep(3.0, 24.0, t) * exp(-max(el, 0.0) * 5.5) * (0.35 + 0.65 * exp(-pow((x + 0.16) * 1.7, 2.0)));
    return vec3<f32>(0.0045, 0.0062, 0.0105) * (1.0 + 7.0 * p.cam.w) + vec3<f32>(0.030, 0.0118, 0.0030) * warm;
}

// What the mist leaves of the colour `c` at `q`, `t` metres away.
fn haze(c: vec3<f32>, q: vec3<f32>, t: f32) -> vec3<f32> {
    let low = exp(-max(q.y - LEVEL, 0.0) * 0.38);
    let v = q - p.cam.xyz;
    let el = v.y / max(length(v.xz), 0.1);
    let x = v.x / max(v.z, 0.05);
    let bank = 0.45 + 1.1 * fbm(vec2<f32>(q.x * 0.20, q.y * 0.6 + q.z * 0.1) + drift(0.13));
    return mix(mist_color(el, x, t), c, exp(-t * (0.015 + 0.046 * low * bank)));
}

// The lightning out of the staff: a jagged stroke with forks into the sky, and thin arcs along the wood.
fn jag(y: f32, seed: f32) -> f32 {
    return (noise(vec2<f32>(y * 1.9, seed)) - 0.5) * 0.95 * min(y * 1.6, 1.0)
        + (noise(vec2<f32>(y * 8.0, seed + 5.0)) - 0.5) * 0.26 * min(y * 5.0, 1.0)
        + (noise(vec2<f32>(y * 31.0, seed + 9.0)) - 0.5) * 0.07 * min(y * 9.0, 1.0);
}

// The lightning out of the staff along a ray.
fn arc(o: vec3<f32>, d: vec3<f32>, most: f32, pixel: f32) -> Glow {
    var g = Glow(vec3<f32>(0.0), 0.0, most);
    let power = strike();
    if power <= 0.0 || abs(d.z) < 1e-3 {
        return g;
    }
    let tip = foot() + vec3<f32>(-0.03, 1.28, -0.02);
    let t = (tip.z - o.z) / d.z;
    if t < 0.05 || t > most {
        return g;
    }
    let q = o + d * t - tip;
    let seed = 3.0 + 11.0 * floor(since() / 0.17);
    let wide = max(0.0075, pixel * t);
    var core = 0.0;
    var glow = 0.0;
    if q.y > 0.0 {
        let e = abs(q.x - jag(q.y, seed)) * 0.72;
        core = smoothstep(2.2 * wide, 0.5 * wide, e);
        glow = 0.05 / (0.05 + e) * exp(-e * 5.0);
        for (var i = 0; i < 5; i++) {
            let f = array<vec3<f32>, 5>(vec3<f32>(0.10, 0.75, 1.0), vec3<f32>(0.22, -0.95, 0.8),
                vec3<f32>(0.42, 1.35, 1.1), vec3<f32>(0.60, -1.2, 1.3), vec3<f32>(0.95, 0.8, 1.5))[i];
            let y = q.y - f.x;
            if y < 0.0 || y > f.z {
                continue;
            }
            let turn = select(-1.0, 1.0, hash(vec2<f32>(seed, f32(i))) > 0.35);
            let x = jag(f.x, seed) + f.y * turn * y + jag(y, seed + 40.0 + 7.0 * f32(i)) * 0.55;
            let b = abs(q.x - x) * 0.62;
            let k = (1.0 - y / f.z) * 0.5;
            core = max(core, k * smoothstep(1.5 * wide, 0.4 * wide, b));
            glow = max(glow, 0.45 * k * 0.03 / (0.03 + b) * exp(-b * 8.0));
        }
    } else if q.y > -1.28 {
        let y = -q.y;
        for (var i = 0; i < 2; i++) {
            let e = abs(q.x + 0.02 * y - 0.11 * (noise(vec2<f32>(y * 6.0, seed + 60.0 + 9.0 * f32(i))) - 0.5)
                - 0.03 * (noise(vec2<f32>(y * 29.0, seed + 70.0 + 9.0 * f32(i))) - 0.5));
            core = max(core, 0.35 * smoothstep(1.2 * wide, 0.3 * wide, e));
            glow = max(glow, 0.12 * 0.03 / (0.03 + e) * exp(-e * 12.0));
        }
    }
    g.col = power * (vec3<f32>(0.70, 0.84, 1.25) * 60.0 * core + vec3<f32>(0.26, 0.42, 1.15) * 1.7 * glow);
    if core > 0.01 {
        g.t = t;
    }
    return g;
}

// Sparks that fly off the planks.
fn sparks(o: vec3<f32>, d: vec3<f32>, most: f32, pixel: f32) -> Glow {
    var g = Glow(vec3<f32>(0.0), 0.0, most);
    let age = since();
    if age <= 0.0 || age > 1.3 {
        return g;
    }
    for (var i = 0; i < 70; i++) {
        let f = f32(i);
        let a = TAU * hash(vec2<f32>(f, 1.0));
        let out = 0.35 + 2.1 * hash(vec2<f32>(f, 2.0));
        let up = 1.0 + 3.6 * hash(vec2<f32>(f, 3.0));
        let long = 0.4 + 0.9 * hash(vec2<f32>(f, 4.0));
        if age > long {
            continue;
        }
        let v = vec3<f32>(cos(a) * out, up - 9.0 * age, sin(a) * out);
        let q = foot() + vec3<f32>(v.x * age, up * age - 4.5 * age * age, v.z * age);
        if q.y < LEVEL {
            continue;
        }
        // a short streak along the way it flies, as the shutter is open
        let s = q - o;
        let t = dot(s, d);
        if t < 0.05 || t > most {
            continue;
        }
        let along = v - d * dot(v, d);
        let e = o + d * t - q;
        let w = clamp(dot(e, along) / max(dot(along, along), 1e-4), -0.012, 0.012);
        let off = length(e - along * w);
        let r = max(0.0042, pixel * t);
        if off > r {
            continue;
        }
        let k = 1.0 - age / long;
        g.col += mix(vec3<f32>(1.0, 0.30, 0.06), vec3<f32>(1.0, 0.72, 0.38), k) * 46.0 * k * k * 0.0042 / r;
        g.t = min(g.t, t);
    }
    return g;
}

// The ring that the blow sends over wood and water: slope towards `x` and light.
fn blow(x: vec2<f32>) -> vec3<f32> {
    let age = since();
    if age <= 0.0 || age > 2.6 {
        return vec3<f32>(0.0);
    }
    let v = x - foot().xz;
    let l = length(v);
    let front = 4.2 * pow(age, 0.75);
    let w = 0.06 + 0.10 * age;
    let band = exp(-pow((l - front) / w, 2.0));
    let fade = exp(-1.7 * age);
    return vec3<f32>(v / max(l, 1e-3) * sin((l - front) * 5.0 / w) * band * 1.3 * exp(-0.9 * age), band * fade);
}

// Drops that burst on a surface at `x`, in cells of `cell` metres and dots of `size` metres.
fn bursts(x: vec2<f32>, cell: f32, size: f32) -> f32 {
    let q = x / cell;
    let c = floor(q);
    let h = hash(c + 5.0);
    let laps = floor(26.0 + 14.0 * h);
    let time = p.misc.x / 12.0 * laps + 9.0 * h;
    let age = fract(time);
    if age > 0.35 {
        return 0.0;
    }
    let k = wrap(floor(time), laps);
    let at = c + 0.2 + 0.6 * vec2<f32>(hash(c + k * 1.7), hash(c + k * 2.3 + 5.0));
    let l = length((q - at) * cell) / (size * (0.7 + 2.5 * age));
    return exp(-l * l) * (1.0 - age / 0.35);
}

// Waves that the storm drives over the lake: x: height, yz: slope, w: how close it is to breaking. Waves shorter than
// `finest` metres are left out. Each has the speed of a wave of its length in deep water, and fits the loop.
fn waves(x: vec2<f32>, finest: f32) -> vec4<f32> {
    var r = vec4<f32>(0.0);
    let patch_ = 0.80 + 0.9 * moving(x * vec2<f32>(0.22, 0.45), vec2<f32>(-0.45, 0.10));
    let push = 0.72 + 0.45 * gust(0.16 * x.x);
    for (var i = 0; i < 8; i++) {
        let w = array<vec3<f32>, 8>(vec3<f32>(6.0, 0.044, 0.35), vec3<f32>(8.0, 0.040, -0.55),
            vec3<f32>(10.0, 0.030, 0.10), vec3<f32>(13.0, 0.020, -0.95), vec3<f32>(17.0, 0.0125, 0.60),
            vec3<f32>(22.0, 0.0078, -0.25), vec3<f32>(29.0, 0.0046, 0.95), vec3<f32>(37.0, 0.0028, -0.70))[i];
        let speed = w.x * TAU / 12.0;
        let k = speed * speed / 9.81;
        let keep = smoothstep(0.6, 2.0, TAU / k / finest);
        if keep <= 0.0 {
            break;
        }
        let way = vec2<f32>(cos(w.z - 0.45), sin(w.z - 0.45));
        let bent = 0.55 * sin(0.31 * k * dot(x, vec2<f32>(-way.y, way.x)) + w.x);
        let a = k * dot(way, x) - w.x * phase() + bent + w.x * 1.7;
        let crest = exp(sin(a) - 1.0);
        let high = w.y * keep * push * mix(1.0, patch_, smoothstep(0.0, 4.0, f32(i)));
        r += vec4<f32>(high * (crest - 0.47), high * k * crest * cos(a) * way, high * k * crest);
    }
    return r;
}

// Distance along the ray to the waves, from the distance `flat_at` to the level lake.
fn to_water(o: vec3<f32>, d: vec3<f32>, flat_at: f32, pixel: f32) -> f32 {
    if flat_at > 24.0 {
        return flat_at;
    }
    let down = -d.y;
    let reach = 0.17 / down;
    var a = max(flat_at - reach, 0.05);
    let step_ = (flat_at + 0.6 * reach - a) / 14.0;
    var last = 1.0;
    var t = a;
    for (var i = 0; i < 15; i++) {
        let q = o + d * t;
        let high = q.y - LEVEL - waves(q.xz, pixel * t * 3.0).x;
        if high < 0.0 {
            if i == 0 {
                return t;
            }
            return t - step_ * high / (high - last);
        }
        last = high;
        t += step_;
    }
    return flat_at;
}

// Rings of raindrops on standing water: the slope that they add at `x`, and the splash of drops that land now.
fn rings(x: vec2<f32>, cell: f32) -> vec3<f32> {
    let q = x / cell;
    let home = floor(q);
    var r = vec3<f32>(0.0);
    for (var i = 0; i < 9; i++) {
        let c = home + vec2<f32>(f32(i % 3), f32(i / 3)) - 1.0;
        let h = hash(c + 17.0);
        let laps = floor(11.0 + 6.0 * h);
        let time = p.misc.x / 12.0 * laps + 9.0 * h;
        let age = fract(time);
        let k = wrap(floor(time), laps);
        let at = c + vec2<f32>(hash(c + k * 1.7), hash(c + k * 2.3 + 5.0));
        let v = (q - at) * cell;
        let l = length(v);
        let front = 0.26 * age;
        let wave = sin((l - front) * 95.0) * exp(-pow((l - front) * 26.0, 2.0)) * (1.0 - age) * (1.0 - age);
        r += vec3<f32>(v / max(l, 1e-4) * wave, exp(-pow(l / 0.012, 2.0)) * smoothstep(0.10, 0.0, age));
    }
    return r;
}

// Layers of rain between the lens and the logo.
const NEAR_RAIN: i32 = 6;

// Rain between the camera and `most`: streaks as long as the shutter is open, lit by the lamps and the lightning. They
// fade where the lens is not focused, as their light spreads there.
fn rain(o: vec3<f32>, d: vec3<f32>, most: f32, pixel: f32, first: i32, last: i32) -> vec3<f32> {
    var c = vec3<f32>(0.0);
    var z = 0.55 * pow(1.17, f32(first));
    for (var k = first; k < last; k++) {
        let t = z / d.z;
        if t > most {
            break;
        }
        let q = o + d * t;
        let f = f32(k);
        let cell = vec2<f32>(0.034 + 0.0065 * z, 1.25);
        let lean = 0.13 + 0.22 * gust(0.08 * z);
        var u = vec2<f32>(q.x + lean * (q.y - 0.8), q.y + 7.1875 * p.misc.x + f * 0.37);
        let col = floor(u.x / cell.x);
        u.y += hash(vec2<f32>(col, f)) * 9.0;
        let line_row = floor(u.y / cell.y);
        let row = wrap(line_row, 69.0);
        let h = hash(vec2<f32>(col + 31.0 * f, row));
        if h > 0.80 {
            let x = u.x - (col + 0.35 + 0.3 * hash(vec2<f32>(row, col + f))) * cell.x;
            let y = (u.y / cell.y - line_row - 0.5) * cell.y;
            let size = 0.0010 + 0.0010 * h;
            let spread = abs(p.size.w * (1.0 / z - p.look.w)) * z / p.size.z;
            let w = min(max(size, pixel * t) + 0.5 * spread, 0.17 * cell.x);
            let long = min(0.085 + 0.5 * spread, 0.22);
            let line = exp(-x * x / (w * w) - y * y / (long * long)) * size / (w * (1.0 + 170.0 * w));
            if line > 0.0005 {
                let v = lights[0].pos.xyz - q;
                let l = lights[0].col.rgb * 0.0062 / (dot(v, v) + 0.12);
                let toward = normalize(lights[4].pos.xyz - o);
                let back = pow(max(dot(toward, d), 0.0), 60.0) * lights[4].col.rgb * 0.00060;
                let sheet = 0.45 + 0.9 * gust(0.08 * z)
                    + 0.9 * moving(vec2<f32>(q.x * 0.55 - 0.3 * q.y, f), vec2<f32>(-2.6, 0.0));
                c += max(sheet, 0.1) * line * (vec3<f32>(0.010, 0.013, 0.020)
                    + mist_color(max(q.y - p.cam.y, 0.0) / z, q.x / z, 24.0) * 1.2 + back + l
                    + lamps(q, vec3<f32>(0.0), 1.0) * 0.8 + p.cam.w * vec3<f32>(0.22, 0.27, 0.42));
            }
        }
        z *= 1.17;
    }
    return c * 0.34;
}
