//! Update notice: a label on the Defocus page that stays hidden until the release check (see
//! [`crate::update`]) finds a newer version. It is not saved in scripts and does not re-render.

use core::ffi::CStr;

use super::{
    HostSuites, OFX_PARAM_PROP_ANIMATES, OFX_PARAM_PROP_EVALUATE_ON_CHANGE, OFX_PARAM_PROP_HINT,
    OFX_PARAM_PROP_PARENT, OFX_PARAM_PROP_PERSISTANT, OFX_PARAM_PROP_SECRET,
    OFX_PARAM_PROP_STRING_MODE, OFX_PARAM_STRING_IS_LABEL, OFX_PARAM_TYPE_STRING, OFX_PROP_LABEL,
    OfxParamSetHandle, OfxPropertySetHandle, Props, Result, c_string, check, param_handle,
    stored_suites,
};
use crate::update::{RELEASES_URL, newer_version};

/// Name of the notice parameter.
const NOTICE: &str = "updateNotice";
/// Group whose page shows the notice.
const NOTICE_GROUP: &CStr = c"defocus";
/// Label shown in front of the notice.
const NOTICE_LABEL: &CStr = c"Update";
/// Tooltip of the notice.
const NOTICE_HINT: &CStr = c"A newer OpenDefocus release is available. Set OPENDEFOCUS_NO_UPDATE_CHECK to turn the check off.";

/// Declares the notice on the parameter set of an effect descriptor, hidden and unsaved.
///
/// # Errors
///
/// Returns [`OfxError`] if the host rejects the parameter or one of its properties.
///
/// # Safety
///
/// `param_set` must be the parameter set handle the host gave to the current describe action.
pub unsafe fn define_notice(suites: &HostSuites, param_set: OfxParamSetHandle) -> Result<()> {
    let name = c_string(NOTICE)?;
    let mut props: OfxPropertySetHandle = core::ptr::null_mut();
    // SAFETY: `param_set` is valid per the caller contract; the strings and the out pointer
    // live for the call.
    check(unsafe {
        (suites.parameter.paramDefine)(
            param_set,
            OFX_PARAM_TYPE_STRING.as_ptr(),
            name.as_ptr(),
            &raw mut props,
        )
    })?;
    let p = Props::new(props, suites.property);
    p.set_string(OFX_PROP_LABEL, 0, NOTICE_LABEL)?;
    p.set_string(OFX_PARAM_PROP_HINT, 0, NOTICE_HINT)?;
    p.set_string(OFX_PARAM_PROP_PARENT, 0, NOTICE_GROUP)?;
    p.set_string(OFX_PARAM_PROP_STRING_MODE, 0, OFX_PARAM_STRING_IS_LABEL)?;
    // OFX passes booleans as int.
    for (name, value) in [
        (OFX_PARAM_PROP_SECRET, 1),
        (OFX_PARAM_PROP_ANIMATES, 0),
        (OFX_PARAM_PROP_PERSISTANT, 0),
        (OFX_PARAM_PROP_EVALUATE_ON_CHANGE, 0),
    ] {
        p.set_int(name, 0, value)?;
    }
    Ok(())
}

/// Shows the notice on an instance once the release check found a newer version. Does nothing
/// before that, or when the notice is already shown.
///
/// # Errors
///
/// Returns [`OfxError`] if the suites were not stored at Load or the host rejects a call.
///
/// # Safety
///
/// `param_set` must be the parameter set of the effect instance, valid for the call.
pub unsafe fn show_notice(param_set: OfxParamSetHandle) -> Result<()> {
    let Some(version) = newer_version() else {
        return Ok(());
    };
    let suites = stored_suites()?;
    // SAFETY: `param_set` is valid per this function's contract.
    let param = unsafe { param_handle(&suites, param_set, NOTICE) }?;
    let mut props: OfxPropertySetHandle = core::ptr::null_mut();
    // SAFETY: `param` was just returned by the host for this parameter set.
    check(unsafe { (suites.parameter.paramGetPropertySet)(param, &raw mut props) })?;
    let props = Props::new(props, suites.property);
    if props.get_int(OFX_PARAM_PROP_SECRET, 0)? == 0 {
        return Ok(());
    }
    // Shown before the value is set, so an InstanceChanged that the value triggers stops above.
    props.set_int(OFX_PARAM_PROP_SECRET, 0, 0)?;
    let text = c_string(&format!(
        "OpenDefocus {version} is available: {RELEASES_URL}"
    ))?;
    // SAFETY: `paramSetValue` is declared as `(OfxParamHandle, ...)`; a string parameter takes
    // one `const char *`, and `text` outlives the call.
    check(unsafe { (suites.parameter.paramSetValue)(param, text.as_ptr()) })
}
