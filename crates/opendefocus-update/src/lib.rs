//! Looks for a newer `OpenDefocus` release on GitHub, for the plugin, the command-line renderer and the viewer. It only
//! reads the version of the latest release, and every failure is silent.

use std::time::Duration;

mod daily;

pub use daily::start_daily;

/// Releases page; GitHub redirects it to the tag of the latest release.
pub const RELEASES_URL: &str = "https://github.com/opendefocus/opendefocus/releases/latest";
/// Environment variable that turns the check off when it is set, whatever its value.
const DISABLE_VARIABLE: &str = "OPENDEFOCUS_NO_UPDATE_CHECK";
/// Limit on each check request.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(5);
/// Path before the version in the redirect of an `OpenDefocus` release. The support crates tag their
/// releases with their own name, so their tags do not match.
const TAG_PATH: &str = "/releases/tag/v";

/// Whether the environment turns the check off.
#[must_use]
pub fn is_disabled() -> bool {
    std::env::var_os(DISABLE_VARIABLE).is_some()
}

/// Returns an agent for GitHub requests of `program`: `timeout` for the whole request, and the
/// response returned as is when `follow_redirects` is false.
#[must_use]
pub fn agent(program: &str, timeout: Duration, follow_redirects: bool) -> ureq::Agent {
    let builder = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .user_agent(format!("{program}/{}", env!("CARGO_PKG_VERSION")));
    let builder = if follow_redirects {
        builder
    } else {
        builder.max_redirects(0).max_redirects_will_error(false)
    };
    builder.build().into()
}

/// Asks GitHub for the version of the latest release, or `None` on any failure. `agent` must not
/// follow redirects.
#[must_use]
pub fn latest_version(agent: &ureq::Agent) -> Option<String> {
    let response = agent.head(RELEASES_URL).call().ok()?;
    released_version(response.headers().get("location")?.to_str().ok()?)
}

/// Whether the release `version` is newer than the `current` one. A pre-release never is.
#[must_use]
pub fn is_newer(version: &str, current: &str) -> bool {
    match (parse_version(version), parse_version(current)) {
        (Some(version), Some(current)) => version > current,
        _ => false,
    }
}

/// Returns the version in the release redirect `location`. Pre-releases and anything that is not
/// `major.minor.patch` are ignored, so the version is safe to put in a URL or file name.
fn released_version(location: &str) -> Option<String> {
    let (_, version) = location.rsplit_once(TAG_PATH)?;
    parse_version(version).map(|_| version.to_owned())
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

    /// Verifies that versions compare by number.
    #[test]
    fn test_is_newer_compares_versions() {
        assert!(is_newer("0.3.1", "0.3.0"));
        assert!(is_newer("0.10.0", "0.9.4"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("0.3.0", "0.3.0"));
        assert!(!is_newer("0.2.9", "0.3.0"));
        assert!(!is_newer("9.0.0", "0.3.0-dev"));
    }

    /// Verifies that support crate releases, pre-releases and malformed answers are ignored.
    #[test]
    fn test_released_version_ignores_other_tags() {
        assert_eq!(
            released_version(&location("v0.3.1")).as_deref(),
            Some("0.3.1")
        );
        for tag in [
            "circle-of-confusion-v9.0.0",
            "v9.0.0-rc.1",
            "v9.0",
            "v9.0.0.1",
            "v9..0",
            "v",
        ] {
            assert_eq!(released_version(&location(tag)), None, "{tag}");
        }
        assert_eq!(released_version("https://github.com/login"), None);
    }
}
