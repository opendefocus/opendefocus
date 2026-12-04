//! Update notice on the Defocus page: a label with the new version and what is new in it, and a
//! button that installs it. Both stay hidden until the release check (see [`crate::update`])
//! finds a newer version, are not saved in scripts and do not re-render.

use core::ffi::CStr;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{
    HostSuites, OFX_PARAM_PROP_ANIMATES, OFX_PARAM_PROP_EVALUATE_ON_CHANGE, OFX_PARAM_PROP_HINT,
    OFX_PARAM_PROP_PARENT, OFX_PARAM_PROP_PERSISTANT, OFX_PARAM_PROP_SECRET,
    OFX_PARAM_PROP_STRING_MODE, OFX_PARAM_STRING_IS_LABEL, OFX_PARAM_TYPE_PUSH_BUTTON,
    OFX_PARAM_TYPE_STRING, OFX_PROP_LABEL, OfxParamHandle, OfxParamSetHandle, OfxPropertySetHandle,
    Props, Result, c_int, c_string, check, param_handle, stored_suites,
};
use crate::ofx_sys::{OFX_MESSAGE_ERROR, OFX_MESSAGE_MESSAGE, OfxImageEffectHandle};
use crate::suites::post_message;
use crate::update::{Installed, RELEASES_URL, Release, can_install, install, newer_release};

/// Name of the notice label.
const NOTICE: &str = "updateNotice";
/// Name of the install button; `InstanceChanged` for it starts the install.
pub const INSTALL_BUTTON: &str = "updateInstall";
/// Group whose page shows the notice.
const NOTICE_GROUP: &CStr = c"defocus";
/// Label shown in front of the notice.
const NOTICE_LABEL: &CStr = c"Update";
/// Tooltip of the notice.
const NOTICE_HINT: &CStr =
    c"A newer OpenDefocus release is available. Set OPENDEFOCUS_NO_UPDATE_CHECK to turn the check off.";
/// Label of the install button.
const INSTALL_LABEL: &CStr = c"Install update";
/// Tooltip of the install button.
const INSTALL_HINT: &CStr = c"Downloads the new release, checks its SHA-256 checksum and installs it. Restart the application afterwards to load it.";

/// Set once an install succeeded, so a second press does not install again.
static INSTALLED: AtomicBool = AtomicBool::new(false);

/// Declares the notice and the install button on the parameter set of an effect descriptor,
/// hidden and unsaved.
///
/// # Errors
///
/// Returns [`OfxError`] if the host rejects a parameter or one of its properties.
///
/// # Safety
///
/// `param_set` must be the parameter set handle the host gave to the current describe action.
pub unsafe fn define_notice(suites: &HostSuites, param_set: OfxParamSetHandle) -> Result<()> {
    // SAFETY: forwarded from this function's contract.
    let notice = unsafe { define_hidden(suites, param_set, OFX_PARAM_TYPE_STRING, NOTICE) }?;
    notice.set_string(OFX_PROP_LABEL, 0, NOTICE_LABEL)?;
    notice.set_string(OFX_PARAM_PROP_HINT, 0, NOTICE_HINT)?;
    notice.set_string(OFX_PARAM_PROP_STRING_MODE, 0, OFX_PARAM_STRING_IS_LABEL)?;
    // SAFETY: as above.
    let button = unsafe {
        define_hidden(
            suites,
            param_set,
            OFX_PARAM_TYPE_PUSH_BUTTON,
            INSTALL_BUTTON,
        )
    }?;
    button.set_string(OFX_PROP_LABEL, 0, INSTALL_LABEL)?;
    button.set_string(OFX_PARAM_PROP_HINT, 0, INSTALL_HINT)
}

/// Defines a parameter of `kind` named `name` in the notice group: hidden, not animated, not
/// saved and without re-render. Returns its descriptor properties for the rest.
///
/// # Safety
///
/// Same contract as [`define_notice`].
unsafe fn define_hidden<'a>(
    suites: &'a HostSuites,
    param_set: OfxParamSetHandle,
    kind: &CStr,
    name: &str,
) -> Result<Props<'a>> {
    let name = c_string(name)?;
    let mut props: OfxPropertySetHandle = core::ptr::null_mut();
    // SAFETY: `param_set` is valid per the caller contract; the strings and the out pointer
    // live for the call.
    check(unsafe {
        (suites.parameter.paramDefine)(param_set, kind.as_ptr(), name.as_ptr(), &raw mut props)
    })?;
    let p = Props::new(props, suites.property);
    p.set_string(OFX_PARAM_PROP_PARENT, 0, NOTICE_GROUP)?;
    // OFX passes booleans as int.
    for (name, value) in [
        (OFX_PARAM_PROP_SECRET, 1),
        (OFX_PARAM_PROP_ANIMATES, 0),
        (OFX_PARAM_PROP_PERSISTANT, 0),
        (OFX_PARAM_PROP_EVALUATE_ON_CHANGE, 0),
    ] {
        p.set_int(name, 0, value)?;
    }
    Ok(p)
}

