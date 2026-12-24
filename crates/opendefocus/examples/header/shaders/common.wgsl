// What all parts share: the numbers of the moment, noise, wind and simple shapes.

// The numbers of one moment, as `Moment` in `scene.rs` fills them.
struct P {
    // xy: size of the picture in pixels, z: focal length in pixels, w: blur in pixels per 1/m.
    size: vec4<f32>,
    // xyz: place of the camera, w: light of the lightning.
    cam: vec4<f32>,
    // xyz: what the camera looks at, w: focus in 1/m.
    look: vec4<f32>,
    // x: seconds, yz: place of the wizard, w: number of the first card on the lake or beyond it.
    misc: vec4<f32>,
    // xy: first pixel of the tile, z: pass, as `Pass` in `scene.rs`.
    part: vec4<f32>,
}

// A lamp: place and radius, and colour. The first one is the lantern of the wizard, the fifth the tall harbour lamp.
struct Light {
    pos: vec4<f32>,
    col: vec4<f32>,
}

// A flat thing: place and height, and what its kind needs with the kind last.
struct Card {
    place: vec4<f32>,
    form: vec4<f32>,
}

@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var<storage, read> lights: array<Light>;
@group(0) @binding(2) var<storage, read> cards: array<Card>;
@group(0) @binding(3) var<storage, read_write> out: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read_write> depth: array<f32>;

// Distance of the sky in metres.
const FAR: f32 = 90.0;

// Height of the lake in metres.
const LEVEL: f32 = -0.30;

// A full turn.
const TAU: f32 = 6.2831853;

// Where the light of the sky comes from.
const MOON: vec3<f32> = vec3<f32>(-0.150, 0.158, 1.0);

// The film is a loop of 12 seconds: everything that moves comes back to where it was.
fn phase() -> f32 {
    return p.misc.x * TAU / 12.0;
}

// A slow drift along a circle of radius `r`.
fn drift(r: f32) -> vec2<f32> {
    return r * vec2<f32>(sin(phase()), cos(phase()));
}

// The wind blows to the right in gusts from 0 to 1, which reach what lies `lag` further along later.
fn gust(lag: f32) -> f32 {
    return 0.5 + 0.30 * sin(2.0 * phase() - lag) + 0.20 * sin(5.0 * phase() - 2.0 * lag + 1.0);
}

// The remainder of `a` after division by `n`, never negative.
fn wrap(a: f32, n: f32) -> f32 {
    return a - n * floor(a / n);
}

// A number from 0 to 1 that looks random, for a point of the plane.
fn hash(q: vec2<f32>) -> f32 {
    var a = fract(q.xyx * vec3<f32>(0.1031, 0.1030, 0.0973));
    a += dot(a, a.yzx + 33.33);
    return fract((a.x + a.y) * a.z);
}

// The same for a point in space.
fn hash3(q: vec3<f32>) -> f32 {
    var a = fract(q * 0.1031);
    a += dot(a, a.zyx + 31.32);
    return fract((a.x + a.y) * a.z);
}

// Smooth noise from 0 to 1 with a grain of 1.
fn noise(q: vec2<f32>) -> f32 {
    let i = floor(q);
    let f = fract(q);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
        mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

// The same in space.
fn noise3(q: vec3<f32>) -> f32 {
    let i = floor(q);
    let f = fract(q);
    let u = f * f * (3.0 - 2.0 * f);
    let e = vec2<f32>(0.0, 1.0);
    return mix(mix(mix(hash3(i), hash3(i + e.yxx), u.x), mix(hash3(i + e.xyx), hash3(i + e.yyx), u.x), u.y),
        mix(mix(hash3(i + e.xxy), hash3(i + e.yxy), u.x), mix(hash3(i + e.xyy), hash3(i + e.yyy), u.x), u.y), u.z);
}

// Noise that travels with `speed` and still loops: it fades into a copy of itself that started one loop earlier.
fn moving(q: vec2<f32>, speed: vec2<f32>) -> f32 {
    let k = p.misc.x / 12.0;
    let a = noise(q + speed * p.misc.x) - 0.5;
    let b = noise(q + speed * (p.misc.x - 12.0)) - 0.5;
    return (a * (1.0 - k) + b * k) / sqrt(k * k + (1.0 - k) * (1.0 - k));
}

// Five layers of noise, each finer and weaker: clouds, rock and mist.
fn fbm(q0: vec2<f32>) -> f32 {
    var q = q0;
    var a = 0.5;
    var r = 0.0;
    for (var i = 0; i < 5; i++) {
        r += a * noise(q);
        q = mat2x2<f32>(1.6, 1.2, -1.2, 1.6) * q + 3.7;
        a *= 0.5;
    }
    return r;
}

// The smaller of `a` and `b`, with the corner between them rounded over `k`: it melts two shapes together.
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

// Distance from `q` to a rod from `a` to `b` whose radius goes from `ra` to `rb`.
fn capsule(q: vec3<f32>, a: vec3<f32>, b: vec3<f32>, ra: f32, rb: f32) -> f32 {
    let ba = b - a;
    let h = clamp(dot(q - a, ba) / dot(ba, ba), 0.0, 1.0);
    return length(q - a - ba * h) - mix(ra, rb, h);
}

// Distance from `q` to a box of half size `b` with edges rounded by `r`.
fn box(q: vec3<f32>, b: vec3<f32>, r: f32) -> f32 {
    let e = abs(q) - b + r;
    return length(max(e, vec3<f32>(0.0))) + min(max(e.x, max(e.y, e.z)), 0.0) - r;
}

// Turns a vector by `a` radians.
fn rot(a: f32) -> mat2x2<f32> {
    let c = cos(a);
    let s = sin(a);
    return mat2x2<f32>(c, s, -s, c);
}
