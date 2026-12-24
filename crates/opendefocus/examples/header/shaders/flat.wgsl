// Flat things: reeds, conifers, towers, posts and boats.

// How far a boat rides up on the waves, in metres.
fn heave(seed: f32) -> f32 {
    return 0.050 * sin(5.0 * phase() + seed * 9.0) + 0.020 * sin(9.0 * phase() + seed * 31.0);
}

// How far a boat leans, in radians.
fn rock(seed: f32) -> f32 {
    return 0.10 * sin(5.0 * phase() + seed * 9.0 + 1.3) + 0.045 * sin(8.0 * phase() + seed * 17.0);
}

// A blade of grass, or a cattail.
fn reed(c: Card, u: vec2<f32>, h: ptr<function, Hit>) -> bool {
    let s = c.place.w;
    let seed = c.form.z;
    let kind = i32(c.form.w);
    if u.y < 0.0 || u.y > s {
        return false;
    }
    let y = u.y / s;
    let wind = gust(0.5 * c.place.x + 0.6 * seed);
    let sway = 0.05 + 0.34 * wind + (0.015 + 0.035 * wind) * sin(floor(9.0 + 5.0 * seed) * phase() + seed * 40.0);
    let x = u.x - (c.form.x + sway) * y * y * s;
    if kind == 0 {
        let w = c.form.y * (1.0 - pow(y, 2.2)) * smoothstep(-0.25, 0.25, y);
        if abs(x) > w || w < 0.0009 * (*h).t {
            return false;
        }
        let v = x / w;
        (*h).col = mix(vec3<f32>(0.020, 0.055, 0.085), vec3<f32>(0.080, 0.190, 0.190), y)
            * (0.72 + 0.35 * abs(v) + 0.25 * step(0.0, v));
        (*h).thick = 0.55;
        return true;
    }
    let head = smoothstep(0.0, 0.02, y - 0.74) * smoothstep(0.0, 0.02, 0.93 - y);
    let w = mix(c.form.y * 0.42, c.form.y * 2.3, head);
    if abs(x) > w {
        return false;
    }
    let v = x / w;
    (*h).col = mix(vec3<f32>(0.050, 0.110, 0.110),
        vec3<f32>(0.200, 0.100, 0.060) * (0.7 + 0.5 * noise(u * 260.0)), head) * (1.0 - 0.55 * v * v);
    (*h).thick = 0.35;
    return true;
}

// A conifer.
fn conifer(c: Card, u: vec2<f32>, h: ptr<function, Hit>) -> bool {
    let s = c.place.w;
    let seed = c.form.z;
    let y = u.y / s;
    if y < 0.0 || y > 1.0 {
        return false;
    }
    let w = c.form.x;
    if abs(u.x) > w {
        return false;
    }
    if y < 0.10 {
        (*h).col = vec3<f32>(0.03, 0.025, 0.04);
        return abs(u.x) < 0.035 * s;
    }
    let k = (y - 0.10) / 0.90;
    let rows = 8.0 + floor(seed * 4.0);
    let f = fract(k * rows + 0.25 * sin(u.x * 9.0 / w + seed * 30.0));
    let jag = 0.10 * (noise(vec2<f32>(u.x / w * 17.0, k * rows * 2.0 + seed * 50.0)) - 0.5);
    let edge = w * (pow(1.0 - k, 0.9) * (0.66 + 0.34 * (1.0 - f)) + jag * (1.0 - k));
    if abs(u.x) > edge {
        return false;
    }
    let v = u.x / max(edge, 1e-3);
    let snow = smoothstep(0.62, 0.95, 1.0 - f + 0.45 * noise(u * 14.0 / s * 3.0));
    (*h).col = mix(vec3<f32>(0.014, 0.040, 0.075) * (0.5 + noise(u * 55.0 / s)), vec3<f32>(0.055, 0.110, 0.190),
        0.55 * snow * (0.5 - 0.5 * v * sign(MOON.x) * -1.0));
    (*h).thick = 0.2;
    return true;
}