/// Shows the notice, and the install button where this build can install, on an instance once
/// the release check found a newer version. Does nothing before that, or when already shown.
///
/// # Errors
///
/// Returns [`OfxError`] if the suites were not stored at Load or the host rejects a call.
///
/// # Safety
///
/// `param_set` must be the parameter set of the effect instance, valid for the call.
pub unsafe fn show_notice(param_set: OfxParamSetHandle) -> Result<()> {
    let Some(release) = newer_release() else {
        return Ok(());
    };
    let suites = stored_suites()?;
    // SAFETY: `param_set` is valid per this function's contract.
    let (notice, props) = unsafe { instance_param(&suites, param_set, NOTICE) }?;
    if props.get_int(OFX_PARAM_PROP_SECRET, 0)? == 0 {
        return Ok(());
    }
    // Shown before the value is set, so an InstanceChanged that the value triggers stops above.
    props.set_int(OFX_PARAM_PROP_SECRET, 0, 0)?;
    let text = if INSTALLED.load(Ordering::Relaxed) {
        installed_text(release)
    } else {
        notice_text(release)
    };
    set_text(&suites, notice, &text)?;
    if can_install() && !INSTALLED.load(Ordering::Relaxed) {
        // SAFETY: as above.
        unsafe { set_install_visible(&suites, param_set, true) }?;
    }
    Ok(())
}

/// Installs the newer release when the user pressed the install button of `effect`, and reports
/// the outcome in a host message and in the notice.
///
/// # Errors
///
/// Returns [`OfxError`] if the suites were not stored at Load or the host rejects a call. An
/// install failure is reported to the user, not returned.
///
/// # Safety
///
/// `param_set` must be the parameter set of `effect`, valid for the call.
pub unsafe fn install_pressed(
    effect: OfxImageEffectHandle,
    param_set: OfxParamSetHandle,
) -> Result<()> {
    let Some(release) = newer_release() else {
        return Ok(());
    };
    let suites = stored_suites()?;
    if !INSTALLED.load(Ordering::Relaxed) {
        let message = match install(release) {
            Ok(installed) => {
                INSTALLED.store(true, Ordering::Relaxed);
                installed_message(release, installed)
            }
            Err(error) => {
                let text = format!(
                    "Installing OpenDefocus {} failed: {error}\nDownload it from {RELEASES_URL}",
                    release.version
                );
                return post_message(effect, OFX_MESSAGE_ERROR, &c_string(&text)?);
            }
        };
        post_message(effect, OFX_MESSAGE_MESSAGE, &c_string(&message)?)?;
    }
    // SAFETY: `param_set` is valid per this function's contract.
    let (notice, _) = unsafe { instance_param(&suites, param_set, NOTICE) }?;
    set_text(&suites, notice, &installed_text(release))?;
    // SAFETY: as above.
    unsafe { set_install_visible(&suites, param_set, false) }
}

/// Returns the notice for `release`: its version, the releases page and what is new.
fn notice_text(release: &Release) -> String {
    let mut text = format!(
        "OpenDefocus {} is available: {RELEASES_URL}",
        release.version
    );
    if !release.whats_new.is_empty() {
        text.push_str("\nWhat's new:");
        for change in &release.whats_new {
            text.push_str("\n- ");
            text.push_str(change);
        }
    }
    text
}

/// Returns the notice once `release` is installed.
fn installed_text(release: &Release) -> String {
    format!(
        "OpenDefocus {} is installed. Restart the application to load it.",
        release.version
    )
}

/// Returns the host message after a successful install of `release`.
fn installed_message(release: &Release, installed: Installed) -> String {
    match installed {
        Installed::Replaced => installed_text(release),
        Installed::InstallerStarted => format!(
            "The OpenDefocus {} installer has started. Follow it, letting it close the application if it asks, then start the application again.",
            release.version
        ),
    }
}

/// Returns the handle and instance properties of the named parameter.
///
/// # Safety
///
/// `param_set` must be valid for the call.
unsafe fn instance_param<'a>(
    suites: &'a HostSuites,
    param_set: OfxParamSetHandle,
    name: &str,
) -> Result<(OfxParamHandle, Props<'a>)> {
    // SAFETY: forwarded from this function's contract.
    let param = unsafe { param_handle(suites, param_set, name) }?;
    let mut props: OfxPropertySetHandle = core::ptr::null_mut();
    // SAFETY: `param` was just returned by the host for this parameter set.
    check(unsafe { (suites.parameter.paramGetPropertySet)(param, &raw mut props) })?;
    Ok((param, Props::new(props, suites.property)))
}

/// Sets the value of the string parameter `param` to `text`.
fn set_text(suites: &HostSuites, param: OfxParamHandle, text: &str) -> Result<()> {
    let text = c_string(text)?;
    // SAFETY: `paramSetValue` is declared as `(OfxParamHandle, ...)`; a string parameter takes
    // one `const char *`, and `text` outlives the call.
    check(unsafe { (suites.parameter.paramSetValue)(param, text.as_ptr()) })
}

/// Shows or hides the install button.
///
/// # Safety
///
/// `param_set` must be valid for the call.
unsafe fn set_install_visible(
    suites: &HostSuites,
    param_set: OfxParamSetHandle,
    visible: bool,
) -> Result<()> {
    // SAFETY: forwarded from this function's contract.
    let (_, props) = unsafe { instance_param(suites, param_set, INSTALL_BUTTON) }?;
    props.set_int(OFX_PARAM_PROP_SECRET, 0, c_int::from(!visible))
}

/// Tests for the notice text.
#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies that the notice lists what is new, and leaves the list out when there is none.
    #[test]
    fn test_notice_text_lists_changes() {
        let mut release = Release {
            version: "0.4.0".to_owned(),
            whats_new: vec!["Add a lens".to_owned(), "Fix a speck".to_owned()],
        };
        assert_eq!(
            notice_text(&release),
            format!(
                "OpenDefocus 0.4.0 is available: {RELEASES_URL}\nWhat's new:\n- Add a lens\n- Fix a speck"
            )
        );
        release.whats_new.clear();
        assert_eq!(
            notice_text(&release),
            format!("OpenDefocus 0.4.0 is available: {RELEASES_URL}")
        );
    }
}
