// The bank, the pier, the wizard and the trees: solid shapes, described by the distance to them.

// Near bank: land on the left and a little on the right, water in between under the pier.
fn ground(x: vec2<f32>) -> f32 {
    let edge = x.x + 0.35 * sin(x.y * 1.1) + 0.2 * sin(x.y * 2.7 + 1.0);
    let left = smoothstep(-0.75, -2.1, edge) * smoothstep(8.6, 6.6, x.y + 0.3 * sin(x.x * 2.0));
    let right = smoothstep(2.9, 4.2, edge) * smoothstep(9.6, 7.4, x.y);
    return -0.62 + 0.62 * max(left, right) + 0.16 * noise(x * 1.7) * max(left, right)
        + 0.05 * noise(x * 6.0) * max(left, right);
}

// The pier: its middle, the height of its planks and its end.
const PIER: vec3<f32> = vec3<f32>(0.62, 0.10, 6.25);

// The strike: the wizard lifts the staff and slams it on the pier.
const STRIKE: f32 = 3.75;

// Seconds since the blow of the staff.
fn since() -> f32 {
    return p.misc.x - STRIKE;
}

// Light of the lightning out of the staff. The same as in `motion.rs`.
fn strike() -> f32 {
    var s = 0.0;
    for (var i = 0; i < 2; i++) {
        let f = array<vec3<f32>, 2>(vec3<f32>(0.0, 1.0, 0.20), vec3<f32>(0.34, 0.80, 0.30))[i];
        if since() >= f.x {
            s = max(s, f.y * exp(-(since() - f.x) / f.z));
        }
    }
    return select(0.0, s, s > 0.01);
}

// How far the staff is up: a slow, heavy lift and a fast blow.
fn lift() -> f32 {
    let up = smoothstep(2.35, 3.40, p.misc.x);
    let down = clamp((p.misc.x - 3.54) / (STRIKE - 3.54), 0.0, 1.0);
    return 0.32 * up * (1.0 - down * down);
}

// The body follows: it leans back while the staff goes up, throws its weight on it, and slowly stands up again.
fn blowing() -> f32 {
    return select(0.0, exp(-since() * 1.5), since() > 0.0);
}

// How the body follows the staff: it leans back while the staff goes up, throws its weight on it, and slowly stands up
// again.
fn weight() -> f32 {
    let back = smoothstep(2.45, 3.45, p.misc.x) * (1.0 - smoothstep(3.50, 3.72, p.misc.x));
    let over = smoothstep(3.52, 3.76, p.misc.x) * (1.0 - smoothstep(4.0, 5.3, p.misc.x));
    return over - 0.75 * back;
}

// Where a point of the figure, relative to its feet, comes from in the figure at rest.
fn at_rest(w: vec3<f32>) -> vec3<f32> {
    let h = max(w.y, 0.0);
    let breath = sin(4.0 * phase());
    let sway = 0.020 * sin(2.0 * phase() + 0.6) + 0.007 * sin(5.0 * phase());
    let k = weight();
    var v = w;
    v.y += (0.055 * max(k, 0.0) - 0.006 * breath - 0.012 * max(-k, 0.0)) * smoothstep(0.0, 0.8, h);
    v.x -= (sway + 0.060 * k) * h * (0.6 + 0.5 * h);
    v.z -= 0.10 * k * h * h;
    let hem = clamp(1.0 - h / 0.55, 0.0, 1.0);
    v.x -= (0.02 + 0.09 * gust(0.0)) * hem * hem * smoothstep(0.0, 0.10, h) + 0.022 * gust(0.0) * h * h;
    return v;
}

// How far the lantern swings aside.
fn lantern_swing() -> f32 {
    return 0.030 * gust(0.0) + (0.012 + 0.030 * gust(0.0)) * sin(8.0 * phase())
        + 0.045 * blowing() * sin(9.0 * since());
}

// Where the staff hits the pier.
fn foot() -> vec3<f32> {
    return vec3<f32>(p.misc.y + 0.40, PIER.y + 0.03, p.misc.z + 0.07);
}