// A tower with a gallery and a pointed roof.
fn tower(c: Card, u: vec2<f32>, h: ptr<function, Hit>) -> bool {
    let s = c.place.w;
    let seed = c.form.z;
    let w = c.form.x;
    if u.y < -0.5 || u.y > s * 1.45 || abs(u.x) > 2.2 * w {
        return false;
    }
    var hw = w * (1.0 - 0.18 * u.y / s);
    let gallery = u.y > 0.84 * s && u.y < s;
    if gallery {
        hw = w * 1.18;
    }
    if u.y > s {
        let k = (u.y - s) / (0.45 * s);
        if abs(u.x - 0.06 * w * k * k * 3.0) > 1.38 * w * pow(1.0 - k, 1.25) {
            return false;
        }
        (*h).col = vec3<f32>(0.045, 0.055, 0.230)
            * (0.55 + 0.6 * noise(vec2<f32>(u.x * 14.0, floor(k * 26.0) * 5.0))) * (1.15 - 0.6 * u.x / w);
        return true;
    }
    if gallery && u.y > 0.97 * s && fract(u.x / w * 3.0) > 0.55 {
        return false;
    }
    if abs(u.x) > hw {
        return false;
    }
    let row = floor(u.y * 5.5);
    let brick = hash(vec2<f32>(floor(u.x * 5.0 + 0.5 * (row % 2.0)), row));
    (*h).col = vec3<f32>(0.155, 0.155, 0.250) * (0.62 + 0.45 * brick)
        * (1.0 - 0.45 * pow(u.x / hw, 2.0) - 0.2 * u.x / hw);
    if gallery {
        let a = vec2<f32>((fract(u.x / hw * 2.0 + 0.5) - 0.5) * hw * 0.5, u.y - 0.905 * s);
        let win = window(a, vec2<f32>(0.115, 0.30), seed);
        if win.x > 0.0 && abs(u.x) < 0.8 * hw {
            (*h).own = vec3<f32>(6.4, 3.0, 0.85) * win.y;
        }
    } else {
        let k = floor(u.y / 1.25);
        let a = vec2<f32>(u.x - 0.35 * w * sin(k * 2.4), u.y - (k + 0.6) * 1.25);
        if length(max(abs(a) - vec2<f32>(0.03, 0.12), vec2<f32>(0.0))) < 0.09 {
            (*h).own = vec3<f32>(5.4, 2.4, 0.65) * (0.6 + 0.5 * sin(k * 5.0));
        }
    }
    return true;
}

// The post of a street lamp.
fn post(c: Card, u: vec2<f32>, h: ptr<function, Hit>) -> bool {
    let s = c.place.w;
    let y = u.y / s;
    if y < 0.0 || y > 1.02 {
        return false;
    }
    let w = c.form.x * (1.0 + 1.6 * exp(-y * 14.0));
    let cap = c.form.x * 3.2 * smoothstep(0.985, 1.0, y);
    if abs(u.x) > max(w, cap) {
        return false;
    }
    (*h).col = vec3<f32>(0.050, 0.045, 0.045) * (1.0 - 0.6 * abs(u.x) / w);
    (*h).thick = 0.3;
    return true;
}

// The post of the harbour lamp, with the arm and the chain that it swings on.
fn harbour_post(c: Card, u: vec2<f32>, h: ptr<function, Hit>) -> bool {
    let s = c.place.w;
    let at = vec2<f32>(0.62, s);
    if abs(u.x) < 0.050 + 0.16 * exp(-u.y * 3.0) && u.y > 0.0 && u.y < s + 0.10 {
        (*h).col = vec3<f32>(0.050, 0.045, 0.045);
        (*h).thick = 0.3;
        return true;
    }
    let arm = abs(u.y - s + 0.05 * sin(u.x * 5.0)) < 0.030 && u.x > 0.0 && u.x < at.x;
    let stay = abs(u.y - s + 0.55 - 0.85 * u.x) < 0.022 && u.x > 0.0 && u.x < 0.62;
    let to = vec2<f32>(c.form.x, c.form.y) - at;
    let v = u - at;
    let f = clamp(dot(v, to) / dot(to, to), 0.0, 1.0);
    let chain = length(v - to * f) < 0.014;
    let cap = abs(u.x - c.form.x) < 0.15 * smoothstep(0.24, 0.08, u.y - c.form.y) && u.y > c.form.y + 0.08
        && u.y < c.form.y + 0.24;
    if arm || stay || chain || cap {
        (*h).col = vec3<f32>(0.050, 0.045, 0.045);
        (*h).thick = 0.3;
        return true;
    }
    return false;
}

