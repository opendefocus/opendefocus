//! `OpenFX` entry points: the exported plugin symbols, and the dispatch of host actions (Load,
//! Describe, Render and the rest) to the plugin's handlers.

use core::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::layers::PluginKind;
use crate::ofx_sys::{
    OFX_ACTION_CREATE_INSTANCE, OFX_ACTION_DESCRIBE, OFX_ACTION_DESTROY_INSTANCE,
    OFX_ACTION_INSTANCE_CHANGED, OFX_ACTION_LOAD, OFX_ACTION_UNLOAD, OFX_BIT_DEPTH_FLOAT,
    OFX_CHANGE_USER_EDITED, OFX_IMAGE_CLIP_PROP_COMPONENTS_OUTPUT,
    OFX_IMAGE_CLIP_PROP_DEPTH_OUTPUT, OFX_IMAGE_CLIP_PROP_OPTIONAL, OFX_IMAGE_COMPONENT_ALPHA,
    OFX_IMAGE_COMPONENT_RGBA, OFX_IMAGE_EFFECT_ACTION_DESCRIBE_IN_CONTEXT,
    OFX_IMAGE_EFFECT_ACTION_GET_CLIP_PREFERENCES, OFX_IMAGE_EFFECT_ACTION_GET_REGION_OF_DEFINITION,
    OFX_IMAGE_EFFECT_ACTION_GET_REGIONS_OF_INTEREST, OFX_IMAGE_EFFECT_ACTION_IS_IDENTITY,
    OFX_IMAGE_EFFECT_ACTION_RENDER, OFX_IMAGE_EFFECT_CONTEXT_FILTER,
    OFX_IMAGE_EFFECT_CONTEXT_GENERAL, OFX_IMAGE_EFFECT_FRAME_VARYING, OFX_IMAGE_EFFECT_PLUGIN_API,
    OFX_IMAGE_EFFECT_PLUGIN_API_VERSION, OFX_IMAGE_EFFECT_PLUGIN_PROP_FIELD_RENDER_TWICE_ALWAYS,
    OFX_IMAGE_EFFECT_PLUGIN_PROP_GROUPING, OFX_IMAGE_EFFECT_PLUGIN_PROP_HOST_FRAME_THREADING,
    OFX_IMAGE_EFFECT_PLUGIN_RENDER_THREAD_SAFETY,
    OFX_IMAGE_EFFECT_PROP_CLIP_PREFERENCES_SLAVE_PARAM, OFX_IMAGE_EFFECT_PROP_PRE_MULTIPLICATION,
    OFX_IMAGE_EFFECT_PROP_SUPPORTED_COMPONENTS, OFX_IMAGE_EFFECT_PROP_SUPPORTED_CONTEXTS,
    OFX_IMAGE_EFFECT_PROP_SUPPORTED_PIXEL_DEPTHS, OFX_IMAGE_EFFECT_PROP_SUPPORTS_MULTI_RESOLUTION,
    OFX_IMAGE_EFFECT_PROP_SUPPORTS_MULTIPLE_CLIP_DEPTHS,
    OFX_IMAGE_EFFECT_PROP_SUPPORTS_MULTIPLE_CLIP_PARS, OFX_IMAGE_EFFECT_PROP_SUPPORTS_TILES,
    OFX_IMAGE_EFFECT_PROP_TEMPORAL_CLIP_ACCESS, OFX_IMAGE_EFFECT_RENDER_INSTANCE_SAFE,
    OFX_IMAGE_PRE_MULTIPLIED, OFX_PLUGIN_PROP_FILE_PATH, OFX_PROP_CHANGE_REASON, OFX_PROP_LABEL,
    OFX_PROP_NAME, OFX_PROP_PLUGIN_DESCRIPTION, OFX_PROP_TIME, OFX_PROP_TYPE,
    OFX_STAT_ERR_BAD_HANDLE, OFX_STAT_FAILED, OFX_STAT_OK, OFX_STAT_REPLY_DEFAULT,
    OFX_TYPE_PARAMETER, OfxHost, OfxImageEffectHandle, OfxParamSetHandle, OfxPlugin,
    OfxPropertySetHandle, OfxPropertySetStruct, OfxStatus,
};
use crate::params::{
    INSTALL_BUTTON, LENS_PRESET_PARAM, apply_lens_preset, define_notice, define_params,
    install_pressed, read_settings, set_page_order, show_notice, sync_enabled, sync_lens_preset,
};
use crate::render;
use crate::suites::{
    HostSuites, Props, Result, check, host_is_background, load_suites, set_host as store_host,
    stored_suites,
};