// The robe with its sleeves: distance and material, for a point `w0` relative to the feet of the wizard.
fn robe(w0: vec3<f32>) -> vec2<f32> {
    var w = w0;
    w = vec3<f32>(rot(0.5) * w.xz, w.y).xzy;
    let ang = atan2(w.z, w.x);
    let low = clamp(1.0 - w.y / 0.80, 0.0, 1.0);
    // wind in the cloth, and the blast that blows it out
    let wind = gust(0.0);
    let flap = low * low * ((0.012 + 0.034 * wind) * sin(3.0 * ang - 13.0 * phase() + 5.0 * w.y)
        + 0.050 * blowing() * (0.6 + sin(5.0 * ang + 22.0 * since()) * 0.8));
    let fold = low * (0.020 * sin(9.0 * ang + 2.0 * sin(3.0 * ang) + 0.5 * sin(2.0 * phase()))
        + 0.010 * sin(17.0 * ang)) + flap;
    var body = capsule(w, vec3<f32>(0.0, 0.10, 0.0), vec3<f32>(0.0, 0.66, 0.0), 0.29, 0.135) - fold;
    body = max(body, -w.y + 0.01);
    let shoulders = length((w - vec3<f32>(0.0, 0.70, 0.0)) / vec3<f32>(1.35, 0.75, 1.0)) * 0.9 - 0.150;
    body = smin(body, shoulders, 0.08);
    let arm = capsule(w, vec3<f32>(-0.17, 0.68, 0.0), vec3<f32>(-0.36, 0.55, 0.14), 0.065, 0.050);
    let sleeve = capsule(w, vec3<f32>(-0.36, 0.55, 0.14), vec3<f32>(-0.44, 0.60, 0.22), 0.055, 0.062);
    let other = capsule(w, vec3<f32>(0.17, 0.68, 0.0), vec3<f32>(0.34, 0.56 + lift(), 0.10), 0.065, 0.058);
    body = smin(smin(body, smin(arm, sleeve, 0.03), 0.06), other, 0.06);
    return vec2<f32>(body * 0.8, 4.0);
}

