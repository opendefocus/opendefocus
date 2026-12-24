//! Tests of the plan of the wet lens: which light it gathers, where its water lies, and what it needs of the source.
use super::*;
use crate::datamodel::UVector2;
use ndarray::{Array2, Array3};

/// Size of the frame in pixels.
const SIZE: [usize; 2] = [640, 360];

/// Settings with an enabled wet lens.
fn settings() -> Settings {
    let mut settings = Settings::default();
    settings.render.resolution = UVector2 {
        x: SIZE[0] as u32,
        y: SIZE[1] as u32,
    };
    settings.post.wet_lens.enable = true;
    settings
}

/// Lights that a black frame with a pixel of `value` at every one of `places` gives.
fn lights_of(places: &[[usize; 2]], value: f32) -> Vec<Light> {
    let mut source = Array3::zeros((SIZE[1], SIZE[0], 4));
    for [x, y] in places {
        source.slice_mut(s![*y, *x, ..3]).fill(value);
    }
    let coc = Array2::from_elem((SIZE[1], SIZE[0]), 5.0);
    let wet = WetLens::new(&settings()).unwrap();
    wet.lights(&source.view(), &coc.view(), [0, 0])
}

#[test]
/// A light keeps its place, the size of its bokeh and its light above the threshold, and dim light gives none.
fn lights_hold_what_is_above_the_threshold() {
    let lights = lights_of(&[[100, 50]], 11.0);
    assert_eq!(lights.len(), 1);
    assert_eq!(lights[0].place[..3], [100.5, 50.5, 5.0]);
    assert!((lights[0].color[1] - 10.0).abs() < 1.0e-3);
    assert_eq!(lights_of(&[[100, 50]], 0.9), Vec::new());
    assert_eq!(lights_of(&[[100, 50]], f32::NAN), Vec::new());
}

#[test]
/// Many lights merge into few, without losing light.
fn many_lights_merge() {
    let places: Vec<_> = (0..SIZE[1] / 16)
        .flat_map(|y| (0..SIZE[0] / 16).map(move |x| [16 * x + 3, 16 * y + 9]))
        .collect();
    let lights = lights_of(&places, 11.0);
    assert!(places.len() > MAX_LIGHTS && lights.len() <= MAX_LIGHTS);
    let sum: f32 = lights.iter().map(|light| light.color[1]).sum();
    let expected = 10.0 * places.len() as f32;
    assert!((sum / expected - 1.0).abs() < 1.0e-3);
}

#[test]
/// More water gives more blobs, none gives none, and still water stays the same in every frame.
fn blobs_follow_the_amount_and_the_frame() {
    let blobs = |amount: f32, frame: f32, speed: f32| {
        let mut settings = settings();
        settings.post.wet_lens.amount = amount;
        settings.post.wet_lens.frame = frame;
        settings.post.wet_lens.speed = speed;
        WetLens::new(&settings).unwrap().blobs()
    };
    assert_eq!(blobs(0.0, 0.0, 1.0), Vec::new());
    assert!(blobs(1.0, 0.0, 1.0).len() > blobs(0.3, 0.0, 1.0).len());
    assert_eq!(blobs(0.3, 0.0, 0.0), blobs(0.3, 50.0, 0.0));
    assert_ne!(blobs(0.3, 0.0, 1.0), blobs(0.3, 50.0, 1.0));
}

#[test]
/// An active wet lens needs the whole frame around any region, and one that is off needs nothing.
fn the_whole_frame_is_needed() {
    let mut settings = settings();
    assert!(context(&settings) >= SIZE[0] as u32);
    settings.post.wet_lens.enable = false;
    assert_eq!(context(&settings), 0);
}