/// Menu group the host files the plugin under.
const PLUGIN_GROUPING: &CStr = c"OpenDefocus";
/// Name of the optional clip that carries the bokeh image for the Image filter type.
const CLIP_BOKEH: &CStr = c"Bokeh";
/// Name of the optional clip with the dirt on the lens.
const CLIP_LENS_DIRT: &CStr = c"LensDirt";
/// Name of the optional clip with the map of the water drops.
const CLIP_WATER_MAP: &CStr = c"WaterMap";
/// Name of the output clip the render writes into.
const CLIP_OUTPUT: &CStr = c"Output";

/// The entry point through which the host sends its actions.
type MainEntry = unsafe extern "C" fn(
    *const c_char,
    *const c_void,
    OfxPropertySetHandle,
    OfxPropertySetHandle,
) -> OfxStatus;

/// Wrapper that lets a plugin descriptor live in a `static`. The raw pointers in it
/// point to `'static` C strings and functions, so sharing it across threads is sound.
struct SyncPlugin(OfxPlugin);
// SAFETY: the descriptor only holds pointers to 'static C string literals and to functions
// in this binary, and it is never mutated after initialization.
unsafe impl Sync for SyncPlugin {}

/// The plugin descriptors the host reads through [`OfxGetPlugin`]. OpenDefocus comes first, where it was before there
/// was another one.
static PLUGINS: [SyncPlugin; 2] = [
    descriptor(c"org.opendefocus.OpenDefocus", main_entry::<false>),
    descriptor(c"org.opendefocus.OpenDefocusLayered", main_entry::<true>),
];

/// Returns the descriptor of the plugin `identifier`: API, version, identifier and the `setHost` and `mainEntry` entry
/// points.
const fn descriptor(identifier: &'static CStr, main_entry: MainEntry) -> SyncPlugin {
    SyncPlugin(OfxPlugin {
        pluginApi: OFX_IMAGE_EFFECT_PLUGIN_API.as_ptr(),
        apiVersion: OFX_IMAGE_EFFECT_PLUGIN_API_VERSION,
        pluginIdentifier: identifier.as_ptr(),
        pluginVersionMajor: parse_version_part(env!("CARGO_PKG_VERSION_MAJOR")),
        pluginVersionMinor: parse_version_part(env!("CARGO_PKG_VERSION_MINOR")),
        setHost: set_host,
        mainEntry: main_entry,
    })
}

/// Parses one decimal part of the crate version at compile time, so the descriptor reports the
/// released version.
///
/// # Panics
///
/// Panics, failing the build, if `part` is not a decimal number.
const fn parse_version_part(part: &str) -> c_uint {
    let bytes = part.as_bytes();
    assert!(!bytes.is_empty(), "empty version part");
    let mut value: c_uint = 0;
    let mut i = 0;
    while i < bytes.len() {
        assert!(bytes[i].is_ascii_digit(), "version part is not a number");
        value = value * 10 + (bytes[i] - b'0') as c_uint;
        i += 1;
    }
    value
}

/// Returns the number of plugins in this binary.
#[allow(
    non_snake_case,
    reason = "the exported symbol name is fixed by the OFX C ABI"
)]
#[unsafe(no_mangle)]
pub extern "C" fn OfxGetNumberOfPlugins() -> c_int {
    PLUGINS.len() as c_int
}

/// Returns the `nth` plugin descriptor, or null when `nth` is out of range.
#[allow(
    non_snake_case,
    reason = "the exported symbol name is fixed by the OFX C ABI"
)]
#[unsafe(no_mangle)]
pub extern "C" fn OfxGetPlugin(nth: c_int) -> *mut crate::ofx_sys::OfxPlugin {
    usize::try_from(nth)
        .ok()
        .and_then(|nth| PLUGINS.get(nth))
        .map_or(core::ptr::null_mut(), |plugin| {
            core::ptr::addr_of!(plugin.0).cast_mut()
        })
}

/// OFX `setHost`: records the host pointer. Must not call any host function.
///
/// # Safety
///
/// Called by the host with a pointer valid for the lifetime of the loaded plugin.
unsafe extern "C" fn set_host(host: *mut OfxHost) {
    // A panic payload cannot cross the C boundary and the host has no channel to report it.
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: forwarded from this function's contract.
        unsafe { store_host(host) }
    }))
    .ok();
}

