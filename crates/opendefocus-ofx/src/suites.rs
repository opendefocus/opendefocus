//! Host handle, suite fetching at Load, and typed property access.

use core::ffi::{CStr, c_char, c_double, c_int, c_void};
use core::ptr;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::ofx_sys::{
    NUKE_OFX_CAMERA_SUITE, NukeOfxCameraSuiteV1, OFX_IMAGE_EFFECT_HOST_PROP_IS_BACKGROUND,
    OFX_IMAGE_EFFECT_SUITE, OFX_MEMORY_SUITE, OFX_MESSAGE_ERROR, OFX_MESSAGE_SUITE,
    OFX_MULTI_THREAD_SUITE, OFX_PARAMETER_SUITE, OFX_PROPERTY_SUITE,
    OFX_STAT_ERR_MISSING_HOST_FEATURE, OFX_STAT_ERR_VALUE, OFX_STAT_OK, OfxHost,
    OfxImageEffectHandle, OfxImageEffectSuiteV1, OfxMemorySuiteV1, OfxMessageSuiteV1,
    OfxMessageSuiteV2, OfxMultiThreadSuiteV1, OfxParamHandle, OfxParameterSuiteV1,
    OfxPropertySetHandle, OfxPropertySuiteV1, OfxStatus, OfxTime,
};

/// Message id passed with [`message_error`]. Hosts use it to identify the message.
const MESSAGE_ID: &CStr = c"org.opendefocus.OpenDefocus";
/// Format string used by [`message_error`]; the text is passed as the single variadic argument.
const MESSAGE_FORMAT: &CStr = c"%s";

/// Error carrying the non-OK `OfxStatus` returned by a host call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfxError(pub OfxStatus);

impl core::fmt::Display for OfxError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "OFX host call failed with status {}", self.0)
    }
}

impl std::error::Error for OfxError {}

/// Result type for host calls.
pub type Result<T> = core::result::Result<T, OfxError>;

/// Writes a diagnostic line to stderr, prefixed with the plugin name.
#[allow(
    clippy::print_stderr,
    reason = "stderr is the only diagnostic channel when the host has no message suite or the failure happens in Drop or at the FFI boundary"
)]
pub fn diagnostic(text: &str) {
    eprintln!("opendefocus-ofx: {text}");
}

/// Converts `text` to a C string for a host call.
///
/// # Errors
///
/// Returns [`OfxError`] with `kOfxStatErrValue` when `text` contains a NUL byte.
pub fn c_string(text: &str) -> Result<std::ffi::CString> {
    std::ffi::CString::new(text).map_err(|_| OfxError(OFX_STAT_ERR_VALUE))
}

/// Maps an `OfxStatus` to `Ok(())` for `kOfxStatOK` and `Err` otherwise.
///
/// # Errors
///
/// Returns [`OfxError`] carrying `status` when it is not `kOfxStatOK`.
pub fn check(status: OfxStatus) -> Result<()> {
    if status == OFX_STAT_OK {
        Ok(())
    } else {
        Err(OfxError(status))
    }
}

/// Suites fetched from the host at Load. Pointers are valid until Unload.
///
/// The property, image effect and parameter suites are mandatory. Memory, multi-thread,
/// message and Nuke camera suites are optional in the host; callers must handle `None`.
#[derive(Clone, Copy)]
pub struct HostSuites {
    /// Property-set suite: reads and writes OFX property sets.
    pub property: &'static OfxPropertySuiteV1,
    /// Image-effect suite: effect property sets, clips and images.
    pub image_effect: &'static OfxImageEffectSuiteV1,
    /// Parameter suite: defines, reads and writes parameters.
    pub parameter: &'static OfxParameterSuiteV1,
    /// Memory suite, used for host-allocated buffers when present.
    pub memory: Option<&'static OfxMemorySuiteV1>,
    /// Multi-thread suite, used for host-managed threading when present.
    pub multi_thread: Option<&'static OfxMultiThreadSuiteV1>,
    /// Message suite, used to report errors to the user when present.
    pub message: Option<&'static OfxMessageSuiteV1>,
    /// Version 2 of the message suite, used for a message that stays on the node when present.
    pub persistent_message: Option<&'static OfxMessageSuiteV2>,
    /// Nuke's optional camera input suite. Present only in Nuke.
    pub camera: Option<&'static NukeOfxCameraSuiteV1>,
}

