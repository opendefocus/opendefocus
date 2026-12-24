// Follows a ray through the scene, and draws the picture.

// The nearest of the far shore, the quay and the flat things before `most`: colour and distance, or -1.
fn behind(o: vec3<f32>, d: vec3<f32>, most: f32, first: u32) -> vec4<f32> {
    let far = shore_hit(o, d, most);
    let f = flat_things(o, d, first, far.t);
    var h = far;
    if f.t < far.t {
        h = f;
    }
    let wall = quay(o, d, h.t);
    if wall.t < h.t {
        h = wall;
    }
    if h.t < most {
        let q = o + d * h.t;
        return vec4<f32>(haze(flat_light(q, h, d), q, h.t), h.t);
    }
    return vec4<f32>(-1.0);
}

// The lake seen along `d` from `o`, `water` metres away: waves, rings of the rain, reflections and foam.
fn lake(o: vec3<f32>, d: vec3<f32>, water: f32, pixel: f32) -> vec3<f32> {
    var c = vec3<f32>(0.0);
    let q = o + d * water;
    let k = 0.046;
    let foot = pixel * water * water / max(o.y - LEVEL, 0.2);
    let keep1 = 1.0 / (1.0 + pow(foot * 18.0, 2.0));
    let keep2 = 1.0 / (1.0 + pow(foot * 48.0, 2.0));
    var ring = vec3<f32>(0.0);
    if water < 16.0 {
        ring = (rings(q.xz, 0.34) + rings(q.xz + 7.7, 0.23)) * smoothstep(16.0, 8.0, water);
    }
    let shock = blow(q.xz);
    ring += vec3<f32>(shock.xy, 0.0);
    let calm = 0.35 + 0.9 * smoothstep(0.35, 0.7, noise(q.xz * vec2<f32>(0.25, 0.6) + drift(0.10)));
    let nx = keep1 * moving(q.xz * vec2<f32>(3.0, 9.0), vec2<f32>(0.6, 1.1))
        + 0.5 * keep2 * moving(q.xz * vec2<f32>(7.0, 21.0), vec2<f32>(-1.0));
    let nz = keep1 * moving(q.xz * vec2<f32>(2.0, 11.0) + vec2<f32>(9.0, 0.0), vec2<f32>(-0.4, 1.3))
        + 0.5 * keep2 * moving(q.xz * vec2<f32>(6.0, 27.0), vec2<f32>(1.7));
    let wave = waves(q.xz, max(pixel * water * 3.0, foot));
    let n = normalize(vec3<f32>(0.7 * k * nx * calm + 0.16 * ring.x - wave.y, 1.0, 1.2 * k * nz * calm
        + 0.16 * ring.y - wave.z));
    var rd = reflect(d, n);
    rd.y = max(rd.y, 0.004);
    rd = normalize(rd);
    var h = vec2<f32>(-1.0, 0.0);
    if water < 12.0 {
        h = march(q, rd, 0.03, 9.0, 48);
    }
    var rt = FAR;
    if h.x > 0.0 {
        rt = h.x;
        c = haze(shade(q + rd * rt, rd, h.y, true), q, rt);
    } else {
        let far = behind(q, rd, FAR, u32(p.misc.w));
        if far.w > 0.0 {
            c = far.rgb;
            rt = far.w;
        } else {
            c = sky(rd);
        }
    }
    let wide = pixel * (2.5 + 0.9 * water);
    tall = 1.0 + 0.5 * k * calm * (1.0 - 0.5 * keep1 - 0.5 * keep2) / wide;
    let g = glow(q, rd, rt, wide);
    tall = 1.0;
    c = c * (1.0 - g.cover) + g.col + arc(q, rd, rt, pixel * 3.0).col + vec3<f32>(0.10, 0.17, 0.46) * shock.z;
    let f = 0.05 + 0.95 * pow(1.0 - max(dot(n, -d), 0.0), 5.0);
    c = c * mix(0.30, 1.0, f) + vec3<f32>(0.0008, 0.0012, 0.0022) * (1.0 + 4.0 * p.cam.w);
    // the slopes that face the lit mist shine, and the thin crests let light through
    let big = normalize(lights[4].pos.xyz - q);
    let gleam = pow(max(dot(rd, big), 0.0), 9.0);
    c += vec3<f32>(0.62, 0.31, 0.115) * (0.030 * gleam + 0.13 * gleam * gleam * gleam)
        * smoothstep(40.0, 10.0, water) + vec3<f32>(0.010, 0.016, 0.021) * smoothstep(-0.02, 0.16, wave.x)
        * (1.0 + 16.0 * p.cam.w);
    // foam on breaking crests, and torn off in lines along the wind
    let bubbles = 0.5 + moving(q.xz * vec2<f32>(6.0, 11.0), vec2<f32>(-2.2, 0.4))
        + 0.6 * moving(q.xz * vec2<f32>(17.0, 27.0), vec2<f32>(-4.0, 0.7));
    let lines = smoothstep(0.16, 0.42, moving(q.xz * vec2<f32>(0.55, 4.2), vec2<f32>(-0.45, 0.2))
        + 0.12 * gust(0.16 * q.x));
    let foam = clamp(smoothstep(0.34, 0.50, wave.w + 0.16 * (bubbles - 0.5)) * smoothstep(0.15, 0.75, bubbles)
        + 0.30 * lines * smoothstep(0.45, 0.95, bubbles), 0.0, 1.0) * smoothstep(30.0, 14.0, water);
    let up = vec3<f32>(0.0, 1.0, 0.0);
    let own = lights[0].pos.xyz - q;
    let foam_light = vec3<f32>(0.013, 0.017, 0.026) * (1.0 + 26.0 * p.cam.w) + 0.5 * lamps(q, up, 0.4)
        + lights[0].col.rgb * 0.0042 / (dot(own, own) + 0.1)
        + vec3<f32>(0.62, 0.31, 0.115) * 0.9 / (dot(lights[4].pos.xyz - q, lights[4].pos.xyz - q) + 14.0);
    c = mix(c, 1.7 * foam_light, foam * 0.85);
    if water > 7.0 {
        c += foam_light * 3.0 * smoothstep(7.0, 12.0, water)
            * (bursts(q.xz, 0.26, 0.024) + bursts(q.xz * vec2<f32>(1.0, 0.6) + 3.3, 0.19, 0.018));
    }
    c += ring.z * (vec3<f32>(0.09, 0.12, 0.18) + 0.5 * lamps(q + vec3<f32>(0.0, 0.02, 0.0), vec3<f32>(0.0), 1.0)
        + lights[0].col.rgb * 0.0030 / (dot(lights[0].pos.xyz - q, lights[0].pos.xyz - q) + 0.1));
    let mist = smoothstep(0.35, 0.8, fbm(q.xz * vec2<f32>(0.16, 0.42) + drift(0.06)))
        * smoothstep(6.0, 20.0, water) * 0.45;
    c = mix(c, mist_color(0.0, d.x / max(d.z, 0.05), water), mist);
    return haze(c, q, water);
}

