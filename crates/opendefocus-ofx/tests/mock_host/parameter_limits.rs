//! Renders with every parameter at both ends of its range, and every option of the choices, to find values that make the
//! plugin fail or write a NaN or infinite pixel.

use super::tiles::*;
use super::*;
use opendefocus_ofx::params::ParamDef;

/// Side of the images on the optional clips.
const IMAGE: usize = 16;
/// Blur of the scene in pixels.
const BLUR: f64 = 12.0;

/// The values of `param` to try: both ends of a range, or every option.
fn limits(param: &ParamDef) -> Vec<Value> {
    match param.kind {
        ParamKind::Double { min, max, .. } => vec![Value::Double(min), Value::Double(max)],
        ParamKind::Int { min, max, .. } => vec![Value::Int(min), Value::Int(max)],
        ParamKind::Bool { .. } => vec![Value::Int(0), Value::Int(1)],
        ParamKind::Choice { options, .. } => {
            (0..).zip(options).map(|(at, _)| Value::Int(at)).collect()
        }
        ParamKind::Color { .. } => vec![Value::Double(0.0), Value::Double(1.0)],
    }
}

/// The switches of all effects.
fn switches() -> impl Iterator<Item = &'static ParamDef> {
    PARAMS.iter().filter(|param| {
        matches!(param.kind, ParamKind::Bool { .. }) && param.name.contains("Enable")
    })
}

/// Sets `param`, all channels of a colour included.
fn set(session: &Session, param: &ParamDef, value: Value) {
    match (param.kind, value) {
        (ParamKind::Color { .. }, Value::Double(level)) => {
            session.set_param_color(param.name, [level; 3]);
        }
        (_, value) => session.set_param_value(param.name, value),
    }
}

/// Sets every parameter to its default, except for a scene with blur in front of and behind the focus.
fn reset(session: &Session) {
    for param in PARAMS {
        match param.kind {
            ParamKind::Double { default, .. } => set(session, param, Value::Double(default)),
            ParamKind::Int { default, .. } | ParamKind::Choice { default, .. } => {
                set(session, param, Value::Int(default));
            }
            ParamKind::Bool { default } => set(session, param, Value::Int(default.into())),
            ParamKind::Color { default } => session.set_param_color(param.name, default),
        }
    }
    session.set_param_value("defocusMode", Value::Int(1));
    session.set_param_value("focalPlane", Value::Double(12.0));
    session.set_param_value("size", Value::Double(BLUR));
    session.set_param_value("maxSize", Value::Double(BLUR));
}

/// Renders the scene and returns what is wrong with the result, if anything.
fn fault(session: &Session) -> Option<String> {
    let empty = vec![f32::NAN; TILE_W * TILE_H * 4];
    session.set_clip_image("Source", FULL, 4, &tile_scene_colour(), false);
    session.set_clip_image("Depth", FULL, 4, &tile_scene_depth(), false);
    session.set_clip_image("Output", FULL, 4, &empty, false);
    if session.render(FULL, 1.0) != OFX_STAT_OK {
        return Some(format!("failed: {:?}", session.last_message()));
    }
    let output = session.clip_logical("Output");
    let bad = output.iter().filter(|value| !value.is_finite()).count();
    (bad > 0).then(|| format!("{bad} values are not finite"))
}

/// Renders each parameter at its limits, the others at their defaults, with the effects on that `on` picks for it.
fn check_limits(on: impl Fn(&ParamDef, &ParamDef) -> bool) {
    let session = ready_session();
    let side = IMAGE as c_int;
    let image = vec![0.5; IMAGE * IMAGE * 4];
    for clip in ["Bokeh", "LensDirt", "WaterMap"] {
        session.set_clip_image(clip, [0, 0, side, side], 4, &image, false);
    }
    let mut faults = Vec::new();
    for param in PARAMS {
        for value in limits(param) {
            reset(&session);
            for switch in switches().filter(|switch| on(switch, param)) {
                set(&session, switch, Value::Int(1));
            }
            set(&session, param, value.clone());
            if let Some(fault) = fault(&session) {
                faults.push(format!("{} = {value:?}: {fault}", param.name));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// Checks each parameter with only its own effect on.
#[test]
#[ignore = "needs a WGPU adapter"]
fn hardware_each_parameter_renders_at_its_limits() {
    check_limits(|switch, param| switch.group == param.group);
}

/// Checks each parameter with every effect on. The physical camera is on for its own parameters only, because it rightly
/// refuses a focal plane behind the lens.
#[test]
#[ignore = "needs a WGPU adapter"]
fn hardware_each_parameter_renders_at_its_limits_among_all_effects() {
    check_limits(|switch, param| switch.name != "cameraEnabled" || switch.group == param.group);
}