/// Host pointer recorded at `setHost` and cleared at Unload.
static HOST_HANDLE: Mutex<Option<HostHandle>> = Mutex::new(None);
/// Suites fetched at Load and cleared at Unload.
static HOST_SUITES: Mutex<Option<HostSuites>> = Mutex::new(None);

/// Raw pointer to the host structure passed to `setHost`, stored as an address so the
/// global can be `Send`. The host keeps it valid while the binary is loaded.
#[derive(Clone, Copy)]
struct HostHandle(usize);

/// Locks a global, recovering from poisoning so a panic in one action cannot block later ones.
fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Records the host pointer given to `setHost`.
///
/// # Safety
///
/// `host` must be null or point to an `OfxHost` that stays valid while the plugin is loaded.
pub unsafe fn set_host(host: *mut OfxHost) {
    *lock(&HOST_HANDLE) = Some(HostHandle(host as usize));
}

/// Fetches all suites the plugin uses from the host recorded by [`set_host`].
///
/// Returns `kOfxStatErrMissingHostFeature` if no host was set or a mandatory suite
/// (property, image effect, parameter) is missing. Optional suites that the host does not
/// provide are `None`.
///
/// # Errors
///
/// Returns [`OfxError`] with `kOfxStatErrMissingHostFeature` when no host was recorded or a
/// mandatory suite is missing.
///
/// # Safety
///
/// The host recorded by [`set_host`] must still be valid, which the host guarantees
/// between `setHost` and plugin unload.
pub unsafe fn load_suites() -> Result<HostSuites> {
    let host_ptr = lock(&HOST_HANDLE)
        .map(|h| h.0 as *mut OfxHost)
        .unwrap_or(ptr::null_mut());
    if host_ptr.is_null() {
        return Err(OfxError(OFX_STAT_ERR_MISSING_HOST_FEATURE));
    }
    // SAFETY: the host pointer is non-null and, per the caller contract, valid while loaded.
    let host = unsafe { &*host_ptr };
    // SAFETY: `host` is valid per the caller contract; each `fetch` call passes the NUL
    // terminated suite name and the struct type that the header defines for it at that version.
    unsafe {
        Ok(HostSuites {
            property: fetch::<OfxPropertySuiteV1>(host, OFX_PROPERTY_SUITE)?,
            image_effect: fetch::<OfxImageEffectSuiteV1>(host, OFX_IMAGE_EFFECT_SUITE)?,
            parameter: fetch::<OfxParameterSuiteV1>(host, OFX_PARAMETER_SUITE)?,
            memory: fetch_optional::<OfxMemorySuiteV1>(host, OFX_MEMORY_SUITE, 1),
            multi_thread: fetch_optional::<OfxMultiThreadSuiteV1>(host, OFX_MULTI_THREAD_SUITE, 1),
            message: fetch_optional::<OfxMessageSuiteV1>(host, OFX_MESSAGE_SUITE, 1),
            persistent_message: fetch_optional::<OfxMessageSuiteV2>(host, OFX_MESSAGE_SUITE, 2),
            camera: fetch_optional::<NukeOfxCameraSuiteV1>(host, NUKE_OFX_CAMERA_SUITE, 1),
        })
    }
}

/// Returns whether the host runs without a user interface, as in batch mode or on a render farm
/// (`kOfxImageEffectHostPropIsBackground`). A host that does not say counts as background.
#[must_use]
pub fn host_is_background(suites: &HostSuites) -> bool {
    let host_ptr = lock(&HOST_HANDLE)
        .map(|h| h.0 as *const OfxHost)
        .unwrap_or(ptr::null());
    // SAFETY: a non-null pointer was recorded by `set_host`, and the host keeps it valid while
    // the plugin is loaded.
    let Some(host) = (unsafe { host_ptr.as_ref() }) else {
        return true;
    };
    Props::new(host.host, suites.property).get_int(OFX_IMAGE_EFFECT_HOST_PROP_IS_BACKGROUND, 0)
        != Ok(0)
}

/// Asks the host for version 1 of a suite; a null result is an error.
///
/// # Safety
///
/// `host.fetchSuite` must be callable for the current host, and `T` must be the struct the
/// header defines for `name` at version 1.
unsafe fn fetch<T>(host: &OfxHost, name: &CStr) -> Result<&'static T> {
    // SAFETY: forwarded from this function's contract; `name` is NUL terminated.
    unsafe { fetch_optional::<T>(host, name, 1) }.ok_or(OfxError(OFX_STAT_ERR_MISSING_HOST_FEATURE))
}