/// OFX `mainEntry` of OpenDefocus, or of OpenDefocus Layered: dispatches one action. Never unwinds across the FFI
/// boundary.
///
/// # Safety
///
/// The host passes a valid NUL-terminated `action` and valid property set handles for
/// the duration of the call, as the OFX specification requires.
unsafe extern "C" fn main_entry<const LAYERED: bool>(
    action: *const c_char,
    handle: *const c_void,
    in_args: OfxPropertySetHandle,
    out_args: OfxPropertySetHandle,
) -> OfxStatus {
    catch_unwind(AssertUnwindSafe(|| {
        if action.is_null() {
            return OFX_STAT_FAILED;
        }
        // SAFETY: the host passes a valid NUL-terminated action string.
        let action = unsafe { CStr::from_ptr(action) };
        let kind = if LAYERED {
            PluginKind::Layered
        } else {
            PluginKind::Single
        };
        dispatch(
            kind,
            action,
            handle as OfxImageEffectHandle,
            in_args,
            out_args,
        )
    }))
    .unwrap_or_else(|_| {
        crate::suites::diagnostic("panic in OFX action dispatch");
        OFX_STAT_FAILED
    })
}

/// Actions whose handle is an effect or instance handle. A null handle is an error for these.
const HANDLE_ACTIONS: &[&CStr] = &[
    OFX_ACTION_DESCRIBE,
    OFX_IMAGE_EFFECT_ACTION_DESCRIBE_IN_CONTEXT,
    OFX_ACTION_CREATE_INSTANCE,
    OFX_ACTION_DESTROY_INSTANCE,
    OFX_IMAGE_EFFECT_ACTION_RENDER,
    OFX_IMAGE_EFFECT_ACTION_GET_REGIONS_OF_INTEREST,
    OFX_IMAGE_EFFECT_ACTION_GET_REGION_OF_DEFINITION,
    OFX_IMAGE_EFFECT_ACTION_IS_IDENTITY,
    OFX_IMAGE_EFFECT_ACTION_GET_CLIP_PREFERENCES,
    OFX_ACTION_INSTANCE_CHANGED,
];

/// Routes one OFX action of the plugin `kind` to its handler. Load and Unload are handled first, unknown actions get
/// the host default, and instance actions require a non-null handle. Returns the status to report.
fn dispatch(
    kind: PluginKind,
    action: &CStr,
    handle: OfxImageEffectHandle,
    in_args: OfxPropertySetHandle,
    out_args: OfxPropertySetHandle,
) -> OfxStatus {
    if action == OFX_ACTION_LOAD {
        // SAFETY: setHost stored a valid host pointer before Load, per the OFX lifecycle.
        return status(unsafe { load() });
    }
    if action == OFX_ACTION_UNLOAD {
        crate::update::stop();
        crate::suites::clear();
        return OFX_STAT_OK;
    }
    if !HANDLE_ACTIONS.contains(&action) {
        return OFX_STAT_REPLY_DEFAULT;
    }
    if handle.is_null() {
        return OFX_STAT_ERR_BAD_HANDLE;
    }
    if action == OFX_IMAGE_EFFECT_ACTION_RENDER {
        return render::render(kind, handle, in_args);
    }
    if action == OFX_IMAGE_EFFECT_ACTION_GET_REGIONS_OF_INTEREST {
        return render::regions_of_interest(kind, handle, in_args, out_args);
    }
    if action == OFX_IMAGE_EFFECT_ACTION_GET_REGION_OF_DEFINITION {
        return render::region_of_definition(kind, handle, in_args, out_args);
    }
    if action == OFX_IMAGE_EFFECT_ACTION_GET_CLIP_PREFERENCES {
        return status(clip_preferences(handle, out_args));
    }
    let result = if action == OFX_ACTION_DESCRIBE {
        describe(handle, kind)
    } else if action == OFX_IMAGE_EFFECT_ACTION_DESCRIBE_IN_CONTEXT {
        describe_in_context(handle, kind)
    } else if action == OFX_ACTION_CREATE_INSTANCE {
        // Best effort: the UI state is cosmetic and must not stop the instance being created.
        sync_ui(handle).ok();
        render::create_instance(handle)
    } else if action == OFX_ACTION_DESTROY_INSTANCE {
        render::destroy_instance(handle)
    } else if action == OFX_ACTION_INSTANCE_CHANGED {
        instance_changed(handle, in_args)
    } else {
        return OFX_STAT_REPLY_DEFAULT;
    };
    status(result)
}