// A boat with a mast and somebody in a cloak.
fn boat(c: Card, q: vec2<f32>, h: ptr<function, Hit>) -> bool {
    let s = c.place.w;
    let seed = c.form.z;
    let w = c.form.x;
    let u = rot(rock(seed)) * (q - vec2<f32>(0.0, heave(seed)));
    let v = u.x / w;
    if abs(v) > 1.0 {
        return false;
    }
    let rim = 0.17 * s + 0.24 * s * v * v;
    let keel = -0.12 * s + 0.20 * s * pow(abs(v), 5.0);
    if u.y < rim && u.y > keel {
        (*h).col = vec3<f32>(0.060, 0.042, 0.038)
            * (0.55 + 0.5 * step(0.25, fract((u.y - 0.20 * s * v * v) * 16.0 / s)))
            + 0.05 * smoothstep(rim - 0.03, rim, u.y);
        return true;
    }
    if abs(u.x + 0.55 * w) < 0.016 && u.y > 0.0 && u.y < 0.95 * s {
        (*h).col = vec3<f32>(0.10, 0.07, 0.06);
        return true;
    }
    let b = u - vec2<f32>(0.18 * w, 0.40 * s);
    let cloak = 0.17 * s * (1.0 - 0.62 * smoothstep(-0.2, 0.34, b.y / s));
    let hood = b - vec2<f32>(0.0, 0.40 * s);
    if (b.y > -0.25 * s && b.y < 0.36 * s && abs(b.x) < cloak) || length(hood) < 0.085 * s
        || (hood.y > 0.02 * s && hood.y < 0.30 * s
        && abs(hood.x - 0.25 * hood.y * hood.y / s) < 0.13 * s * (1.0 - hood.y / (0.30 * s)))
        || (abs(hood.y - 0.03 * s) < 0.014 * s && abs(hood.x) < 0.17 * s) {
        (*h).col = vec3<f32>(0.05, 0.045, 0.10);
        return true;
    }
    return false;
}

// The flat thing `c` at `q` in its plane: whether it is there, with its colour and own light in `h`.
fn card(c: Card, q: vec2<f32>, h: ptr<function, Hit>) -> bool {
    let u = q - c.place.xy;
    switch i32(c.form.w) {
        case 0, 1: {
            return reed(c, u, h);
        }
        case 2: {
            return conifer(c, u, h);
        }
        case 4: {
            return tower(c, u, h);
        }
        case 5: {
            return boat(c, u, h);
        }
        case 6: {
            return post(c, u, h);
        }
        default: {
            return harbour_post(c, u, h);
        }
    }
}

// The nearest flat thing from number `first` on.
fn flat_things(o: vec3<f32>, d: vec3<f32>, first: u32, most: f32) -> Hit {
    var best = Hit(most, vec3<f32>(0.0), vec3<f32>(0.0), 0.0);
    if d.z < 0.02 {
        return best;
    }
    for (var i = first; i < arrayLength(&cards); i++) {
        let c = cards[i];
        // Houses are solid.
        if c.form.w == 3.0 {
            let mid = (c.place.z + c.form.x - o.z) / d.z;
            if mid < 0.0 || abs(o.x + d.x * mid - c.place.x) > 2.6 * c.form.x + 0.4 {
                continue;
            }
            var h = Hit(0.0, vec3<f32>(0.0), vec3<f32>(0.0), 0.0);
            if house(o, d, c, best.t, &h) {
                best = h;
            }
            continue;
        }
        let t = (c.place.z - o.z) / d.z;
        if t < 0.05 || t >= best.t {
            continue;
        }
        let q = o.xy + d.xy * t;
        if abs(q.x - c.place.x) > c.place.w * 1.3 + 0.3 {
            continue;
        }
        var h = Hit(t, vec3<f32>(0.0), vec3<f32>(0.0), 0.0);
        if card(c, q, &h) {
            best = h;
        }
    }
    return best;
}

// Light on what the ray hits, for flat things and the shore.
fn flat_light(q: vec3<f32>, h: Hit, back: vec3<f32>) -> vec3<f32> {
    let n = normalize(vec3<f32>(0.0, 0.45, -1.0));
    var c = h.col * (vec3<f32>(0.010, 0.013, 0.022) + vec3<f32>(0.024, 0.030, 0.045) * h.thick * 0.55)
        * (1.0 + 7.0 * p.cam.w);
    let town = smoothstep(18.0, 24.0, q.z);
    c += h.col * lamps(q, n, 0.5) * mix(0.9, 7.0, town);
    // light of the big lamp in the wet air, and of the windows, on the houses
    c += town * h.col * (vec3<f32>(0.060, 0.034, 0.018) * exp(-max(q.y - LEVEL, 0.0) * 0.30)
        + vec3<f32>(0.010, 0.014, 0.026));
    let v = lights[0].pos.xyz - q;
    let d2 = dot(v, v);
    c += h.col * lights[0].col.rgb * 0.0050 * 0.7 / (d2 + 0.05);
    return c + h.own;
}
