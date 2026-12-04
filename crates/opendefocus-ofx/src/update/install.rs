//! One-click install of a newer release: downloads the release asset for this platform, checks
//! it against its published SHA-256 and installs it. Runs on the host's UI thread when the user
//! presses the install button on the node.

use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::loaded_library::MovedLibrary;
use super::{Release, agent, bundle, bundle_path};

/// Address of release assets; `<version>/<asset>` is appended.
const DOWNLOAD_URL: &str = "https://github.com/opendefocus/opendefocus/releases/download/v";
/// Limit on each download. Release assets are a few megabytes.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);
/// Largest release asset accepted, in bytes.
const MAX_ASSET_BYTES: u64 = 256 << 20;
/// Largest checksum file accepted, in bytes.
const MAX_CHECKSUM_BYTES: u64 = 4 << 10;
/// Length of a SHA-256 digest in hexadecimal.
const SHA256_HEX_LEN: usize = 64;
/// Platform part of the release asset name for this build, or `None` where releases ship no
/// installable asset.
const ASSET_PLATFORM: Option<&str> = if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
    Some("windows-x86_64-setup.exe")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("linux-x86_64.tar.gz")
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    Some("linux-aarch64.tar.gz")
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some("macos-arm64.pkg")
} else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    Some("macos-x86_64.pkg")
} else {
    None
};
/// Whether this platform installs through the release installer (Windows setup, macOS package)
/// instead of replacing the bundle in place.
const RUNS_INSTALLER: bool = cfg!(any(target_os = "windows", target_os = "macos"));
/// Arguments of a silent per-user update with the Windows setup: no windows or prompts, no restart,
/// and no attempt to close the host, whose loaded library was moved aside first.
const SILENT_SETUP_ARGS: [&str; 6] = [
    "/VERYSILENT",
    "/SUPPRESSMSGBOXES",
    "/NORESTART",
    "/SP-",
    "/CURRENTUSER",
    "/NOCLOSEAPPLICATIONS",
];

/// Why an install failed.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// Releases ship no asset for this operating system and architecture.
    #[error("there is no release download for this platform")]
    Unsupported,
    /// The host did not report the plugin path, so the bundle to replace is unknown.
    #[error("the host did not report where the plugin is installed")]
    UnknownLocation,
    /// A download failed or answered with an error status or too much data.
    #[error("downloading {url} failed: {reason}")]
    Download {
        /// The address that failed.
        url: String,
        /// What went wrong.
        reason: String,
    },
    /// The download does not match its published checksum.
    #[error("the download does not match its published SHA-256 checksum")]
    Checksum,
    /// The release archive has no plugin bundle.
    #[error("the release archive has no OpenDefocus.ofx.bundle")]
    MissingBundle,
    /// The silent installer reported a failure; the previous library was put back.
    #[error("the installer failed: {reason}")]
    InstallerFailed {
        /// Its exit status or the error starting it.
        reason: String,
    },
    /// Writing, moving or starting a file failed, for example without write access.
    #[error("{path}: {source}")]
    Io {
        /// The file or directory the operation failed on.
        path: PathBuf,
        /// The operating system error.
        #[source]
        source: std::io::Error,
    },
}

/// What a successful install did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    /// The bundle on disk was replaced; the host loads it on its next start.
    Replaced,
    /// The release installer was started; it finishes the install.
    InstallerStarted,
}

/// Returns whether this build can install a release: releases ship an asset for it and, where
/// the bundle is replaced in place, the host reported where it is.
#[must_use]
pub fn can_install() -> bool {
    ASSET_PLATFORM.is_some() && (RUNS_INSTALLER || bundle_path().is_some())
}

/// Downloads, verifies and installs `release`.
///
/// # Errors
///
/// Returns [`InstallError`] when the platform has no release asset, the download or checksum
/// fails, or the files cannot be written; the installed plugin is then left as it was.
pub fn install(release: &Release) -> Result<Installed, InstallError> {
    let platform = ASSET_PLATFORM.ok_or(InstallError::Unsupported)?;
    let asset = format!("OpenDefocus-OFX-{}-{platform}", release.version);
    let url = format!("{DOWNLOAD_URL}{}/{asset}", release.version);
    let agent = agent(DOWNLOAD_TIMEOUT, true);
    let data = download(&agent, &url, MAX_ASSET_BYTES)?;
    let checksum = download(&agent, &format!("{url}.sha256"), MAX_CHECKSUM_BYTES)?;
    verify(&data, &checksum)?;
    if RUNS_INSTALLER {
        start_installer(&asset, &data)
    } else {
        let installed = bundle_path().ok_or(InstallError::UnknownLocation)?;
        bundle::replace(installed, &data)?;
        Ok(Installed::Replaced)
    }
}

