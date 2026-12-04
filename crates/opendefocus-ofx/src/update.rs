//! Update support: a background check for a newer `OpenDefocus` release, started at plugin Load,
//! and the one-click install the node offers when it finds one (see [`install`]). The check's
//! only effect is the update notice on the node; every check failure is silent.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

mod bundle;
mod install;
mod loaded_library;
mod notes;

pub use install::{InstallError, Installed, can_install, install};

/// Releases page; GitHub redirects it to the tag of the latest release.
pub const RELEASES_URL: &str = "https://github.com/opendefocus/opendefocus/releases/latest";
/// Environment variable that turns the check, and with it the install, off when it is set,
/// whatever its value.
const DISABLE_VARIABLE: &str = "OPENDEFOCUS_NO_UPDATE_CHECK";
/// Limit on each check request. Unload waits for the check, so this also bounds Unload.
const CHECK_TIMEOUT: Duration = Duration::from_secs(5);
/// Path before the version in the redirect of a plugin release. The support crates tag their
/// releases with their own name, so their tags do not match.
const TAG_PATH: &str = "/releases/tag/v";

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
    if background || std::env::var_os(DISABLE_VARIABLE).is_some() || NEWER.get().is_some() {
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

/// Returns an agent for GitHub requests: `timeout` for the whole request, and the response
/// returned as is when `follow_redirects` is false.
fn agent(timeout: Duration, follow_redirects: bool) -> ureq::Agent {
    let builder = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .user_agent(concat!("opendefocus-ofx/", env!("CARGO_PKG_VERSION")));
    let builder = if follow_redirects {
        builder
    } else {
        builder.max_redirects(0).max_redirects_will_error(false)
    };
    builder.build().into()
}

/// Asks GitHub for the latest release and records it, with its release notes, when it is newer
/// than this plugin.
fn run() {
    let agent = agent(CHECK_TIMEOUT, false);
    let newer = latest_release_location(&agent)
        .and_then(|location| newer_version(&location, env!("CARGO_PKG_VERSION")));
    if let Some(version) = newer {
        let whats_new = notes::fetch_whats_new(&agent, &version);
        // Only this thread sets the value, so it cannot be set already.
        NEWER.set(Release { version, whats_new }).ok();
    }
}

/// Returns the redirect target of [`RELEASES_URL`], or `None` on any network or HTTP failure.
fn latest_release_location(agent: &ureq::Agent) -> Option<String> {
    let response = agent.head(RELEASES_URL).call().ok()?;
    let location = response.headers().get("location")?.to_str().ok()?;
    Some(location.to_owned())
}

/// Returns the version in the release redirect `location` when it is a plugin release newer
/// than `current`. Pre-releases and anything that is not `major.minor.patch` are ignored, so
/// the version is safe to put in a URL or file name.
fn newer_version(location: &str, current: &str) -> Option<String> {
    let (_, version) = location.rsplit_once(TAG_PATH)?;
    (parse_version(version)? > parse_version(current)?).then(|| version.to_owned())
}

/// Parses `major.minor.patch` into its numbers, or `None` for any other form.
fn parse_version(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.').map(|part| part.parse::<u64>().ok());
    let parsed = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(parsed)
}

/// Tests for reading the release redirect.
#[cfg(test)]
mod tests {
    use super::*;

    /// Release redirect for `tag`, as GitHub sends it.
    fn location(tag: &str) -> String {
        format!("https://github.com/opendefocus/opendefocus/releases/tag/{tag}")
    }

    /// Verifies that only a newer plugin release counts.
    #[test]
    fn test_newer_version_compares_versions() {
        assert_eq!(
            newer_version(&location("v0.3.1"), "0.3.0").as_deref(),
            Some("0.3.1")
        );
        assert_eq!(
            newer_version(&location("v0.10.0"), "0.9.4").as_deref(),
            Some("0.10.0")
        );
        assert_eq!(
            newer_version(&location("v1.0.0"), "0.99.99").as_deref(),
            Some("1.0.0")
        );
        assert_eq!(newer_version(&location("v0.3.0"), "0.3.0"), None);
        assert_eq!(newer_version(&location("v0.2.9"), "0.3.0"), None);
    }

    /// Verifies that support crate releases, pre-releases and malformed answers are ignored.
    #[test]
    fn test_newer_version_ignores_other_tags() {
        for tag in [
            "circle-of-confusion-v9.0.0",
            "v9.0.0-rc.1",
            "v9.0",
            "v9.0.0.1",
            "v9..0",
            "v",
        ] {
            assert_eq!(newer_version(&location(tag), "0.3.0"), None, "{tag}");
        }
        assert_eq!(newer_version("https://github.com/login", "0.3.0"), None);
        assert_eq!(newer_version(&location("v9.0.0"), "0.3.0-dev"), None);
    }
}
