//! Moving the plugin library the host has loaded out of the way of an installer. Windows keeps a
//! loaded DLL open and refuses to overwrite it, but allows it to be renamed, so a silent installer
//! can write the new library in its place.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Folders from the bundle to the Windows library, per the OFX bundle layout.
const WINDOWS_LIBRARY: [&str; 3] = ["Contents", "Win64", "OpenDefocus.ofx"];
/// Extension added to the library that was moved aside. The installer's uninstaller removes it.
const ASIDE_EXTENSION: &str = "old";

/// A library that was moved aside; [`MovedLibrary::restore`] moves it back.
#[derive(Debug)]
pub(super) struct MovedLibrary {
    /// Where the library belongs.
    library: PathBuf,
    /// Where it was moved to.
    aside: PathBuf,
}

impl MovedLibrary {
    /// Moves the Windows library of `bundle` aside, first removing an earlier one that is no
    /// longer loaded.
    ///
    /// # Errors
    ///
    /// Returns the rename error, for example when the plugin folder is not writable, as for an
    /// install for all users.
    pub(super) fn move_aside(bundle: &Path) -> io::Result<Self> {
        let library = WINDOWS_LIBRARY
            .iter()
            .fold(bundle.to_owned(), |path, part| path.join(part));
        let aside = aside_path(&library);
        remove_stale(&aside);
        fs::rename(&library, &aside)?;
        Ok(Self { library, aside })
    }

    /// Moves the library back after a failed install, replacing anything the installer wrote.
    ///
    /// # Errors
    ///
    /// Returns the rename error; the old library then stays at its aside path.
    pub(super) fn restore(self) -> io::Result<()> {
        // A failed installer may have written part of the new library; the old one wins.
        remove_stale(&self.library);
        fs::rename(&self.aside, &self.library)
    }
}

/// Removes the library a previous update moved aside from the Windows library of `bundle`,
/// once the host that had it loaded is gone.
pub(super) fn remove_moved(bundle: &Path) {
    let library = WINDOWS_LIBRARY
        .iter()
        .fold(bundle.to_owned(), |path, part| path.join(part));
    remove_stale(&aside_path(&library));
}

/// Returns the path a library is moved aside to.
fn aside_path(library: &Path) -> PathBuf {
    let mut aside = library.as_os_str().to_owned();
    aside.push(".");
    aside.push(ASIDE_EXTENSION);
    aside.into()
}

/// Removes the file at `path` if it can be removed.
fn remove_stale(path: &Path) {
    // Missing is the normal case, and a file another running host still has loaded stays until
    // a later update or uninstall removes it.
    fs::remove_file(path).ok();
}

/// Tests for moving a library aside and back.
#[cfg(test)]
mod tests {
    use super::*;

    /// Creates a bundle for one test with a library containing `contents`; returns the bundle.
    fn bundle(test: &str, contents: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("opendefocus-library-{test}-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        let bundle = root.join("OpenDefocus.ofx.bundle");
        let library = WINDOWS_LIBRARY
            .iter()
            .fold(bundle.clone(), |path, part| path.join(part));
        fs::create_dir_all(library.parent().expect("library folder")).expect("create bundle");
        fs::write(&library, contents).expect("write library");
        bundle
    }

    /// Verifies that the library moves aside, a new one can take its place, and the old one is
    /// removed later.
    #[test]
    fn test_move_aside_frees_the_library_path() {
        let bundle = bundle("aside", "old");
        let moved = MovedLibrary::move_aside(&bundle).expect("move aside");
        assert!(!moved.library.exists());
        assert_eq!(fs::read_to_string(&moved.aside).expect("read aside"), "old");
        fs::write(&moved.library, "new").expect("write new library");
        remove_moved(&bundle);
        assert!(!moved.aside.exists());
        assert_eq!(
            fs::read_to_string(&moved.library).expect("read library"),
            "new"
        );
        fs::remove_dir_all(bundle.parent().expect("root")).ok();
    }

    /// Verifies that restoring puts the old library back over a partly written new one.
    #[test]
    fn test_restore_puts_the_old_library_back() {
        let bundle = bundle("restore", "old");
        let moved = MovedLibrary::move_aside(&bundle).expect("move aside");
        let library = moved.library.clone();
        fs::write(&library, "partial").expect("write partial library");
        moved.restore().expect("restore");
        assert_eq!(fs::read_to_string(&library).expect("read library"), "old");
        fs::remove_dir_all(bundle.parent().expect("root")).ok();
    }

    /// Verifies that a bundle without a library cannot be moved aside.
    #[test]
    fn test_move_aside_fails_without_library() {
        let root =
            std::env::temp_dir().join(format!("opendefocus-library-none-{}", std::process::id()));
        assert!(MovedLibrary::move_aside(&root.join("OpenDefocus.ofx.bundle")).is_err());
    }
}
