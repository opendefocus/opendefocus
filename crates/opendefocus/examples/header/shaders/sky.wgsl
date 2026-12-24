// The sky: clouds, lightning and mountains.

// Height of the mountains of row `k` at azimuth `x`.
fn ridge(x: f32, k: i32) -> f32 {
    let f = f32(k);
    let s = array<f32, 3>(3.2, 5.0, 8.0)[k];
    let q = x * s + f * 13.7 + 2.0;
    return array<f32, 3>(0.075, 0.050, 0.030)[k]
        + array<f32, 3>(0.150, 0.085, 0.040)[k] * (1.0 - abs(2.0 * fbm(vec2<f32>(q, f * 5.0)) - 0.95)) - 0.03
        + 0.012 * (noise(vec2<f32>(q * 9.0, 1.0)) - 0.5);
}

// One stroke of lightning in the sky at azimuth `az` and elevation `el`: how bright it is there, sharp and as a glow.
fn stroke(az: f32, el: f32, x0: f32, high: f32, low: f32, lean: f32, seed: f32, wide: f32) -> vec2<f32> {
    if el > high || el < low {
        return vec2<f32>(0.0);
    }
    let k = (high - el) / (high - low);
    let path = x0 + lean * k + (0.060 * (noise(vec2<f32>(el * 26.0, seed)) - 0.5)
        + 0.028 * (noise(vec2<f32>(el * 90.0, seed + 5.0)) - 0.5)
        + 0.010 * (noise(vec2<f32>(el * 310.0, seed + 9.0)) - 0.5)) * min(k * 6.0, 1.0);
    let e = abs(az - path) * 0.72;
    return vec2<f32>(smoothstep(wide, 0.35 * wide, e), exp(-e * 70.0));
}

// The lightning in the sky with its branches, as `stroke`.
fn bolt(az: f32, el: f32) -> vec2<f32> {
    let second = p.misc.x > 7.5;
    let s = select(3.0, 21.0, second);
    let x = select(-0.115, 0.17, second);
    let w = 0.0021;
    var b = stroke(az, el, x, 0.30, 0.050, select(0.05, -0.06, second), s, w);
    let forks = array<vec4<f32>, 4>(vec4<f32>(0.215, 0.105, 0.120, 1.0), vec4<f32>(0.170, 0.070, -0.090, 2.0),
        vec4<f32>(0.128, 0.060, 0.070, 3.0), vec4<f32>(0.250, 0.180, -0.080, 4.0));
    for (var i = 0; i < 4; i++) {
        let f = forks[i];
        let k = (0.30 - f.x) / 0.25;
        let start = x + select(0.05, -0.06, second) * k + 0.060 * (noise(vec2<f32>(f.x * 26.0, s)) - 0.5)
            + 0.028 * (noise(vec2<f32>(f.x * 90.0, s + 5.0)) - 0.5)
            + 0.010 * (noise(vec2<f32>(f.x * 310.0, s + 9.0)) - 0.5);
        let o = stroke(az, el, start, f.x, f.y, f.z * select(1.0, -1.0, second), s + 30.0 * f.w, 0.6 * w)
            * vec2<f32>(0.45, 0.25);
        b = max(b, o);
    }
    return b;
}

// The night sky with its clouds, lightning and mountains.
fn sky(d: vec3<f32>) -> vec3<f32> {
    let el = d.y / max(length(d.xz), 1e-3);
    let az = d.x / max(d.z, 0.05);
    let up = max(el, 0.0);
    let flash = p.cam.w;
    let tm = p.misc.x;
    // Heavy clouds, in perspective: they drift and hang lower towards the horizon.
    let deck = vec2<f32>(az, 1.0) / (el + 0.16);
    let warp = fbm(deck * 0.55 + drift(0.04));
    let cl = fbm(deck * 1.05 + 1.9 * warp + drift(0.07) + vec2<f32>(0.0, 3.0));
    let thick = smoothstep(0.28, 0.75, cl);
    var c = mix(vec3<f32>(0.022, 0.036, 0.082), vec3<f32>(0.0045, 0.0085, 0.024), thick)
        * mix(1.7, 0.75, clamp(up * 5.0, 0.0, 1.0));
    let center = select(-0.10, 0.15, tm > 7.5);
    let near_bolt = exp(-abs(az - center) * 2.6);
    c += flash * vec3<f32>(0.30, 0.38, 0.72) * (0.10 + 1.15 * near_bolt * (1.0 - 0.78 * thick)) * (0.45 + 0.9 * cl);
    let b = bolt(az, el) * smoothstep(0.10, 0.45, flash);
    c += vec3<f32>(0.55, 0.66, 1.15) * b.y * 1.1 * flash + vec3<f32>(0.85, 0.92, 1.25) * b.x * 34.0 * flash;
    for (var k = 0; k < 3; k++) {
        let h = ridge(az, k);
        if el > h {
            continue;
        }
        let f = f32(k);
        let rock = fbm(vec2<f32>(az * 30.0 + (h - el) * 22.0, (h - el) * 46.0 - az * 12.0 + f * 9.0));
        let down = (h - el) / 0.12;
        let snow = smoothstep(0.38, 0.56, rock + 0.24 - 0.55 * down * (1.0 + f)) * (1.0 - 0.45 * f);
        let body = mix(vec3<f32>(0.0050, 0.0085, 0.0210), vec3<f32>(0.022, 0.032, 0.070), snow) * (1.0 + 7.0 * flash);
        c = mix(vec3<f32>(0.020, 0.033, 0.074) * (1.0 + 7.0 * flash * near_bolt + 1.5 * flash), body, array<f32,
            3>(0.45, 0.60, 0.78)[k] * smoothstep(-0.02, 0.10, el) + 0.08);
    }
    let bank = 0.75 + 0.5 * fbm(vec2<f32>(az * 5.0, el * 9.0) + drift(0.10));
    return mix(c * 0.45, mist_color(el, az, 40.0) * bank, exp(-up * 6.0) * 0.92);
}
