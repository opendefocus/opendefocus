// Light on solid surfaces.

// Light of all lamps but the lantern on a surface at `q` that faces `n`; `wrap` lets it reach around.
fn lamps(q: vec3<f32>, n: vec3<f32>, wrap: f32) -> vec3<f32> {
    var c = vec3<f32>(0.0);
    for (var i = 1u; i < arrayLength(&lights); i++) {
        let l = lights[i];
        let v = l.pos.xyz - q;
        let d2 = dot(v, v);
        if d2 > 30.0 || l.pos.w <= 0.0 {
            continue;
        }
        c += l.col.rgb * l.pos.w * l.pos.w * max(dot(n, v) / sqrt(d2) * (1.0 - wrap) + wrap, 0.0) / (d2 + 0.03)
            * smoothstep(30.0, 12.0, d2);
    }
    return c;
}

// Colour of a surface of material `m` at `q`, seen along `d`. `fast` leaves the shadows out, for reflections.
fn shade(q: vec3<f32>, d: vec3<f32>, m: f32, fast: bool) -> vec3<f32> {
    let dist = length(q - p.cam.xyz);
    let n = normal(q, select(0.0012, 0.0030, m >= 4.0 && m < 4.5) * max(dist * 0.3, 1.0));
    var alb = vec3<f32>(0.05, 0.07, 0.20);
    var gloss = 0.12;
    var wrap = 0.2;
    var thin = 0.0;
    if m < 1.5 {
        alb = mix(vec3<f32>(0.014, 0.036, 0.046), vec3<f32>(0.034, 0.078, 0.074), noise(q.xz * 14.0))
            * (0.4 + 1.1 * noise(q.xz * vec2<f32>(90.0, 30.0)));
    } else if m < 2.99 {
        let h = noise3(q * 23.0);
        alb = mix(vec3<f32>(0.018, 0.055, 0.110), vec3<f32>(0.085, 0.190, 0.250), smoothstep(0.25, 0.8, h));
        wrap = 0.35;
        thin = 0.5;
    } else if m < 3.5 {
        alb = vec3<f32>(0.120, 0.095, 0.130) * (0.5 + noise(vec2<f32>(atan2(q.z, q.x) * 30.0, q.y * 11.0)));
    } else if m < 4.5 {
        alb = vec3<f32>(0.070, 0.110, 0.520) * (0.85 + 0.3 * noise(q.xy * 160.0));
        gloss = 0.20;
        wrap = 0.30;
        if q.y < PIER.y + 0.095 && q.y > PIER.y + 0.060 {
            alb = vec3<f32>(0.75, 0.50, 0.16);
            gloss = 0.6;
        }
    } else if m < 5.5 {
        alb = vec3<f32>(0.62, 0.60, 0.70);
        gloss = 0.2;
    } else if m < 6.5 {
        alb = vec3<f32>(0.050, 0.075, 0.460) * (0.85 + 0.3 * noise(q.xy * 140.0));
        gloss = 0.25;
    } else if m < 7.5 {
        alb = vec3<f32>(0.10, 0.07, 0.05);
        gloss = 1.0;
    } else if m < 8.5 {
        let h = fract((m - 8.0) * 100.0 + 0.001);
        alb = mix(vec3<f32>(0.115, 0.085, 0.095), vec3<f32>(0.215, 0.160, 0.150), (m - 8.0) * 100.0)
            * (0.55 + 0.75 * noise(vec2<f32>(q.x * 5.0, q.z * 85.0))
            * (0.7 + 0.6 * noise(vec2<f32>(q.x * 21.0, q.z * 190.0))));
        gloss = 0.35;
    } else if m < 9.5 {
        alb = vec3<f32>(0.120, 0.090, 0.095) * (0.5 + noise(vec2<f32>(q.x * 50.0 + q.z * 50.0, q.y * 6.0)));
    } else if m < 10.5 {
        alb = vec3<f32>(0.80, 0.50, 0.14);
        gloss = 0.7;
    } else if m < 12.5 {
        alb = vec3<f32>(0.34, 0.27, 0.20);
    } else {
        alb = vec3<f32>(0.22, 0.14, 0.09);
    }
    var ao = 0.7;
    if !fast {
        ao = clamp(0.25 + 0.45 * near(q + n * 0.08).x / 0.08 + 0.35 * near(q + n * 0.30).x / 0.30, 0.0, 1.0);
    }
    let moon = normalize(MOON);
    var ms = 0.6;
    if !fast {
        ms = shadow(q + n * 0.02, moon, 6.0, 12.0, 24);
    }
    var c = alb * (vec3<f32>(0.034, 0.045, 0.070) + 6.5 * p.cam.w * vec3<f32>(0.62, 0.74, 1.15))
        * (max(dot(n, moon), 0.0) + thin * 0.35 + 0.10) * ms;
    c += alb * mix(vec3<f32>(0.006, 0.008, 0.013), vec3<f32>(0.013, 0.018, 0.031) * (1.0 + 5.0 * p.cam.w), 0.5
        + 0.5 * n.y) * ao;
    gloss = gloss * 1.6 + 0.10;
    let lant = lights[0];
    let v = lant.pos.xyz - q;
    let dl = length(v);
    let ln = v / dl;
    var ls = 1.0;
    if !fast && dl < 5.0 {
        ls = shadow(q + n * 0.035, ln, max(dl - 0.14, 0.02), 4.5, 32);
        if m >= 4.0 && m < 6.5 {
            ls = mix(1.0, ls, smoothstep(-0.10, 0.45, dot(n, ln)));
        }
    }
    c += alb * lant.col.rgb * 0.0050 * max(dot(n, ln) * (1.0 - wrap) + wrap, 0.0) * mix(ls, 1.0, 0.10)
        / (dl * dl + 0.02);
    c += alb * lamps(q, n, wrap) * ao;
    let r = reflect(d, n);
    let fr = pow(1.0 - max(dot(n, -d), 0.0), 4.0);
    c += (vec3<f32>(0.020, 0.026, 0.042) * (1.0 + 6.0 * p.cam.w) * fr * ao
        + vec3<f32>(0.035, 0.045, 0.070) * (1.0 + 14.0 * p.cam.w) * pow(max(dot(r, moon), 0.0), 22.0) * ms
        + lant.col.rgb * 0.0030 * pow(max(dot(r, ln), 0.0), 28.0) * ls / (dl * dl + 0.05)) * gloss;
    c += vec3<f32>(0.018, 0.024, 0.040) * (1.0 + 9.0 * p.cam.w) * pow(1.0 - max(dot(n, -d), 0.0), 3.0)
        * max(dot(d, moon), 0.0) * (0.25 + 0.75 * ms) * (0.25 + 0.5 * max(n.y, 0.0)) * step(1.5, m);
    return c;
}
