//! Update support: a background check for a newer `OpenDefocus` release, started at plugin Load,
//! and the one-click install the node offers when it finds one (see [`install`]). The check's
//! only effect is the update notice on the node; every check failure is silent.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use opendefocus_update::{CHECK_TIMEOUT, is_disabled, is_newer, latest_version};

mod bundle;
mod install;
mod loaded_library;
mod notes;

pub use install::{InstallError, Installed, can_install, install};
pub use opendefocus_update::RELEASES_URL;

/// A release newer than this plugin.
#[derive(Debug)]
pub struct Release {
    /// Its version, `major.minor.patch`.
    pub version: String,
    /// Titles of the changes in its release notes, possibly empty.
    pub whats_new: Vec<String>,
}

/// The newer release, set once by the check.
static NEWER: OnceLock<Release> = OnceLock::new();
/// The running check, joined at Unload so the library is never unloaded under it.
static CHECK: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
/// Path of the installed bundle, as the host reported it at Describe.
static BUNDLE_PATH: OnceLock<PathBuf> = OnceLock::new();

/// Starts the check on a background thread, unless the host runs in `background` (batch or
/// render farm) mode, the check is turned off by environment, or it already ran.
pub fn start(background: bool) {
    if background || is_disabled() || NEWER.get().is_some() {
        return;
    }
    let mut check = CHECK.lock().unwrap_or_else(PoisonError::into_inner);
    if check.is_none() {
        // A thread that cannot start only means that no notice is shown.
        *check = std::thread::Builder::new()
            .name("opendefocus-update-check".to_owned())
            .spawn(run)
            .ok();
    }
}

/// Waits for a running check to end, which takes at most two [`CHECK_TIMEOUT`]s. Called at Unload.
pub fn stop() {
    let check = CHECK.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(check) = check {
        // A check that panicked only means that no notice is shown.
        check.join().ok();
    }
}

/// Returns the newer release, once the check found one.
pub fn newer_release() -> Option<&'static Release> {
    NEWER.get()
}

/// Records the path of the installed bundle, from `kOfxPluginPropFilePath` at Describe. Only the
/// first path counts; the host reports the same one for every Describe. On Windows it also removes
/// a library that a previous update moved aside, now that no host has it loaded.
pub fn set_bundle_path(path: PathBuf) {
    if cfg!(windows)
        && let Some(bundle) = bundle::installed_bundle(&path)
    {
        loaded_library::remove_moved(bundle);
    }
    // A later Describe reports the same path, so a second value is dropped on purpose.
    BUNDLE_PATH.set(path).ok();
}

/// Returns the bundle path recorded at Describe.
fn bundle_path() -> Option<&'static PathBuf> {
    BUNDLE_PATH.get()
}

/// Returns an agent for the GitHub requests of the plugin, as [`opendefocus_update::agent`].
fn agent(timeout: Duration, follow_redirects: bool) -> ureq::Agent {
    opendefocus_update::agent("opendefocus-ofx", timeout, follow_redirects)
}

/// Asks GitHub for the latest release and records it, with its release notes, when it is newer
/// than this plugin.
fn run() {
    let agent = agent(CHECK_TIMEOUT, false);
    let newer =
        latest_version(&agent).filter(|version| is_newer(version, env!("CARGO_PKG_VERSION")));
    if let Some(version) = newer {
        let whats_new = notes::fetch_whats_new(&agent, &version);
        // Only this thread sets the value, so it cannot be set already.
        NEWER.set(Release { version, whats_new }).ok();
    }
}
