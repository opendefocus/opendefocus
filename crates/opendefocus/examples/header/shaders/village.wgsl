// The far shore: the hill, the houses and the quay.

// Height of the far shore.
fn shore(x: f32, z: f32) -> f32 {
    let k = clamp((z - 24.0) / 12.0, 0.0, 1.0);
    return -0.34 + 0.13 * smoothstep(23.5, 25.0, z) + 3.3 * k * k
        + k * (1.1 * sin(x * 0.23 + 0.6) + 0.5 * sin(x * 0.61 + z)) + 0.05 * sin(x * 1.7 + z * 3.0);
}

// What a ray hits: distance, colour, own light, and how far light shines through.
struct Hit {
    t: f32, col: vec3<f32>, own: vec3<f32>, thick: f32
}

// A window with a cross: whether `u` is in it, and the light through its glass.
fn window(u: vec2<f32>, half: vec2<f32>, seed: f32) -> vec2<f32> {
    let a = abs(u) / half;
    if max(a.x, a.y) > 1.0 {
        return vec2<f32>(0.0);
    }
    let bar = min(abs(u.x), abs(u.y - 0.2 * half.y));
    let glass = step(0.09 * half.x, bar) * step(max(a.x, a.y), 0.90);
    return vec2<f32>(1.0, glass * (0.55 + 0.6
        * exp(-dot(u / half - vec2<f32>(0.2 * sin(seed * 40.0), -0.5), u / half) * 0.9)));
}

// Light on a surface of the town at `q`: the lamps, the big lamp in the wet air, and the sky.
fn town_light(q: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let v = lights[4].pos.xyz - q;
    let far = dot(v, v);
    return lamps(q, n, 0.12) * 5.5 + vec3<f32>(0.62, 0.31, 0.115) * 9.0 * max(dot(n, normalize(v)) * 0.8 + 0.2, 0.0)
        / (far + 14.0) + vec3<f32>(0.030, 0.020, 0.014) * (0.6 - 0.4 * n.y)
        + vec3<f32>(0.016, 0.022, 0.040) * (0.5 + 0.5 * n.y) * (1.0 + 26.0 * p.cam.w);
}

// Houses: a body with a gable, a roof that hangs over it, and a chimney, each turned a little on its own plot. The
// convex body between x = +-half.x, z = +-half.z, y = 0 and two roof planes from `half.y` at the sides up by `rise`.
fn prism(o: vec3<f32>, d: vec3<f32>, half: vec3<f32>, rise: f32, low: f32) -> vec4<f32> {
    var enter = -1.0e9;
    var leave = 1.0e9;
    var n = vec3<f32>(0.0);
    let slope = normalize(vec2<f32>(rise, half.x));
    let planes = array<vec4<f32>, 7>(vec4<f32>(1.0, 0.0, 0.0, half.x), vec4<f32>(-1.0, 0.0, 0.0, half.x),
        vec4<f32>(0.0, 0.0, 1.0, half.z), vec4<f32>(0.0, 0.0, -1.0, half.z), vec4<f32>(0.0, -1.0, 0.0, -low),
        vec4<f32>(slope.x, slope.y, 0.0, slope.x * half.x + slope.y * half.y),
        vec4<f32>(-slope.x, slope.y, 0.0, slope.x * half.x + slope.y * half.y));
    for (var i = 0; i < 7; i++) {
        let f = planes[i];
        let v = dot(f.xyz, d);
        let e = f.w - dot(f.xyz, o);
        if abs(v) < 1.0e-6 {
            if e < 0.0 {
                return vec4<f32>(-1.0);
            }
            continue;
        }
        let t = e / v;
        if v < 0.0 {
            if t > enter {
                enter = t;
                n = f.xyz;
            }
        } else {
            leave = min(leave, t);
        }
    }
    if enter > leave || enter < 0.05 {
        return vec4<f32>(-1.0);
    }
    return vec4<f32>(enter, n);
}