// The nearest solid thing: x: distance, y: material. 1 ground, 2 leaves, 3 bark, 4 cloth, 5 hair, 6 hat, 7 metal,
// 8 planks, 9 posts, 10 band, 12 rope, 13 staff.
fn near(q: vec3<f32>) -> vec2<f32> {
    var r = vec2<f32>((q.y - ground(q.xz)) * 0.7, 1.0);
    // pier
    let pq = q - vec3<f32>(PIER.x, PIER.y, 0.0);
    let bound = max(max(abs(pq.x) - 0.85, abs(pq.y - 0.2) - 1.1), pq.z - PIER.z - 0.2);
    if bound > 0.25 {
        if bound < r.x {
            r = vec2<f32>(bound, 8.0);
        }
    } else {
        let id = clamp(round(pq.z / 0.20), -20.0, 30.0);
        let h = hash(vec2<f32>(id, 4.0));
        var pl = vec3<f32>(pq.x - 0.05 * (h - 0.5), pq.y + 0.012 * h, pq.z - id * 0.20);
        pl = vec3<f32>(rot(0.02 * (h - 0.5)) * pl.xy, pl.z);
        let plank = box(pl, vec3<f32>(0.62, 0.024, 0.091), 0.010);
        if plank < r.x {
            r = vec2<f32>(plank, 8.0 + 0.01 * fract(h * 7.0));
        }
        let beam = box(vec3<f32>(abs(pq.x) - 0.45, pq.y + 0.09, pq.z), vec3<f32>(0.05, 0.06, PIER.z), 0.01);
        if beam < r.x {
            r = vec2<f32>(beam, 9.0);
        }
        let pid = clamp(round((pq.z - 0.25) / 1.45), -1.0, 4.0);
        let post = vec3<f32>(abs(pq.x) - 0.66, pq.y, pq.z - 0.25 - pid * 1.45);
        let short = select(0.0, 0.62, pq.x < 0.0 && pid < 3.5);
        let pd = max(length(post.xz) - 0.052 - 0.006 * noise(vec2<f32>(atan2(post.z, post.x) * 3.0, post.y * 4.0)),
            abs(post.y + 0.15 + 0.5 * short) - 0.75 + 0.5 * short);
        if pd < r.x {
            r = vec2<f32>(pd * 0.9, 9.0);
        }
        let along = (pq.z - 0.25) / 1.45;
        let k = fract(along) * 2.0 - 1.0;
        let sag = 0.50 - 0.13 * (1.0 - k * k);
        if along > -1.0 && along < 4.0 && pq.x > 0.0 {
            let rope = length(vec2<f32>(abs(pq.x) - 0.66, (pq.y - sag) * 0.93)
                - vec2<f32>((0.05 * gust(0.0) + 0.02 * sin(9.0 * phase() + along)) * (1.0 - k * k), 0.0)) - 0.014
                - 0.002 * sin(pq.z * 160.0 + 3.0 * atan2(pq.y - sag, abs(pq.x) - 0.66));
            if rope < r.x {
                r = vec2<f32>(rope * 0.8, 12.0);
            }
        }
    }
    // wizard, seen from behind
    let w = at_rest(q - vec3<f32>(p.misc.y, PIER.y + 0.025, p.misc.z));
    let wb = length(w - vec3<f32>(0.0, 0.90, 0.0)) - 1.22;
    if wb > 0.3 {
        if wb < r.x {
            r = vec2<f32>(wb, 4.0);
        }
    } else {
        let b = robe(w);
        if b.x < r.x {
            r = b;
        }
        let hair = smin(length((w - vec3<f32>(0.0, 0.93, 0.0)) / vec3<f32>(1.0, 1.1, 1.0))
            - 0.130, smin(capsule(w, vec3<f32>(0.0, 0.90, -0.06), vec3<f32>(0.006, 0.72, -0.150), 0.118, 0.098),
            capsule(w, vec3<f32>(0.006, 0.72, -0.150),
            vec3<f32>(0.02 + 0.075 * gust(0.2) + 0.012 * sin(9.0 * phase()), 0.47, -0.225), 0.098, 0.022), 0.05),
            0.08) - 0.0022 * sin(atan2(w.z, w.x) * 34.0 + 3.0 * sin(w.y * 11.0));
        if hair * 0.8 < r.x {
            r = vec2<f32>(hair * 0.8, 5.0);
        }
        var hq = w - vec3<f32>(0.0, 1.02, 0.0);
        hq = vec3<f32>(rot(-0.10 + 0.07 * weight() + 0.02 * sin(2.0 * phase() + 1.4)) * hq.xy, hq.z);
        hq.x -= (0.05 * sin(3.0 * phase()) + 0.10 * blowing() * sin(16.0 * since())) * smoothstep(0.15, 0.45, hq.y)
            * hq.y;
        let a = atan2(hq.z, hq.x);
        let brim = max(length(hq.xz) - 0.33 - 0.012 * sin(3.0 * a + 1.0),
            abs(hq.y - 0.030 * sin(2.0 * a + 0.8) + 0.18 * dot(hq.xz, hq.xz)) - 0.010) * 0.75 - 0.007;
        let wr = 0.007 * sin(hq.y * 42.0 + 2.0 * sin(2.0 * a));
        let c1 = capsule(hq, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(0.02, 0.27, -0.01), 0.158, 0.082);
        let c2 = capsule(hq, vec3<f32>(0.02, 0.27, -0.01), vec3<f32>(0.12, 0.43, -0.04), 0.082, 0.038);
        let c3 = capsule(hq, vec3<f32>(0.12, 0.43, -0.04), vec3<f32>(0.25, 0.44, -0.05), 0.038, 0.010);
        let hat = smin(smin(smin(c1, c2, 0.05), c3, 0.03) - wr * smoothstep(0.08, 0.25, hq.y), brim, 0.045);
        if hat * 0.85 < r.x {
            r = vec2<f32>(hat * 0.85, 6.0);
        }
        let band = max(c1 - 0.010, abs(hq.y - 0.075) - 0.024);
        if band < r.x {
            r = vec2<f32>(band, 10.0);
        }
        let s = q - vec3<f32>(p.misc.y, PIER.y + 0.025 + lift(), p.misc.z);
        let st = capsule(s, vec3<f32>(0.40, 0.0, 0.07), vec3<f32>(0.37, 1.22, 0.05), 0.017, 0.014)
            - 0.004 * noise(s.xy * 30.0);
        let curl = length(vec2<f32>(length(s.xy - vec2<f32>(0.37, 1.31)) - 0.085, s.z - 0.05)) - 0.013;
        let staff = min(st, max(curl, -(s.x - 0.30 + 0.25 * (s.y - 1.31))));
        if staff < r.x {
            r = vec2<f32>(staff * 0.9, 13.0);
        }
        let l = w - vec3<f32>(-0.49, 0.42, 0.0)
            - vec3<f32>(lantern_swing(), 0.0, 0.0) * clamp((0.64 - w.y) * 4.0, 0.0, 1.0);
        let ribs = max(abs(length(l.xz) - 0.066)
            - 0.004, min(abs(abs(l.y) - 0.085) - 0.010,
            max(abs(l.y) - 0.09, abs(abs(sin(2.0 * atan2(l.z, l.x))) - 1.0) * 0.066 - 0.004)));
        let lamp = min(min(ribs, capsule(l, vec3<f32>(0.0, 0.10, 0.0), vec3<f32>(0.0, 0.155, 0.0), 0.050, 0.008)),
            length(vec2<f32>(length(l.xy - vec2<f32>(0.0, 0.195)) - 0.035, l.z)) - 0.005);
        if lamp * 0.7 < r.x {
            r = vec2<f32>(lamp * 0.7, 7.0);
        }
    }
    // trees
    for (var i = 0; i < 3; i++) {
        let t = array<vec4<f32>, 3>(vec4<f32>(-3.25, 6.1, 3.5, 0.06), vec4<f32>(4.75, 7.3, 3.0, -0.05),
            vec4<f32>(-4.9, 7.6, 4.2, 0.02))[i];
        let s = t.z;
        let v0 = q - vec3<f32>(t.x, ground(t.xy), t.y);
        let far = length((v0 - vec3<f32>(0.0, 0.62 * s, 0.0)) / vec3<f32>(0.62, 1.0, 0.62)) * 0.62 - 0.36 * s;
        if far > min(r.x, 0.5) {
            if far < r.x {
                r = vec2<f32>(far, 2.0);
            }
            continue;
        }
        let v = v0 - vec3<f32>((t.w + 0.075 * gust(0.3 * t.x) + 0.012 * sin(7.0 * phase() + f32(i))) * v0.y * v0.y
            / s + 0.04 * sin(v0.y * 2.0 + f32(i)), 0.0, 0.0);
        let a = atan2(v.z, v.x);
        var bark = capsule(v, vec3<f32>(0.0, -0.1, 0.0), vec3<f32>(0.0, 0.72 * s, 0.0), 0.040 * s, 0.012 * s)
            - 0.05 * s * exp(-v.y * 7.0) * (0.55 + 0.45 * sin(5.0 * a))
            - 0.008 * noise(vec2<f32>(a * 7.0, v.y * 5.0));
        for (var b = 0; b < 5; b++) {
            let k = f32(b);
            let ang = k * 2.4 + f32(i);
            let y = (0.27 + 0.085 * k) * s;
            let len = (0.20 - 0.018 * k) * s;
            bark = smin(bark, capsule(v, vec3<f32>(0.0, y, 0.0),
                vec3<f32>(cos(ang) * len, y + 0.55 * len, sin(ang) * len), 0.013 * s, 0.004 * s), 0.03);
        }
        if bark * 0.8 < r.x {
            r = vec2<f32>(bark * 0.8, 3.0);
        }
        // The crown: a tall drop of clumps, as in the logo.
        let y = clamp((v.y / s - 0.26) / 0.76, 0.0, 1.0);
        let wide = 0.255 * s * pow(sin(3.14159 * pow(y, 0.62)), 0.8) + 0.01;
        let radial = length(v.xz);
        var crown = max(radial - wide, max(0.26 * s - v.y, v.y - 1.02 * s)) * 0.75;
        if crown < 0.45 {
            let clumps = noise3(v * 3.1 + f32(i) * 7.0);
            let leaves = noise3(v * 13.0);
            let fine = noise3(v * vec3<f32>(36.0, 27.0, 36.0)
                + vec3<f32>(0.9 * gust(0.3 * t.x) + 0.35 * sin(11.0 * phase() + 3.0 * v.y),
                0.20 * sin(9.0 * phase() + 4.0 * v.x), 0.0));
            crown = (crown + 0.42 * (clumps - 0.45) + 0.12 * (leaves - 0.5) + 0.13 * abs(fine - 0.5) - 0.02) * 0.50;
        }
        if crown < r.x {
            r = vec2<f32>(crown, 2.0 + 0.01 * f32(i));
        }
    }
    return r;
}