/// `InstanceChanged`: a pressed install button installs the update, and a changed parameter can
/// flip an Enable toggle. A user who chooses a lens preset gets its values, and one who edits those
/// sees Custom. Other changes are ignored.
fn instance_changed(effect: OfxImageEffectHandle, in_args: OfxPropertySetHandle) -> Result<()> {
    let suites = stored_suites()?;
    let props = Props::new(in_args, suites.property);
    // A host may omit the type; then there is nothing to sync.
    match props.get_string(OFX_PROP_TYPE, 0) {
        Ok(t) if t == OFX_TYPE_PARAMETER.to_string_lossy() => {}
        _ => return Ok(()),
    }
    let name = props.get_string(OFX_PROP_NAME, 0).unwrap_or_default();
    if name == INSTALL_BUTTON {
        // SAFETY: the parameter set was just returned by the host for this effect.
        return unsafe { install_pressed(effect, instance_param_set(&suites, effect)?) };
    }
    // A change by the plugin, or by the host as it loads a project, must leave the values as they are.
    let by_user = props
        .get_string(OFX_PROP_CHANGE_REASON, 0)
        .is_ok_and(|reason| reason == OFX_CHANGE_USER_EDITED.to_string_lossy());
    let applied = if by_user && name == LENS_PRESET_PARAM {
        // SAFETY: the parameter set was just returned by the host for this effect.
        unsafe { apply_lens_preset(instance_param_set(&suites, effect)?) }
    } else {
        Ok(())
    };
    // Cosmetic: a failure must not make the host see the edit as failed.
    sync_ui(effect).ok();
    if by_user && name != LENS_PRESET_PARAM {
        let time = props.get_double(OFX_PROP_TIME, 0).unwrap_or_default();
        let param_set = instance_param_set(&suites, effect);
        // SAFETY: as above. Only a name in a list depends on it, so a failure is harmless too.
        param_set
            .and_then(|param_set| unsafe { sync_lens_preset(param_set, time) })
            .ok();
    }
    applied
}

/// Returns the parameter set of the effect instance `effect`.
fn instance_param_set(
    suites: &HostSuites,
    effect: OfxImageEffectHandle,
) -> Result<OfxParamSetHandle> {
    let mut param_set = core::ptr::null_mut();
    // SAFETY: `effect` is the handle the host passed to this action; `param_set` is an out pointer.
    check(unsafe { (suites.image_effect.getParamSet)(effect, &raw mut param_set) })?;
    Ok(param_set)
}

/// Greys out the sub-parameters of each Enable toggle to match its value, and shows the update
/// notice once a newer release is known. Run on create as well as on change, since a host may
/// not send `InstanceChanged` when it loads a project.
fn sync_ui(effect: OfxImageEffectHandle) -> Result<()> {
    let suites = stored_suites()?;
    let param_set = instance_param_set(&suites, effect)?;
    // SAFETY: `param_set` was just returned by the host for this effect.
    let enabled = unsafe { sync_enabled(param_set) };
    // SAFETY: as above.
    let notice = unsafe { show_notice(param_set) };
    enabled.and(notice)
}

/// Converts a handler result to the OFX status it reports: OK, or the status carried by the error.
fn status(result: Result<()>) -> OfxStatus {
    match result {
        Ok(()) => OFX_STAT_OK,
        Err(error) => error.0,
    }
}

/// Fetches the host suites and stores them for later actions, and starts the release check.
///
/// # Safety
///
/// The host must have called `setHost` and keep its pointers valid until Unload.
unsafe fn load() -> Result<()> {
    // SAFETY: forwarded from this function's contract.
    let suites = unsafe { load_suites()? };
    crate::suites::store_suites(suites);
    crate::update::start(host_is_background(&suites));
    Ok(())
}