/// Downloads `url`, following redirects, and returns at most `limit` bytes.
///
/// # Errors
///
/// Returns [`InstallError::Download`] on a network failure, an error status or a larger body.
fn download(agent: &ureq::Agent, url: &str, limit: u64) -> Result<Vec<u8>, InstallError> {
    let failed = |reason: String| InstallError::Download {
        url: url.to_owned(),
        reason,
    };
    let mut response = agent
        .get(url)
        .call()
        .map_err(|error| failed(error.to_string()))?;
    if !response.status().is_success() {
        return Err(failed(format!("status {}", response.status())));
    }
    let mut data = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(limit + 1)
        .read_to_end(&mut data)
        .map_err(|error| failed(error.to_string()))?;
    if data.len() as u64 > limit {
        return Err(failed(format!("larger than {limit} bytes")));
    }
    Ok(data)
}

/// Checks `data` against a `sha256sum` style `checksum` file: the hexadecimal digest first.
///
/// # Errors
///
/// Returns [`InstallError::Checksum`] when the file has no digest or it does not match.
fn verify(data: &[u8], checksum: &[u8]) -> Result<(), InstallError> {
    let expected = std::str::from_utf8(checksum)
        .ok()
        .and_then(|text| text.split_whitespace().next())
        .filter(|digest| digest.len() == SHA256_HEX_LEN)
        .ok_or(InstallError::Checksum)?;
    let actual = Sha256::digest(data)
        .iter()
        .fold(String::new(), |mut hex, byte| {
            // Writing to a String cannot fail.
            write!(hex, "{byte:02x}").ok();
            hex
        });
    if actual.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(InstallError::Checksum)
    }
}

/// Writes the installer to the temporary directory and runs it. A Windows install the user can
/// write to (per user) is updated silently, see [`silent_update`]. Otherwise the installer opens:
/// the Windows setup directly, the macOS package in Installer. Both ask for administrator rights
/// themselves, and the Windows setup also to close the host, which keeps the plugin open.
///
/// # Errors
///
/// Returns [`InstallError::Io`] when the installer cannot be written or started.
fn start_installer(asset: &str, data: &[u8]) -> Result<Installed, InstallError> {
    let path = std::env::temp_dir().join(asset);
    let io = |source| InstallError::Io {
        path: path.clone(),
        source,
    };
    std::fs::write(&path, data).map_err(io)?;
    if cfg!(windows)
        && let Some(bundle) = bundle_path().and_then(|path| bundle::installed_bundle(path))
        && let Some(plugins) = bundle.parent()
        // Moving the library fails without write access, as for an install for all users.
        && let Ok(moved) = MovedLibrary::move_aside(bundle)
    {
        return silent_update(&path, plugins, moved);
    }
    let mut command = if cfg!(target_os = "macos") {
        let mut open = std::process::Command::new("open");
        open.arg(&path);
        open
    } else {
        std::process::Command::new(&path)
    };
    command.spawn().map_err(io)?;
    Ok(Installed::InstallerStarted)
}

/// Runs the Windows `setup` silently for the current user into `plugins`, after the loaded library
/// was `moved` aside so the setup can write the new one. Puts the old library back when the setup
/// fails.
///
/// # Errors
///
/// Returns [`InstallError::InstallerFailed`] when the setup fails, or [`InstallError::Io`] when
/// the old library cannot be put back either.
fn silent_update(
    setup: &Path,
    plugins: &Path,
    moved: MovedLibrary,
) -> Result<Installed, InstallError> {
    let status = std::process::Command::new(setup)
        .args(SILENT_SETUP_ARGS)
        .arg(format!("/DIR={}", plugins.display()))
        .status();
    let reason = match status {
        Ok(status) if status.success() => return Ok(Installed::Replaced),
        Ok(status) => status.to_string(),
        Err(error) => error.to_string(),
    };
    moved.restore().map_err(|source| InstallError::Io {
        path: plugins.to_owned(),
        source,
    })?;
    Err(InstallError::InstallerFailed { reason })
}

/// Tests for the checksum check.
#[cfg(test)]
mod tests {
    use super::*;

    /// SHA-256 of `abc`.
    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    /// Verifies that a matching digest passes, in either case and with a file name after it.
    #[test]
    fn test_verify_accepts_matching_digest() {
        assert!(verify(b"abc", format!("{ABC_SHA256}  asset.tar.gz\n").as_bytes()).is_ok());
        assert!(verify(b"abc", ABC_SHA256.to_uppercase().as_bytes()).is_ok());
    }

    /// Verifies that other data, a short digest and an empty file fail.
    #[test]
    fn test_verify_rejects_mismatch() {
        for (data, checksum) in [
            (&b"abd"[..], ABC_SHA256),
            (&b"abc"[..], &ABC_SHA256[1..]),
            (&b"abc"[..], ""),
        ] {
            assert!(matches!(
                verify(data, checksum.as_bytes()),
                Err(InstallError::Checksum)
            ));
        }
    }
}