// Direction that the nearest surface faces at `q`, from the distance at points `e` apart.
fn normal(q: vec3<f32>, e: f32) -> vec3<f32> {
    let k = vec2<f32>(1.0, -1.0);
    return normalize(k.xyy * near(q + k.xyy * e).x + k.yyx * near(q + k.yyx * e).x + k.yxy * near(q + k.yxy * e).x
        + k.xxx * near(q + k.xxx * e).x);
}

// Follows a ray to the first surface before `most`: its distance, or -1, and its material.
fn march(o: vec3<f32>, d: vec3<f32>, start: f32, most: f32, steps: i32) -> vec2<f32> {
    var t = start;
    for (var i = 0; i < steps; i++) {
        let h = near(o + d * t);
        if h.x < 0.0005 * t {
            for (var k = 0; k < 4; k++) {
                t += near(o + d * t).x;
            }
            return vec2<f32>(t, h.y);
        }
        t += h.x;
        if t > most {
            break;
        }
    }
    return vec2<f32>(-1.0, 0.0);
}

// Share of a light in direction `d` that reaches `o`, with a softer edge for a smaller `k`.
fn shadow(o: vec3<f32>, d: vec3<f32>, most: f32, k: f32, steps: i32) -> f32 {
    var res = 1.0;
    var t = 0.03;
    var last = 1.0e3;
    for (var i = 0; i < 3 * steps; i++) {
        let h = near(o + d * t).x;
        let y = h * h / (2.0 * last);
        let e = sqrt(max(h * h - y * y, 0.0));
        res = min(res, k * e / max(t - y, 1.0e-3));
        last = h;
        t += clamp(0.55 * h, 0.006, 0.30);
        if res < 0.005 || t > most {
            break;
        }
    }
    res = clamp(res, 0.0, 1.0);
    return res * res * (3.0 - 2.0 * res);
}