/// Declares the Output clip preferences: float RGBA, premultiplied, and whether a still picture gives other frames.
///
/// The Source premultiplication is not declared here: the OFX headers only define
/// `OfxImageEffectPropPreMultiplication` as an output clip preference, with no clip-level
/// request for the input. The render reads from the Source whether its colours still need their alpha.
fn clip_preferences(effect: OfxImageEffectHandle, out_args: OfxPropertySetHandle) -> Result<()> {
    if out_args.is_null() {
        return Err(crate::suites::OfxError(OFX_STAT_FAILED));
    }
    let suites = crate::suites::stored_suites()?;
    let props = Props::new(out_args, suites.property);
    props.set_string(
        OFX_IMAGE_CLIP_PROP_COMPONENTS_OUTPUT,
        0,
        OFX_IMAGE_COMPONENT_RGBA,
    )?;
    props.set_string(OFX_IMAGE_CLIP_PROP_DEPTH_OUTPUT, 0, OFX_BIT_DEPTH_FLOAT)?;
    props.set_string(
        OFX_IMAGE_EFFECT_PROP_PRE_MULTIPLICATION,
        0,
        OFX_IMAGE_PRE_MULTIPLIED,
    )?;
    let varies = moves_by_itself(&suites, effect).unwrap_or(false);
    // Best effort: on a host that rejects the property, drops on a still picture stay where they are.
    props
        .set_int(OFX_IMAGE_EFFECT_FRAME_VARYING, 0, c_int::from(varies))
        .ok();
    Ok(())
}

/// Returns whether the effect changes from frame to frame when neither its inputs nor its parameters do: with
/// moving water on the lens. The parameters do not animate, so their value at any time will do.
fn moves_by_itself(suites: &HostSuites, effect: OfxImageEffectHandle) -> Result<bool> {
    let param_set = instance_param_set(suites, effect)?;
    // SAFETY: `param_set` was just returned by the host for this effect.
    let post = unsafe { read_settings(param_set, 0.0) }?.post;
    let (drops, wet) = (post.water_drops, post.wet_lens);
    Ok(drops.enable && drops.speed > 0.0 || wet.enable && wet.flares > 0.0 && wet.speed > 0.0)
}

/// Describes the plugin `kind`: label, grouping, contexts, pixel depths and render safety.
///
/// Label, contexts and pixel depths are required. The rest are hints, and a host that
/// rejects one (Resolve answers `kOfxStatErrUnknown`) must not lose the whole plugin.
fn describe(effect: OfxImageEffectHandle, kind: PluginKind) -> Result<()> {
    let (label, description) = match kind {
        PluginKind::Single => (c"OpenDefocus", c"Physically based defocus blur (WGPU)."),
        PluginKind::Layered => (
            c"OpenDefocus Layered",
            c"Physically based defocus blur (WGPU) of several layers, each with its own depth.",
        ),
    };
    let suites = crate::suites::stored_suites()?;
    let props = effect_props(&suites, effect)?;
    props.set_string(OFX_PROP_LABEL, 0, label)?;
    // Without the path the update can still be shown, only not installed in place.
    if let Ok(path) = props.get_string(OFX_PLUGIN_PROP_FILE_PATH, 0) {
        crate::update::set_bundle_path(path.into());
    }
    // The filter context has one image, which must be called Source.
    let contexts = match kind {
        PluginKind::Single => &[
            OFX_IMAGE_EFFECT_CONTEXT_FILTER,
            OFX_IMAGE_EFFECT_CONTEXT_GENERAL,
        ][..],
        PluginKind::Layered => &[OFX_IMAGE_EFFECT_CONTEXT_GENERAL],
    };
    for (index, context) in contexts.iter().enumerate() {
        props.set_string(
            OFX_IMAGE_EFFECT_PROP_SUPPORTED_CONTEXTS,
            index as c_int,
            context,
        )?;
    }
    props.set_string(
        OFX_IMAGE_EFFECT_PROP_SUPPORTED_PIXEL_DEPTHS,
        0,
        OFX_BIT_DEPTH_FLOAT,
    )?;
    let hint = |name: &CStr, result: Result<()>| {
        if let Err(error) = result {
            crate::suites::diagnostic(&format!("host rejected {name:?} in describe: {}", error.0));
        }
    };
    hint(
        OFX_PROP_PLUGIN_DESCRIPTION,
        props.set_string(OFX_PROP_PLUGIN_DESCRIPTION, 0, description),
    );
    hint(
        OFX_IMAGE_EFFECT_PLUGIN_PROP_GROUPING,
        props.set_string(OFX_IMAGE_EFFECT_PLUGIN_PROP_GROUPING, 0, PLUGIN_GROUPING),
    );
    hint(
        OFX_IMAGE_EFFECT_PLUGIN_RENDER_THREAD_SAFETY,
        props.set_string(
            OFX_IMAGE_EFFECT_PLUGIN_RENDER_THREAD_SAFETY,
            0,
            OFX_IMAGE_EFFECT_RENDER_INSTANCE_SAFE,
        ),
    );
    for (name, value) in [
        (OFX_IMAGE_EFFECT_PROP_SUPPORTS_TILES, 1),
        (OFX_IMAGE_EFFECT_PROP_TEMPORAL_CLIP_ACCESS, 0),
        (OFX_IMAGE_EFFECT_PROP_SUPPORTS_MULTIPLE_CLIP_DEPTHS, 0),
        (OFX_IMAGE_EFFECT_PLUGIN_PROP_FIELD_RENDER_TWICE_ALWAYS, 0),
        (OFX_IMAGE_EFFECT_PROP_SUPPORTS_MULTI_RESOLUTION, 1),
        (OFX_IMAGE_EFFECT_PLUGIN_PROP_HOST_FRAME_THREADING, 0),
        (OFX_IMAGE_EFFECT_PROP_SUPPORTS_MULTIPLE_CLIP_PARS, 0),
    ] {
        hint(name, props.set_int(name, 0, value));
    }
    Ok(())
}