/// Asks the host for `version` of an optional suite; `None` if the host returns null.
///
/// # Safety
///
/// Same contract as [`fetch`], at `version`.
unsafe fn fetch_optional<T>(host: &OfxHost, name: &CStr, version: c_int) -> Option<&'static T> {
    // SAFETY: `host.host` is the handle the host requires; `name` is NUL terminated and
    // outlives the call.
    let p = unsafe { (host.fetchSuite)(host.host, name.as_ptr(), version) };
    if p.is_null() {
        None
    } else {
        // SAFETY: the host returned a non-null suite pointer for this name at `version`,
        // which the caller contract says has type `T` and lives until Unload.
        Some(unsafe { &*p.cast::<T>() })
    }
}

/// Stores the suites fetched at Load.
pub fn store_suites(suites: HostSuites) {
    *lock(&HOST_SUITES) = Some(suites);
}

/// Returns the suites stored at Load, or `kOfxStatErrMissingHostFeature` if Load did not run.
///
/// # Errors
///
/// Returns [`OfxError`] with `kOfxStatErrMissingHostFeature` if no suites were stored.
pub fn stored_suites() -> Result<HostSuites> {
    lock(&HOST_SUITES).ok_or(OfxError(OFX_STAT_ERR_MISSING_HOST_FEATURE))
}

/// Clears the stored host and suites at Unload.
pub fn clear() {
    *lock(&HOST_HANDLE) = None;
    *lock(&HOST_SUITES) = None;
}

/// A property set handle with the property suite it belongs to.
#[derive(Clone, Copy)]
pub struct Props<'a> {
    /// Property set the host returned.
    handle: OfxPropertySetHandle,
    /// Property suite used to read and write `handle`.
    suite: &'a OfxPropertySuiteV1,
}

impl<'a> Props<'a> {
    /// Wraps a property set handle returned by the host.
    pub fn new(handle: OfxPropertySetHandle, suite: &'a OfxPropertySuiteV1) -> Self {
        Self { handle, suite }
    }

    /// Sets a string property at `index`.
    ///
    /// # Errors
    ///
    /// Returns the host's non-OK status as an [`OfxError`].
    pub fn set_string(&self, name: &CStr, index: c_int, value: &CStr) -> Result<()> {
        // SAFETY: the handle came from the host and is valid for this action; both strings
        // are NUL-terminated and live for the call.
        check(unsafe {
            (self.suite.propSetString)(self.handle, name.as_ptr(), index, value.as_ptr())
        })
    }

    /// Sets an integer property at `index`.
    ///
    /// # Errors
    ///
    /// Returns the host's non-OK status as an [`OfxError`].
    pub fn set_int(&self, name: &CStr, index: c_int, value: c_int) -> Result<()> {
        // SAFETY: the handle came from the host and is valid for this action.
        check(unsafe { (self.suite.propSetInt)(self.handle, name.as_ptr(), index, value) })
    }

    /// Sets a double property at `index`.
    ///
    /// # Errors
    ///
    /// Returns the host's non-OK status as an [`OfxError`].
    pub fn set_double(&self, name: &CStr, index: c_int, value: c_double) -> Result<()> {
        // SAFETY: the handle came from the host and is valid for this action.
        check(unsafe { (self.suite.propSetDouble)(self.handle, name.as_ptr(), index, value) })
    }