// A house in the village: walls, roof, chimney, windows and a door.
fn house(o: vec3<f32>, d: vec3<f32>, c: Card, most: f32, h: ptr<function, Hit>) -> bool {
    let w = c.form.x;
    let wall = c.form.y;
    let rise = c.place.w - wall;
    let seed = c.form.z;
    let along = fract(seed * 7.3) > 0.50;
    let deep = w * (0.75 + 0.5 * fract(seed * 3.7));
    let turn = rot((fract(seed * 11.9) - 0.5) * 0.7 + select(0.0, 1.5708, along));
    let base = vec3<f32>(c.place.x, c.place.y, c.place.z + deep);
    let a = o - base;
    let lo = vec3<f32>(turn * a.xz, a.y).xzy;
    let ld = vec3<f32>(turn * d.xz, d.y).xzy;
    let size = vec3<f32>(w, wall, deep) * select(vec3<f32>(1.0), vec3<f32>(0.9, 1.0, 1.25), along);
    let over = 0.13;
    let k = rise / size.x;
    let body = prism(lo, ld, size, rise, -0.6);
    let eave = vec3<f32>(size.x + over, wall - k * over + 0.075, size.z + over);
    var roof = prism(lo, ld, eave, k * eave.x, eave.y - 0.03);
    // Under the overhang at the ends only a board of the roof shows, and the wall behind it.
    var board = false;
    if roof.x > 0.0 && abs(roof.w) > 0.5 {
        let q = lo + ld * roof.x;
        let under = eave.y + k * (eave.x - abs(q.x)) - q.y;
        if under > 0.11 {
            if body.x > 0.0 {
                roof.x = -1.0;
            } else {
                return false;
            }
        } else {
            board = true;
        }
    }
    if roof.x > 0.0 && roof.z < -0.5 {
        if body.x > 0.0 {
            roof.x = -1.0;
        } else {
            board = true;
        }
    }
    let stack = vec3<f32>(0.15, 0.55, 0.13);
    let up = vec3<f32>(0.42 * size.x * sign(seed - 0.5), wall + 0.75 * rise, 0.35 * size.z);
    let chimney = prism(lo - up, ld, stack, 0.0001, -0.6);
    var t = most;
    var kind = 0;
    var ln = vec3<f32>(0.0);
    if body.x > 0.0 && body.x < t {
        t = body.x;
        kind = 1;
        ln = body.yzw;
    }
    if roof.x > 0.0 && roof.x < t {
        t = roof.x;
        kind = 2;
        ln = roof.yzw;
    }
    if chimney.x > 0.0 && chimney.x < t {
        t = chimney.x;
        kind = 3;
        ln = chimney.yzw;
    }
    if kind == 0 {
        return false;
    }
    let q = lo + ld * t;
    var n = ln;
    var col = vec3<f32>(0.0);
    var own = vec3<f32>(0.0);
    var gloss = 0.0;
    var shade = 1.0;
    if kind == 3 {
        let row = floor(q.y * 14.0);
        let b = vec2<f32>(fract((q.x + q.z) * 7.0 + 0.5 * wrap(row, 2.0)), fract(q.y * 14.0));
        col = vec3<f32>(0.135, 0.070, 0.055) * (0.55
            + 0.6 * hash(vec2<f32>(row, floor((q.x + q.z) * 7.0 + 0.5 * wrap(row, 2.0)))))
            * mix(0.45, 1.0, step(0.10, min(b.x, b.y)));
    } else if kind == 2 {
        if board {
            col = vec3<f32>(0.075, 0.052, 0.045);
        } else {
            let down = length(vec2<f32>(q.x, eave.y + k * eave.x - q.y));
            let row = floor(down / 0.105);
            let odd = 0.5 * wrap(row, 2.0);
            let col_id = floor(q.z / 0.13 + odd);
            let id = hash(vec2<f32>(row + seed * 70.0, col_id));
            let f = fract(down / 0.105);
            let across = fract(q.z / 0.13 + odd) - 0.5;
            let tone = mix(vec3<f32>(0.085, 0.062, 0.078), vec3<f32>(0.150, 0.072, 0.052), fract(seed * 5.1));
            let moss = smoothstep(0.52, 0.75, fbm(vec2<f32>(q.z, down) * 2.2 + seed * 40.0));
            col = mix(tone * (0.50 + 0.75 * id), vec3<f32>(0.036, 0.052, 0.030), 0.65 * moss)
                * (0.45 + 0.75 * smoothstep(0.0, 0.35, f));
            n = normalize(n + vec3<f32>(0.0, 0.0, across * 0.9) + (id - 0.5) * 0.30 * vec3<f32>(1.0, 0.4, 0.5));
            gloss = 0.55 * (1.0 - 0.6 * moss);
            if down < 0.06 {
                col = tone * 0.6;
            }
        }
    } else {
        let end = abs(ln.z) > 0.5;
        let u = select(q.z, q.x, end);
        let reach = select(size.z, size.x, end);
        let side = select(ld.z / max(abs(ld.x), 0.05), ld.x / max(abs(ld.z), 0.05), end);
        let tall = ld.y / max(select(abs(ld.x), abs(ld.z), end), 0.05);
        let stain = fbm(vec2<f32>(u * 2.6 + seed * 31.0, q.y * 1.5));
        let runs = noise(vec2<f32>(u * 19.0 + seed * 50.0, q.y * 0.9));
        col = mix(vec3<f32>(0.330, 0.285, 0.235), vec3<f32>(0.235, 0.240, 0.270), fract(seed * 5.7))
            * (0.42 + 0.75 * stain) * (0.75 + 0.35 * runs);
        // timber: posts, beams and braces that stand out a little
        let bay = 2.0 * reach / max(round(2.0 * reach / 0.62), 2.0);
        let post = abs(fract((u + reach) / bay + 0.5) - 0.5) * bay;
        let floor_y = 0.86;
        let beam = min(abs(q.y - floor_y), min(abs(q.y - wall), abs(q.y - 0.24)));
        let cell = floor((u + reach) / bay);
        let local = (fract((u + reach) / bay) - 0.5) * bay;
        let brace = select(1.0, abs(local * sign(hash(vec2<f32>(cell, seed * 9.0)) - 0.5)
            - (q.y - 0.5 * (wall + floor_y)) * 0.55), q.y > floor_y && q.y < wall
            && hash(vec2<f32>(cell, seed * 23.0)) < 0.35);
        let wood = min(min(post, beam), brace);
        if fract(seed * 13.3) < 0.7 {
            col *= mix(0.45, 1.0, smoothstep(0.036, 0.085, wood));
            if wood < 0.040 {
                col = vec3<f32>(0.070, 0.048, 0.038) * (0.6 + 0.7 * noise(vec2<f32>(u * 30.0, q.y * 30.0)));
            }
        }
        if q.y < 0.24 {
            let row = floor(q.y / 0.082);
            let stone = vec2<f32>(u / 0.19 + 0.5 * wrap(row, 2.0), q.y / 0.082);
            let f = fract(stone);
            col = vec3<f32>(0.120, 0.112, 0.108) * (0.45 + 0.8 * hash(floor(stone) + seed))
                * mix(0.4, 1.0, step(0.09, min(f.x, f.y)));
        }
        // windows in the bays: a frame, a room behind it, a sill and shutters
        let level = floor(q.y / floor_y);
        let at = vec2<f32>(local, q.y - (level + 0.56) * floor_y);
        let key = hash(vec2<f32>(cell + seed * 91.0, level + 3.0));
        let half = vec2<f32>(0.135, 0.195);
        let above = select(true, abs(u) + 0.30 < size.x * (1.0 - (q.y - wall) / rise), q.y > wall);
        let is_window = q.y > 0.24 && key > 0.22 && above && (level + 1.0) * floor_y < wall
            + select(0.0, 0.55 * rise, end) + 0.05;
        if level < 0.5 && cell == floor(seed * 3.0) && end {
            let door = vec2<f32>(local, q.y - 0.31);
            if abs(door.x) < 0.17 && abs(door.y) < 0.33 {
                col = mix(vec3<f32>(0.085, 0.035, 0.025), vec3<f32>(0.030, 0.055, 0.060), fract(seed * 17.0))
                    * (0.55 + 0.5 * step(0.12, fract(door.x * 16.0)));
                if abs(door.x) > 0.145 || door.y > 0.30 {
                    col = vec3<f32>(0.055, 0.045, 0.040);
                }
            }
        } else if is_window {
            let e = abs(at) / half;
            let close = max(e.x, e.y);
            // the glass lies back in the wall
            if close < 1.0 {
                let seen = at + vec2<f32>(side, tall) * 0.045;
                let g = abs(seen) / half;
                let inset = max(g.x, g.y) > 0.97;
                let bar = min(min(abs(seen.x), abs(seen.y - 0.055)),
                    min(half.x * 0.97 - abs(seen.x), half.y * 0.97 - abs(seen.y))) < 0.011;
                if inset || bar {
                    col = vec3<f32>(0.110, 0.095, 0.080) * select(1.0, 0.4, inset);
                } else {
                    col = vec3<f32>(0.010, 0.011, 0.014);
                    gloss = 1.0;
                    if hash(vec2<f32>(key * 77.0, seed)) < 0.34 {
                        let room = seen + vec2<f32>(side, tall) * 0.9;
                        let warm = mix(vec3<f32>(3.4, 1.35, 0.33), vec3<f32>(3.9, 2.05, 0.75), fract(key * 9.0));
                        let source = vec2<f32>(0.35 * sin(key * 60.0), 0.25);
                        var glow = 0.16 + 0.95 * exp(-dot(room - source, room - source) * 7.0);
                        if room.y < -0.28 + 0.10 * sin(room.x * 9.0 + key * 30.0) {
                            glow *= 0.35;
                        }
                        let curtain = smoothstep(0.45, 0.62, g.x + 0.05 * sin(seen.y * 40.0 + key * 20.0)
                            + 0.12 * (1.0 - g.y));
                        glow *= mix(1.0, 0.42 + 0.12 * sin(seen.x * 260.0), curtain);
                        own = warm * glow * (0.55 + 0.6 * fract(key * 17.0));
                    }
                }
            } else if at.y < -half.y && at.y > -half.y - 0.040 && e.x < 1.15 {
                col = vec3<f32>(0.150, 0.130, 0.110);
            } else if e.y < 1.02 && e.x > 1.05 && e.x < 1.62 && fract(seed * 29.0) < 0.6 && bay > 0.44 {
                col = mix(vec3<f32>(0.040, 0.075, 0.070), vec3<f32>(0.105, 0.040, 0.030), fract(seed * 41.0))
                    * (0.45 + 0.65 * step(0.25, fract(at.y * 26.0)));
            }
        }
        // dark under the eaves and at the foot
        let top = select(wall, wall + rise * (1.0 - abs(u) / size.x), end);
        shade = (1.0 - 0.62 * exp(-max(top - q.y, 0.0) * 5.5)) * (0.55 + 0.45 * smoothstep(0.0, 0.5, q.y));
        gloss = max(gloss, 0.06);
    }
    if kind == 2 && !board && ln.y > 0.1 {
        shade += 9.0 * bursts(vec2<f32>(q.z, length(vec2<f32>(q.x, q.y))) + seed * 20.0, 0.17, 0.020);
        gloss += 0.25;
    }
    let back = transpose(turn);
    let wn = normalize(vec3<f32>(back * n.xz, n.y).xzy);
    let world = o + d * t;
    var light = col * town_light(world, wn) * shade;
    let r = reflect(d, wn);
    if gloss > 0.0 {
        let v = normalize(lights[4].pos.xyz - world);
        let sheen = pow(max(dot(r, v), 0.0), 14.0) * 0.9 + 0.10 * pow(1.0 - max(dot(wn, -d), 0.0), 4.0);
        light += gloss * (vec3<f32>(0.62, 0.31, 0.115) * sheen * 0.22
            + vec3<f32>(0.020, 0.028, 0.050) * (0.15 + pow(1.0 - max(dot(wn, -d), 0.0), 3.0))
            * (1.0 + 18.0 * p.cam.w) + lamps(world, wn, 0.0) * 0.16);
    }
    (*h).t = t;
    (*h).col = vec3<f32>(0.0);
    (*h).own = light + own;
    return true;
}