// The wet planks at `q`, seen along `d`, whose colour is `dry` without the water: puddles, rings and reflections.
fn wet_planks(q: vec3<f32>, d: vec3<f32>, dry: vec3<f32>, pixel: f32) -> vec3<f32> {
    var c = dry;
    let puddle = smoothstep(0.42, 0.60, noise(q.xz * vec2<f32>(3.1, 5.3) + 3.0) * 0.7
        + 0.3 * noise(q.xz * 13.0));
    let shock = blow(q.xz);
    let ring = rings(q.xz, 0.17) + vec3<f32>(shock.xy, 0.0);
    c += vec3<f32>(0.16, 0.27, 0.75) * shock.z;
    let grain = vec2<f32>(noise(vec2<f32>(q.x * 7.0, q.z * 90.0)),
        noise(vec2<f32>(q.x * 9.0 + 4.0, q.z * 120.0))) - 0.5;
    let n = normalize(vec3<f32>(0.0, 1.0, 0.0) + vec3<f32>(ring.x, 0.0, ring.y) * 0.16 * puddle
        + vec3<f32>(grain.x * 0.10, 0.0, grain.y * 0.24) * (1.0 - puddle));
    let r = reflect(d, n);
    let h = march(q + n * 0.012, r, 0.01, 7.0, 44);
    var back = vec3<f32>(0.0);
    var rt = FAR;
    if h.x > 0.0 {
        rt = h.x;
        back = shade(q + r * rt, r, h.y, true);
    } else {
        let far = behind(q, r, FAR, u32(p.misc.w));
        if far.w > 0.0 {
            back = far.rgb;
            rt = far.w;
        } else {
            back = sky(r);
        }
    }
    let g = glow(q, r, rt, pixel * mix(9.0, 2.0, puddle));
    back = back * (1.0 - g.cover) + g.col;
    let f = 0.05 + 0.95 * pow(1.0 - max(dot(n, -d), 0.0), 5.0);
    c = c * mix(0.62, 0.35, puddle) + back * min(f * mix(1.0, 1.5, puddle) + 0.05, 1.0);
    c += ring.z * (vec3<f32>(0.10, 0.13, 0.20)
        + lights[0].col.rgb * 0.0050 / (dot(lights[0].pos.xyz - q, lights[0].pos.xyz - q) + 0.1));
    return c;
}