/// Declares the clips and parameters of the plugin `kind` for one context.
fn describe_in_context(effect: OfxImageEffectHandle, kind: PluginKind) -> Result<()> {
    let suites = crate::suites::stored_suites()?;

    for picture in kind.pictures() {
        define_clip(
            &suites,
            effect,
            picture.image,
            kind.images_are_optional(),
            &[OFX_IMAGE_COMPONENT_RGBA],
        )?;
        define_clip(
            &suites,
            effect,
            picture.depth,
            true,
            &[OFX_IMAGE_COMPONENT_RGBA, OFX_IMAGE_COMPONENT_ALPHA],
        )?;
    }
    define_clip(
        &suites,
        effect,
        CLIP_BOKEH,
        true,
        &[OFX_IMAGE_COMPONENT_RGBA, OFX_IMAGE_COMPONENT_ALPHA],
    )?;
    define_clip(
        &suites,
        effect,
        CLIP_OUTPUT,
        false,
        &[OFX_IMAGE_COMPONENT_RGBA],
    )?;
    // SAFETY: `effect` is the descriptor handle this DescribeInContext action received.
    unsafe { crate::camera::define_camera_input(&suites, effect) }?;
    // After the camera: hosts number the inputs in this order, and saved scripts connect them by number. New inputs come
    // last.
    for name in [CLIP_LENS_DIRT, CLIP_WATER_MAP] {
        define_clip(
            &suites,
            effect,
            name,
            true,
            &[OFX_IMAGE_COMPONENT_RGBA, OFX_IMAGE_COMPONENT_ALPHA],
        )?;
    }

    let mut param_set = core::ptr::null_mut();
    // SAFETY: `effect` is the descriptor handle the host passed to this action.
    check(unsafe { (suites.image_effect.getParamSet)(effect, &raw mut param_set) })?;
    // SAFETY: `param_set` was just returned by the host for this action.
    unsafe { define_params(&suites, param_set, kind) }?;
    // Best effort: a host that rejects a label parameter only loses the update notice.
    // SAFETY: as above.
    if let Err(error) = unsafe { define_notice(&suites, param_set) } {
        crate::suites::diagnostic(&format!("host rejected the update notice: {}", error.0));
    }
    // Best effort: Natron rejects kOfxPluginPropParamPageOrder (kOfxStatErrUnknown), on the
    // descriptor in Describe and in DescribeInContext alike. Without the property the host uses
    // the declaration order, which is PAGES order, so the failure is ignored.
    let props = effect_props(&suites, effect)?;
    set_page_order(&props).ok();
    // Best effort: without it a host may ask for the clip preferences too rarely, and drops on a still picture stay put.
    let names = [
        c"waterDropsEnable",
        c"waterDropsSpeed",
        c"wetLensEnable",
        c"wetLensFlares",
        c"wetLensSpeed",
    ];
    for (index, name) in names.into_iter().enumerate() {
        props
            .set_string(
                OFX_IMAGE_EFFECT_PROP_CLIP_PREFERENCES_SLAVE_PARAM,
                index as c_int,
                name,
            )
            .ok();
    }
    Ok(())
}