    /// Sets a pointer property at `index`.
    ///
    /// # Errors
    ///
    /// Returns the host's non-OK status as an [`OfxError`].
    #[allow(
        clippy::not_unsafe_ptr_arg_deref,
        reason = "opaque host handles are only passed back to the host"
    )]
    pub fn set_pointer(&self, name: &CStr, index: c_int, value: *mut c_void) -> Result<()> {
        // SAFETY: the handle came from the host and is valid for this action.
        check(unsafe { (self.suite.propSetPointer)(self.handle, name.as_ptr(), index, value) })
    }

    /// Reads a string property at `index` as an owned, lossy UTF-8 string.
    ///
    /// # Errors
    ///
    /// Returns the host's non-OK status as an [`OfxError`].
    pub fn get_string(&self, name: &CStr, index: c_int) -> Result<String> {
        let mut value: *mut c_char = ptr::null_mut();
        // SAFETY: `value` is a valid out pointer; the host returns a string owned by the
        // property set, which is copied before the set can change.
        check(unsafe {
            (self.suite.propGetString)(self.handle, name.as_ptr(), index, &raw mut value)
        })?;
        if value.is_null() {
            return Ok(String::new());
        }
        // SAFETY: the host returned a non-null NUL-terminated string for this property.
        Ok(unsafe { CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned())
    }

    /// Reads an integer property at `index`.
    ///
    /// # Errors
    ///
    /// Returns the host's non-OK status as an [`OfxError`].
    pub fn get_int(&self, name: &CStr, index: c_int) -> Result<c_int> {
        let mut value = 0;
        // SAFETY: `value` is a valid out pointer for the duration of the call.
        check(unsafe {
            (self.suite.propGetInt)(self.handle, name.as_ptr(), index, &raw mut value)
        })?;
        Ok(value)
    }

    /// Reads a double property at `index`.
    ///
    /// # Errors
    ///
    /// Returns the host's non-OK status as an [`OfxError`].
    pub fn get_double(&self, name: &CStr, index: c_int) -> Result<c_double> {
        let mut value = 0.0;
        // SAFETY: `value` is a valid out pointer for the duration of the call.
        check(unsafe {
            (self.suite.propGetDouble)(self.handle, name.as_ptr(), index, &raw mut value)
        })?;
        Ok(value)
    }

    /// Reads a pointer property at `index`.
    ///
    /// # Errors
    ///
    /// Returns the host's non-OK status as an [`OfxError`].
    pub fn get_pointer(&self, name: &CStr, index: c_int) -> Result<*mut c_void> {
        let mut value: *mut c_void = ptr::null_mut();
        // SAFETY: `value` is a valid out pointer for the duration of the call.
        check(unsafe {
            (self.suite.propGetPointer)(self.handle, name.as_ptr(), index, &raw mut value)
        })?;
        Ok(value)
    }
}

/// Reads a double parameter value at `time` through `paramGetValueAtTime`.
///
/// # Errors
///
/// Returns [`OfxError`] if the suites were not stored at Load or the host returns a non-OK status.
#[allow(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "opaque host handles are only passed back to the host"
)]
pub fn param_get_f64(param: OfxParamHandle, time: OfxTime) -> Result<f64> {
    let suites = stored_suites()?;
    let mut value: f64 = 0.0;
    // SAFETY: `paramGetValueAtTime` is declared as `(OfxParamHandle, OfxTime, ...)`. The single
    // variadic argument is a `double *` that the host writes one `double` to.
    check(unsafe { (suites.parameter.paramGetValueAtTime)(param, time, &raw mut value) })?;
    Ok(value)
}

/// Reads the red, green and blue of a colour parameter at `time`.
///
/// # Errors
///
/// Returns [`OfxError`] if the suites were not stored at Load or the host returns a non-OK status.
#[allow(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "opaque host handles are only passed back to the host"
)]
pub fn param_get_rgb(param: OfxParamHandle, time: OfxTime) -> Result<[f64; 3]> {
    let suites = stored_suites()?;
    let [mut red, mut green, mut blue] = [0.0_f64; 3];
    // SAFETY: as in [`param_get_f64`]; for an RGB parameter the host writes one `double` to each of three pointers.
    check(unsafe {
        (suites.parameter.paramGetValueAtTime)(
            param,
            time,
            &raw mut red,
            &raw mut green,
            &raw mut blue,
        )
    })?;
    Ok([red, green, blue])
}

/// Reads an integer or choice parameter value at `time`.
///
/// # Errors
///
/// Returns [`OfxError`] if the suites were not stored at Load or the host returns a non-OK status.
#[allow(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "opaque host handles are only passed back to the host"
)]
pub fn param_get_i32(param: OfxParamHandle, time: OfxTime) -> Result<i32> {
    let suites = stored_suites()?;
    let mut value: c_int = 0;
    // SAFETY: as in [`param_get_f64`], the variadic argument is an `int *` for integer and
    // choice parameters, which the OFX header defines as `int` values.
    check(unsafe { (suites.parameter.paramGetValueAtTime)(param, time, &raw mut value) })?;
    Ok(value)
}

