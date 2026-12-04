//! In-place install from a release tarball: unpacks its bundle next to the installed one and
//! swaps the two with renames, so a failure leaves the installed plugin in place. Used on Linux,
//! where the host keeps the loaded library mapped after its file is replaced.

use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use flate2::read::GzDecoder;

use super::install::InstallError;

/// Directory name of the plugin bundle.
const BUNDLE_NAME: &str = "OpenDefocus.ofx.bundle";
/// Directory the release is unpacked into, next to the bundle so that renames stay on one
/// file system. Hosts only load directories that end in `.ofx.bundle`.
const STAGING_NAME: &str = ".OpenDefocus.ofx.bundle.update";
/// Name the installed bundle is moved to before it is removed.
const PREVIOUS_NAME: &str = ".OpenDefocus.ofx.bundle.previous";

/// Returns the bundle directory in a plugin path the host reported: the nearest ancestor (or the
/// path itself) named [`BUNDLE_NAME`].
pub(super) fn installed_bundle(path: &Path) -> Option<&Path> {
    path.ancestors()
        .find(|ancestor| ancestor.file_name() == Some(OsStr::new(BUNDLE_NAME)))
}

/// Replaces the bundle at `plugin_path` with the bundle in the gzip `tarball`.
///
/// # Errors
///
/// Returns [`InstallError`] when the path holds no bundle, the archive has none, or a file
/// operation fails, such as without write access to the plugin directory.
pub(super) fn replace(plugin_path: &Path, tarball: &[u8]) -> Result<(), InstallError> {
    let installed = installed_bundle(plugin_path).ok_or(InstallError::UnknownLocation)?;
    let plugins = installed.parent().ok_or(InstallError::UnknownLocation)?;
    let staging = plugins.join(STAGING_NAME);
    let previous = plugins.join(PREVIOUS_NAME);
    remove_if_present(&staging)?;
    remove_if_present(&previous)?;
    fs::create_dir(&staging).map_err(|source| io_error(&staging, source))?;
    let result = unpack_and_swap(installed, &staging, &previous, tarball);
    // The staging directory is scratch space; a leftover is cleared by the next install.
    fs::remove_dir_all(&staging).ok();
    result
}

/// Unpacks `tarball` into `staging`, moves `installed` to `previous` and the new bundle into its
/// place, then removes `previous`. Moves the old bundle back when the second move fails.
///
/// # Errors
///
/// Returns [`InstallError`] when unpacking or a move fails, or the archive has no bundle.
fn unpack_and_swap(
    installed: &Path,
    staging: &Path,
    previous: &Path,
    tarball: &[u8],
) -> Result<(), InstallError> {
    // `unpack` skips entries with absolute paths or `..`, so nothing lands outside `staging`.
    tar::Archive::new(GzDecoder::new(tarball))
        .unpack(staging)
        .map_err(|source| io_error(staging, source))?;
    let unpacked = staging.join(BUNDLE_NAME);
    if !unpacked.is_dir() {
        return Err(InstallError::MissingBundle);
    }
    fs::rename(installed, previous).map_err(|source| io_error(installed, source))?;
    if let Err(source) = fs::rename(&unpacked, installed) {
        // If moving back fails too, the old bundle stays at `previous` and the error names the
        // path the user has to fix.
        fs::rename(previous, installed).ok();
        return Err(io_error(installed, source));
    }
    // The running host keeps the old library mapped after its file is removed. A leftover is
    // cleared by the next install.
    fs::remove_dir_all(previous).ok();
    Ok(())
}

/// Removes the directory `path` and its contents when it exists.
///
/// # Errors
///
/// Returns [`InstallError::Io`] when it exists but cannot be removed.
fn remove_if_present(path: &Path) -> Result<(), InstallError> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(io_error(path, error)),
        _ => Ok(()),
    }
}

/// Wraps an operating system error with the path it happened on.
fn io_error(path: &Path, source: std::io::Error) -> InstallError {
    InstallError::Io {
        path: path.to_owned(),
        source,
    }
}

/// Tests for the in-place bundle swap.
#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use std::path::PathBuf;

    /// Path of the library inside a bundle.
    const LIBRARY: &str = "Contents/Linux-x86-64/OpenDefocus.ofx";

    /// Returns a gzip tarball holding `files`, as (path, contents) pairs.
    fn tarball(files: &[(&str, &str)]) -> Vec<u8> {
        let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (path, contents) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(contents.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, path, contents.as_bytes())
                .expect("append to tarball");
        }
        builder
            .into_inner()
            .expect("finish tarball")
            .finish()
            .expect("finish gzip")
    }

    /// Creates an empty plugins directory for one test, holding an installed bundle whose
    /// library contains `old`, and returns the path of that library.
    fn installed(test: &str) -> PathBuf {
        let plugins =
            std::env::temp_dir().join(format!("opendefocus-update-{test}-{}", std::process::id()));
        fs::remove_dir_all(&plugins).ok();
        let library = plugins.join(BUNDLE_NAME).join(LIBRARY);
        fs::create_dir_all(library.parent().expect("library directory")).expect("create bundle");
        fs::write(&library, "old").expect("write library");
        library
    }

    /// Verifies that the new bundle replaces the old one and no scratch directories remain.
    #[test]
    fn test_replace_swaps_bundle() {
        let library = installed("swap");
        let plugins = library.ancestors().nth(4).expect("plugins directory");
        let release = tarball(&[
            ("install.sh", "#!/bin/sh"),
            (&format!("{BUNDLE_NAME}/{LIBRARY}"), "new"),
        ]);
        replace(&library, &release).expect("replace bundle");
        assert_eq!(fs::read_to_string(&library).expect("read library"), "new");
        let mut names: Vec<_> = fs::read_dir(plugins)
            .expect("list plugins")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        names.sort();
        assert_eq!(names, [BUNDLE_NAME]);
        fs::remove_dir_all(plugins).ok();
    }

    /// Verifies that an archive without a bundle leaves the installed bundle in place.
    #[test]
    fn test_replace_keeps_bundle_without_new_one() {
        let library = installed("missing");
        let plugins = library.ancestors().nth(4).expect("plugins directory");
        let release = tarball(&[("install.sh", "#!/bin/sh")]);
        assert!(matches!(
            replace(&library, &release),
            Err(InstallError::MissingBundle)
        ));
        assert_eq!(fs::read_to_string(&library).expect("read library"), "old");
        fs::remove_dir_all(plugins).ok();
    }

    /// Verifies that the bundle is found from the bundle, a file inside it, or not at all.
    #[test]
    fn test_installed_bundle_finds_bundle_directory() {
        let bundle = Path::new("/usr/OFX/Plugins/OpenDefocus.ofx.bundle");
        assert_eq!(installed_bundle(bundle), Some(bundle));
        assert_eq!(installed_bundle(&bundle.join(LIBRARY)), Some(bundle));
        assert_eq!(installed_bundle(Path::new("/usr/OFX/Plugins")), None);
    }
}