/// Declares one clip on the descriptor with the components it accepts. `optional` marks the clip
/// as one the host may leave unconnected.
fn define_clip(
    suites: &HostSuites,
    effect: OfxImageEffectHandle,
    name: &CStr,
    optional: bool,
    components: &[&CStr],
) -> Result<()> {
    let mut clip_props: OfxPropertySetHandle = core::ptr::null_mut();
    // SAFETY: `effect` is valid for this action; `name` outlives the call.
    check(unsafe { (suites.image_effect.clipDefine)(effect, name.as_ptr(), &raw mut clip_props) })?;
    let props = Props::new(clip_props, suites.property);
    for (i, component) in components.iter().enumerate() {
        props.set_string(
            OFX_IMAGE_EFFECT_PROP_SUPPORTED_COMPONENTS,
            i as c_int,
            component,
        )?;
    }
    props.set_int(OFX_IMAGE_CLIP_PROP_OPTIONAL, 0, optional as c_int)?;
    Ok(())
}

/// Property set of an effect handle (the descriptor or an instance).
pub(crate) fn effect_props(suites: &HostSuites, effect: OfxImageEffectHandle) -> Result<Props<'_>> {
    let mut handle: *mut OfxPropertySetStruct = core::ptr::null_mut();
    // SAFETY: `effect` is a handle the host passed to this action; `handle` is an out pointer.
    check(unsafe { (suites.image_effect.getPropertySet)(effect, &raw mut handle) })?;
    Ok(Props::new(handle, suites.property))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ofx_sys::{OFX_STAT_ERR_MISSING_HOST_FEATURE, OFX_STAT_REPLY_DEFAULT};
    use core::ptr::NonNull;

    /// Checks that the binary exports both plugins with the expected identifiers, API version and crate version.
    #[test]
    fn exports_both_plugins_with_their_identifiers() {
        let identifiers = [
            c"org.opendefocus.OpenDefocus",
            c"org.opendefocus.OpenDefocusLayered",
        ];
        assert_eq!(OfxGetNumberOfPlugins(), 2);
        for (nth, expected) in (0..).zip(identifiers) {
            // SAFETY: the pointer is null or refers to a static descriptor, which is always valid.
            let plugin = unsafe { OfxGetPlugin(nth).as_ref() }.expect("the plugin is exported");
            assert_eq!(plugin.apiVersion, 1);
            // SAFETY: `pluginIdentifier` is a NUL-terminated string literal inside the static
            // descriptor, so it is valid for reads for the rest of the program.
            let identifier = unsafe { CStr::from_ptr(plugin.pluginIdentifier) };
            assert_eq!(identifier, expected);
            assert_eq!(
                plugin.pluginVersionMajor.to_string(),
                env!("CARGO_PKG_VERSION_MAJOR")
            );
            assert_eq!(
                plugin.pluginVersionMinor.to_string(),
                env!("CARGO_PKG_VERSION_MINOR")
            );
        }
        assert!(OfxGetPlugin(2).is_null());
        assert!(OfxGetPlugin(-1).is_null());
    }

    /// Checks that an action the plugin does not implement is passed back to the host as default.
    #[test]
    fn unknown_action_is_ignored() {
        let status = dispatch_str(c"OfxActionGetRegionOfDefinition");
        assert_eq!(status, OFX_STAT_REPLY_DEFAULT);
    }

    /// Checks that Describe before Load reports the missing host feature instead of crashing.
    #[test]
    fn describe_before_load_reports_missing_host_feature() {
        let status = dispatch(
            PluginKind::Single,
            OFX_ACTION_DESCRIBE,
            NonNull::dangling().as_ptr(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        );
        assert_eq!(status, OFX_STAT_ERR_MISSING_HOST_FEATURE);
    }

    /// Checks that every instance action rejects a null handle with a bad-handle status.
    #[test]
    fn null_handle_is_bad_handle_for_instance_actions() {
        for action in HANDLE_ACTIONS {
            assert_eq!(
                dispatch(
                    PluginKind::Layered,
                    action,
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    core::ptr::null_mut()
                ),
                OFX_STAT_ERR_BAD_HANDLE,
                "{action:?}"
            );
        }
    }

    /// Dispatches an action with no handle or arguments, for checks that need neither.
    fn dispatch_str(action: &CStr) -> OfxStatus {
        dispatch(
            PluginKind::Single,
            action,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        )
    }
}