/// Reads a boolean parameter value at `time`. OFX passes booleans as `int` (0 or 1).
///
/// # Errors
///
/// Returns [`OfxError`] if the parameter value cannot be read; see [`param_get_i32`].
pub fn param_get_bool(param: OfxParamHandle, time: OfxTime) -> Result<bool> {
    Ok(param_get_i32(param, time)? != 0)
}

/// Reads a string parameter value at `time`. The host passes `const char **`; the string is
/// copied into an owned `String` before returning, since the host may free it later.
///
/// # Errors
///
/// Returns [`OfxError`] if the suites were not stored at Load or the host returns a non-OK status.
#[allow(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "opaque host handles are only passed back to the host"
)]
pub fn param_get_string(param: OfxParamHandle, time: OfxTime) -> Result<String> {
    let suites = stored_suites()?;
    let mut value: *const c_char = ptr::null();
    // SAFETY: the variadic argument is a `const char **` that the host writes one pointer to.
    // The pointed-to string is owned by the host and valid until the parameter changes, so it
    // is copied immediately.
    check(unsafe { (suites.parameter.paramGetValueAtTime)(param, time, &raw mut value) })?;
    if value.is_null() {
        return Ok(String::new());
    }
    // SAFETY: the host returned a non-null NUL-terminated string for this parameter.
    Ok(unsafe { CStr::from_ptr(value) }
        .to_string_lossy()
        .into_owned())
}

/// Reports an error message through the message suite, with `text` as the message body.
///
/// # Errors
///
/// See [`post_message`].
pub fn message_error(effect: OfxImageEffectHandle, text: &CStr) -> Result<()> {
    post_message(effect, OFX_MESSAGE_ERROR, text)
}

/// Shows a message of `kind` (`kOfxMessageError`, `kOfxMessageMessage`, ...) through the message
/// suite, with `text` as the message body.
///
/// # Errors
///
/// Returns [`OfxError`] if the suites were not stored at Load, the message suite is missing
/// (`kOfxStatErrMissingHostFeature`), or the host returns a non-OK status.
pub fn post_message(effect: OfxImageEffectHandle, kind: &CStr, text: &CStr) -> Result<()> {
    let suites = stored_suites()?;
    let message = suites
        .message
        .ok_or(OfxError(OFX_STAT_ERR_MISSING_HOST_FEATURE))?;
    // SAFETY: `message` is declared as `(void *handle, const char *type, const char *id,
    // const char *format, ...)`. The format `%s` consumes exactly one `const char *`, the
    // NUL-terminated `text`, which lives for the call.
    check(unsafe {
        (message.message)(
            effect.cast(),
            kind.as_ptr(),
            MESSAGE_ID.as_ptr(),
            MESSAGE_FORMAT.as_ptr(),
            text.as_ptr(),
        )
    })
}

/// Shows `text` on `effect` as a message of `kind` that stays until [`clear_persistent_message`].
///
/// # Errors
///
/// Returns [`OfxError`] if the host has no version 2 of the message suite (`kOfxStatErrMissingHostFeature`) or returns a
/// non-OK status.
pub fn set_persistent_message(
    suites: &HostSuites,
    effect: OfxImageEffectHandle,
    kind: &CStr,
    text: &CStr,
) -> Result<()> {
    let message = suites
        .persistent_message
        .ok_or(OfxError(OFX_STAT_ERR_MISSING_HOST_FEATURE))?;
    // SAFETY: as in `post_message`; the function takes the same arguments.
    check(unsafe {
        (message.setPersistentMessage)(
            effect.cast(),
            kind.as_ptr(),
            MESSAGE_ID.as_ptr(),
            MESSAGE_FORMAT.as_ptr(),
            text.as_ptr(),
        )
    })
}

/// Removes the message of [`set_persistent_message`] from `effect`.
///
/// # Errors
///
/// As [`set_persistent_message`].
pub fn clear_persistent_message(suites: &HostSuites, effect: OfxImageEffectHandle) -> Result<()> {
    let message = suites
        .persistent_message
        .ok_or(OfxError(OFX_STAT_ERR_MISSING_HOST_FEATURE))?;
    // SAFETY: the function takes the handle of the effect, which the host passed to the plugin.
    check(unsafe { (message.clearPersistentMessage)(effect.cast()) })
}
