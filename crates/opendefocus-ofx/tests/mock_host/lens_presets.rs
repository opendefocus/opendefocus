//! Tests of the Lens Preset choice through the mock host: what it writes, who may trigger it, and when it shows Custom.

use super::*;
use opendefocus::{LENS_PRESETS, LensPreset};
use opendefocus_ofx::ofx_sys::{OFX_CHANGE_USER_EDITED, OFX_PROP_CHANGE_REASON, OFX_PROP_NAME};
use opendefocus_ofx::params::{LENS_PRESET_PARAM, read_settings};

/// Option of the choice that means no preset.
const CUSTOM: c_int = 0;

/// Tells the plugin that the parameter `name` changed, for `reason`.
fn changed(session: &Session, name: &str, reason: &CStr) -> OfxStatus {
    let args = change_args(&OFX_TYPE_PARAMETER.to_string_lossy());
    for (property, value) in [
        (OFX_PROP_NAME, CString::new(name).expect("no NUL")),
        (OFX_PROP_CHANGE_REASON, reason.to_owned()),
    ] {
        let key = (args as usize, property.to_string_lossy().into_owned());
        store(key, 0, Value::Str(value));
    }
    session.action(OFX_ACTION_INSTANCE_CHANGED, session.effect(), args)
}

/// Chooses the option `choice` of the preset, as the user does.
fn choose(session: &Session, choice: c_int) {
    session.set_param_value(LENS_PRESET_PARAM, Value::Int(choice));
    assert_eq!(
        changed(session, LENS_PRESET_PARAM, OFX_CHANGE_USER_EDITED),
        OFX_STAT_OK
    );
}

/// The settings the parameters of `session` hold.
fn settings(session: &Session) -> Settings {
    // SAFETY: the parameter set belongs to the session, which outlives the call.
    unsafe { read_settings(session.param_set(), 0.0) }.expect("the parameters read")
}

/// Returns the presets with the option that chooses each.
fn presets() -> impl Iterator<Item = (c_int, &'static LensPreset)> {
    (1..).zip(LENS_PRESETS)
}

/// Returns the option of the choice that chooses the preset `name`.
fn option(name: &str) -> c_int {
    let found = presets().find(|(_, preset)| preset.name == name);
    found.unwrap_or_else(|| panic!("{name} is a preset")).0
}

/// Checks that choosing a preset writes its values over any other, in one undo step, and nothing else.
#[test]
fn choosing_a_preset_sets_the_lens_in_one_undo_step() {
    let session = ready_session();
    session.set_param_value("size", Value::Double(42.0));
    session.set_param_value("bokehBlades", Value::Int(9));
    session.set_param_value("barndoorsEnable", Value::Int(1));
    session.set_param_color("axialAberrationFrontColor", [0.1, 0.2, 0.3]);
    for (option, preset) in presets() {
        let mut expected = settings(&session);
        preset.apply(&mut expected);
        with(|s| s.edits.clear());
        choose(&session, option);
        assert_eq!(settings(&session), expected, "{}", preset.name);
        let edits = with(|s| s.edits.clone());
        assert_eq!(edits, [Some("Lens Preset".to_owned()), None]);
    }
    assert_eq!(settings(&session).defocus.circle_of_confusion.size, 42.0);
}

/// Checks that a preset enables the controls it uses, and greys out those it leaves off.
#[test]
fn a_preset_enables_the_controls_of_its_effects() {
    let session = ready_session();
    let effects = [
        "catseyeAmount",
        "waterDropsBlur",
        "wetLensFlares",
        "diffusionSize",
        "bloomAmount",
        "bokehBlades",
    ];
    for (name, expected) in [("Rain", 1), ("Clean", 0)] {
        choose(&session, option(name));
        for control in effects {
            let enabled = enabled_prop(&session, control);
            assert_eq!(enabled, Some(expected), "{name}: {control}");
        }
    }
}

/// Checks that only a change by the user applies a preset: not a saved project that loads, and not the plugin itself.
#[test]
fn a_preset_is_not_applied_again_when_a_project_loads() {
    let session = ready_session();
    choose(&session, option("Swirl"));
    session.set_param_value("catseyeAmount", Value::Double(0.123));
    with(|s| s.params_set.clear());
    assert_eq!(session.create_instance(), OFX_STAT_OK);
    for reason in [c"OfxChangePluginEdited", c"OfxChangeTime", c""] {
        assert_eq!(changed(&session, LENS_PRESET_PARAM, reason), OFX_STAT_OK);
        assert_eq!(changed(&session, "catseyeAmount", reason), OFX_STAT_OK);
    }
    assert!(with(|s| s.params_set.is_empty()));
}

/// Checks that the choice turns to Custom when the user edits a value of the preset, and stays for any other edit.
#[test]
fn editing_the_look_shows_custom() {
    let session = ready_session();
    for (control, value) in [
        ("catseyeAmount", Value::Double(0.123)),
        ("waterDropsAmount", Value::Double(0.5)),
        ("wetLensPlaneCount", Value::Int(2)),
        ("diffusionSize", Value::Double(0.5)),
        ("bloomThreshold", Value::Double(2.0)),
    ] {
        choose(&session, option("Rain"));
        with(|s| s.params_set.clear());
        session.set_param_value("size", Value::Double(42.0));
        assert_eq!(
            changed(&session, "size", OFX_CHANGE_USER_EDITED),
            OFX_STAT_OK
        );
        assert!(with(|s| s.params_set.is_empty()));

        session.set_param_value(control, value);
        let edited = settings(&session);
        assert_eq!(
            changed(&session, control, OFX_CHANGE_USER_EDITED),
            OFX_STAT_OK
        );
        assert_eq!(
            with(|s| s.params_set.clone()),
            [LENS_PRESET_PARAM],
            "{control}"
        );
        assert_eq!(settings(&session), edited);
    }
}

/// Checks that Custom changes nothing.
#[test]
fn custom_leaves_the_lens_alone() {
    let session = ready_session();
    session.set_param_value("catseyeEnable", Value::Int(1));
    with(|s| s.params_set.clear());
    choose(&session, CUSTOM);
    assert!(with(|s| s.params_set.is_empty()));
}

/// Checks that a host that refuses a value hears that the preset failed, and that the undo step is closed all the same.
#[test]
fn a_refused_value_fails_the_preset_and_closes_the_undo_step() {
    let session = ready_session();
    session.set_param_value(LENS_PRESET_PARAM, Value::Int(2));
    let run = |fault: Option<usize>| {
        with(|s| {
            s.edits.clear();
            s.calls = 0;
            s.fault = fault.map(|call| (call, OFX_STAT_ERR_VALUE));
        });
        let status = changed(&session, LENS_PRESET_PARAM, OFX_CHANGE_USER_EDITED);
        with(|s| (status, s.calls, s.edits.clone()))
    };
    let (status, calls, _) = run(None);
    assert_eq!(status, OFX_STAT_OK);
    let (mut refused, mut unclosed) = (0, 0);
    for call in 0..calls {
        let (status, _, edits) = run(Some(call));
        refused += usize::from(status == OFX_STAT_ERR_VALUE && edits.len() == 2);
        unclosed += usize::from(edits.len() == 1);
    }
    assert!(refused > 0);
    // Only the refused closing call itself leaves the step open.
    assert_eq!(unclosed, 1);
}