// Colour and distance of what the camera sees along a ray.
fn trace(o: vec3<f32>, d: vec3<f32>, pixel: f32) -> vec4<f32> {
    let hit = march(o, d, 0.1, 14.0, 140);
    var t = FAR;
    if hit.x > 0.0 {
        t = hit.x;
    }
    // Pass 4 is the rain behind the wizard and pass 2 that before him, both without what stands no farther: the film
    // lays the blur of that over them.
    let middle = clamp(i32(ceil(log(max(p.misc.z - p.cam.z, 0.6) / 0.55) / log(1.17))), NEAR_RAIN, 24);
    if (p.part.z == 4.0 && t * d.z < p.misc.z - p.cam.z + 1.2) || p.part.z == 2.0 {
        t = FAR;
    }
    var water = (LEVEL - o.y) / d.y;
    if d.y < 0.0 && water < t + 3.0 {
        water = to_water(o, d, water, pixel);
    }
    let wet = d.y < 0.0 && water < t && o.z + d.z * water < 24.0;
    if wet {
        t = water;
    }
    // The passes with only rain need no more than the distance to what stops it.
    if p.part.z >= 2.0 {
        let near_by = behind(o, d, min(t, 24.0), 0u);
        if near_by.w > 0.0 && p.part.z != 2.0 {
            t = near_by.w;
        }
        var range = vec2<i32>(NEAR_RAIN, middle);
        if p.part.z == 3.0 {
            range = vec2<i32>(0, NEAR_RAIN);
        }
        if p.part.z == 4.0 {
            range = vec2<i32>(middle, 24);
        }
        return vec4<f32>(rain(o, d, min(t, 24.0), pixel, range.x, range.y), t);
    }
    var c = vec3<f32>(0.0);
    let b = behind(o, d, t, 0u);
    if b.w > 0.0 {
        c = b.rgb;
        t = b.w;
    } else if wet {
        c = lake(o, d, water, pixel);
    } else if hit.x > 0.0 {
        let q = o + d * t;
        c = shade(q, d, hit.y, false);
        let up = normal(q, 0.004).y;
        if hit.y >= 8.0 && hit.y < 8.5 && up > 0.8 {
            c = wet_planks(q, d, c, pixel);
        }
        c = haze(c, q, t);
    } else {
        c = sky(d);
    }
    let bolt_out = arc(o, d, t, pixel);
    let sp = sparks(o, d, t, pixel);
    var g = glow(o, d, t, pixel);
    g.col += bolt_out.col + sp.col;
    g.t = min(g.t, min(bolt_out.t, sp.t));
    c = c * (1.0 - g.cover) + g.col + halo(o, d, min(t, 40.0));
    return vec4<f32>(c, g.t);
}

// Direction that the camera sees at pixel `px`.
fn ray(px: vec2<f32>) -> vec3<f32> {
    let f = normalize(p.look.xyz - p.cam.xyz);
    let r = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), f));
    let u = cross(f, r);
    let q = (px - 0.5 * p.size.xy) / p.size.z;
    return normalize(f + q.x * r - q.y * u);
}

// Draws 8 by 8 pixels with 8 rays each.
@compute @workgroup_size(8, 8, 1) fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let x = vec2<f32>(id.xy) + p.part.xy;
    if x.x >= p.size.x || x.y >= p.size.y {
        return;
    }
    let i = u32(x.y) * u32(p.size.x) + u32(x.x);
    let f = normalize(p.look.xyz - p.cam.xyz);
    let pixel = 0.75 / p.size.z;
    var c = vec3<f32>(0.0);
    var z = array<f32, 8>();
    var seen = array<vec4<f32>, 8>();
    for (var s = 0; s < 8; s++) {
        let f8 = (f32(s) + 0.5) / 8.0;
        let d = ray(x + vec2<f32>(f8, fract(f32(s) * 0.381966 + 0.19)));
        let v = trace(p.cam.xyz, d, pixel);
        seen[s] = vec4<f32>(min(v.rgb, vec3<f32>(900.0)), v.w * dot(d, f));
        z[s] = seen[s].w;
    }
    // The depth of the surface that covers at least half of the pixel, nearer first.
    for (var a = 0; a < 4; a++) {
        for (var b = a + 1; b < 8; b++) {
            if z[b] < z[a] {
                let swap = z[a];
                z[a] = z[b];
                z[b] = swap;
            }
        }
    }
    // What lies behind that surface shines past its edge no brighter than the surface itself: the lens spreads that
    // light where it belongs, and a sharp pixel of it would stay as a speck.
    var most = 0.04;
    for (var s = 0; s < 8; s++) {
        if seen[s].w <= 1.12 * z[3] {
            most = max(most, 1.4 * max(seen[s].x, max(seen[s].y, seen[s].z)));
        }
    }
    // A blurred thing in front that covers less than half of the pixel does not belong to it either, unless it shines.
    var number = 0.0;
    for (var s = 0; s < 8; s++) {
        let high = max(seen[s].x, max(seen[s].y, seen[s].z));
        if seen[s].w * 1.12 < z[3] && high < 1.0 && p.size.w * abs(1.0 / max(seen[s].w, 0.05) - p.look.w) > 1.5 {
            continue;
        }
        number += 1.0;
        c += seen[s].rgb * select(1.0, min(1.0, most / max(high, 1e-6)), seen[s].w > 1.12 * z[3]);
    }
    // A thin light in front, such as the end of a lightning branch, keeps its own depth: at that of the sky behind it
    // the lens would spread it into a large disc.
    var near = z[3];
    for (var s = 0; s < 8; s++) {
        if max(seen[s].x, max(seen[s].y, seen[s].z)) >= 1.0 {
            near = min(near, seen[s].w);
        }
    }
    out[i] = vec4<f32>(c / max(number, 1.0), 1.0);
    depth[i] = near;
}
