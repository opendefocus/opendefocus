//! The check of the programs that start often: at most one request a day, remembered in a file.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{CHECK_TIMEOUT, agent, is_disabled, is_newer, latest_version, parse_version};

/// Time that the remembered answer stays good.
const DAY: Duration = Duration::from_hours(24);

/// Looks for a release newer than this program on a background thread, which calls `found` with its
/// version when there is one. Does nothing when the environment turns the check off. `program` names
/// the program in the request.
pub fn start_daily(program: &'static str, found: impl FnOnce(String) + Send + 'static) {
    if is_disabled() {
        return;
    }
    // A thread that cannot start only means that no notice is shown.
    std::thread::Builder::new()
        .name("opendefocus-update-check".to_owned())
        .spawn(move || {
            let ask = || latest_version(&agent(program, CHECK_TIMEOUT, false));
            if let Some(latest) = cache_file().and_then(|file| remembered(&file, ask))
                && is_newer(&latest, env!("CARGO_PKG_VERSION"))
            {
                found(latest);
            }
        })
        .ok();
}

/// Returns the version in `file` when that was written in the last day, and otherwise what `ask`
/// returns, which it writes. A failed `ask` counts as an answer too, so that a computer without a
/// connection does not ask at every start.
fn remembered(file: &Path, ask: impl FnOnce() -> Option<String>) -> Option<String> {
    let known = std::fs::read_to_string(file)
        .ok()
        .filter(|version| parse_version(version).is_some());
    let age = std::fs::metadata(file)
        .and_then(|file| file.modified())
        .ok()
        .and_then(|written| written.elapsed().ok());
    if age.is_some_and(|age| age < DAY) {
        return known;
    }
    let latest = ask().or(known);
    // Without the file, the next start asks again.
    if let Some(folder) = file.parent()
        && std::fs::create_dir_all(folder).is_ok()
    {
        std::fs::write(file, latest.as_deref().unwrap_or_default()).ok();
    }
    latest
}

/// Returns the file that remembers the latest version, in the cache folder of the user.
fn cache_file() -> Option<PathBuf> {
    let variable = |name| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let folder = if cfg!(windows) {
        variable("LOCALAPPDATA")?
    } else if cfg!(target_os = "macos") {
        variable("HOME")?.join("Library/Caches")
    } else {
        variable("XDG_CACHE_HOME").or_else(|| Some(variable("HOME")?.join(".cache")))?
    };
    Some(folder.join("opendefocus/latest-release"))
}

/// Tests for the daily answer.
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    /// Verifies that a second start within a day does not ask again, also after a failure.
    #[test]
    fn test_remembered_asks_once_a_day() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("opendefocus/latest-release");
        let version = || Some("1.2.3".to_owned());
        assert_eq!(remembered(&file, version), version());
        assert_eq!(remembered(&file, || panic!("asked twice")), version());

        let offline = folder.path().join("offline");
        assert_eq!(remembered(&offline, || None), None);
        assert_eq!(remembered(&offline, || panic!("asked twice")), None);
    }

    /// Verifies that an old answer is asked for again, and kept when that fails.
    #[test]
    fn test_remembered_asks_again_after_a_day() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("latest-release");
        let age = |file: &Path| {
            std::fs::File::options()
                .write(true)
                .open(file)
                .unwrap()
                .set_modified(SystemTime::now() - 2 * DAY)
                .unwrap();
        };
        std::fs::write(&file, "1.2.3").unwrap();
        age(&file);
        assert_eq!(remembered(&file, || None).as_deref(), Some("1.2.3"));
        age(&file);
        let newer = remembered(&file, || Some("1.3.0".to_owned()));
        assert_eq!(newer.as_deref(), Some("1.3.0"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "1.3.0");
    }

    /// Verifies that a damaged file is not taken for a version.
    #[test]
    fn test_remembered_ignores_a_damaged_file() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("latest-release");
        std::fs::write(&file, "<html>").unwrap();
        assert_eq!(remembered(&file, || panic!("asked")), None);
    }
}
