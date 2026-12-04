//! Background check for a newer `OpenDefocus` release, started at plugin Load. Its only effect is
//! the update notice on the node (see [`crate::params::show_notice`]); every failure is silent.

use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

/// Releases page; GitHub redirects it to the tag of the latest release.
pub const RELEASES_URL: &str = "https://github.com/opendefocus/opendefocus/releases/latest";
/// Environment variable that turns the check off when it is set, whatever its value.
const DISABLE_VARIABLE: &str = "OPENDEFOCUS_NO_UPDATE_CHECK";
/// Limit on the whole request. Unload waits for the check, so this also bounds Unload.
const TIMEOUT: Duration = Duration::from_secs(5);
/// Path before the version in the redirect of a plugin release. The support crates tag their
/// releases with their own name, so their tags do not match.
const TAG_PATH: &str = "/releases/tag/v";

/// Version of a newer release, set once by the check.
static NEWER: OnceLock<String> = OnceLock::new();
/// The running check, joined at Unload so the library is never unloaded under it.
static CHECK: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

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

/// Waits for a running check to end, which takes at most [`TIMEOUT`]. Called at Unload.
pub fn stop() {
    let check = CHECK.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(check) = check {
        // A check that panicked only means that no notice is shown.
        check.join().ok();
    }
}

/// Returns the version of a newer release, once the check found one.
pub fn newer_version() -> Option<&'static str> {
    NEWER.get().map(String::as_str)
}

/// Asks GitHub for the latest release and records its version when it is newer than this plugin.
fn run() {
    let newer = latest_release_location()
        .and_then(|location| newer_release(&location, env!("CARGO_PKG_VERSION")));
    if let Some(version) = newer {
        // Only this thread sets the value, so it cannot be set already.
        NEWER.set(version).ok();
    }
}

/// Returns the redirect target of [`RELEASES_URL`], or `None` on any network or HTTP failure.
fn latest_release_location() -> Option<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .user_agent(concat!("opendefocus-ofx/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let response = agent.head(RELEASES_URL).call().ok()?;
    let location = response.headers().get("location")?.to_str().ok()?;
    Some(location.to_owned())
}

/// Returns the version in the release redirect `location` when it is a plugin release newer
/// than `current`. Pre-releases and anything that is not `major.minor.patch` are ignored.
fn newer_release(location: &str, current: &str) -> Option<String> {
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
    fn test_newer_release_compares_versions() {
        assert_eq!(
            newer_release(&location("v0.3.1"), "0.3.0").as_deref(),
            Some("0.3.1")
        );
        assert_eq!(
            newer_release(&location("v0.10.0"), "0.9.4").as_deref(),
            Some("0.10.0")
        );
        assert_eq!(
            newer_release(&location("v1.0.0"), "0.99.99").as_deref(),
            Some("1.0.0")
        );
        assert_eq!(newer_release(&location("v0.3.0"), "0.3.0"), None);
        assert_eq!(newer_release(&location("v0.2.9"), "0.3.0"), None);
    }

    /// Verifies that support crate releases, pre-releases and malformed answers are ignored.
    #[test]
    fn test_newer_release_ignores_other_tags() {
        for tag in [
            "circle-of-confusion-v9.0.0",
            "v9.0.0-rc.1",
            "v9.0",
            "v9.0.0.1",
            "v9..0",
            "v",
        ] {
            assert_eq!(newer_release(&location(tag), "0.3.0"), None, "{tag}");
        }
        assert_eq!(newer_release("https://github.com/login", "0.3.0"), None);
        assert_eq!(newer_release(&location("v9.0.0"), "0.3.0-dev"), None);
    }
}