// The far shore with its hill.
fn shore_hit(o: vec3<f32>, d: vec3<f32>, most: f32) -> Hit {
    var h = Hit(most, vec3<f32>(0.0), vec3<f32>(0.0), 0.0);
    if d.z < 0.02 {
        return h;
    }
    for (var k = 0; k < 14; k++) {
        let z = 24.0 + 1.0 * f32(k);
        let t = (z - o.z) / d.z;
        if t >= most {
            break;
        }
        let q = o + d * t;
        let y = shore(q.x, z);
        if q.y < y {
            let deep = noise(vec2<f32>(q.x * 1.9, z));
            h.t = t;
            h.col = mix(vec3<f32>(0.022, 0.055, 0.080), vec3<f32>(0.060, 0.120, 0.145),
                noise(vec2<f32>(q.x * 7.0, q.y * 21.0 + z))) * (0.7 + 0.6 * deep);
            h.thick = 0.6;
            break;
        }
    }
    return h;
}

// The quay: a wall of old stones with a wet edge.
fn quay(o: vec3<f32>, d: vec3<f32>, most: f32) -> Hit {
    var h = Hit(most, vec3<f32>(0.0), vec3<f32>(0.0), 0.0);
    if d.z < 0.02 {
        return h;
    }
    var t = (23.8 - o.z) / d.z;
    var q = o + d * t;
    let top = 0.02;
    if q.y > top && d.y < 0.0 {
        t = (top - o.y) / d.y;
        q = o + d * t;
        if q.z > 25.6 || t > most {
            return h;
        }
        let f = vec2<f32>(q.x * 2.4 + 0.5 * wrap(floor(q.z * 3.0), 2.0), q.z * 3.0);
        let c = fract(f);
        let col = vec3<f32>(0.090, 0.082, 0.078) * (0.5 + 0.7 * hash(floor(f)))
            * mix(0.5, 1.0, step(0.06, min(c.x, c.y)));
        h.t = t;
        h.own = (col + 1.6 * bursts(q.xz, 0.16, 0.022)) * town_light(q, vec3<f32>(0.0, 1.0, 0.0))
            + lamps(q, vec3<f32>(0.0, 1.0, 0.0), 0.0) * 0.10;
        return h;
    }
    if t < 0.05 || t > most || q.y > top || q.y < LEVEL - 0.1 {
        return h;
    }
    let row = floor((q.y - LEVEL) / 0.085);
    let s = vec2<f32>(q.x / 0.27 + 0.5 * wrap(row, 2.0) + 0.2 * hash(vec2<f32>(row, 2.0)), (q.y - LEVEL) / 0.085);
    let f = fract(s);
    let id = hash(floor(s));
    var col = vec3<f32>(0.115, 0.104, 0.098) * (0.40 + 0.8 * id)
        * mix(0.35, 1.0, smoothstep(0.04, 0.12, min(min(f.x, 1.0 - f.x) * 3.0, min(f.y, 1.0 - f.y))));
    col = mix(col * vec3<f32>(0.45, 0.62, 0.42), col,
        smoothstep(0.02, 0.13, q.y - LEVEL + 0.03 * noise(vec2<f32>(q.x * 7.0, 1.0))));
    if q.y > top - 0.045 {
        col = vec3<f32>(0.150, 0.138, 0.128);
    }
    h.t = t;
    h.own = col * town_light(q, vec3<f32>(0.0, 0.25, -0.97));
    return h;
}
