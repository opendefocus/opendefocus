//! Builds the OFX installer of the host platform, installs it into a scratch location, checks
//! and loads the installed plugin library, and uninstalls it again.
use crate::package::package_ofx;
use anyhow::{Context, Result, bail, ensure};
use duct::cmd;
use std::{
    ffi::c_int,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Folder name of the OpenFX bundle inside the installer payload.
const BUNDLE_NAME: &str = "OpenDefocus.ofx.bundle";
/// File name of the plugin library inside the bundle's architecture folder.
const PLUGIN_BINARY: &str = "OpenDefocus.ofx";
/// Icon the hosts show for the plugin, named after the plugin identifier.
const PLUGIN_ICON: &str = "org.opendefocus.OpenDefocus.png";
/// Smallest size of a real plugin library; an empty or truncated file is a broken package.
const MINIMUM_BINARY_BYTES: u64 = 1_000_000;
/// Folder the macOS package must install into.
const MACOS_INSTALL_LOCATION: &str = "/Library/OFX/Plugins";
/// Arguments the plugin's update button passes to the Windows setup for a silent per-user
/// update, before `/DIR`.
const SILENT_UPDATE_ARGS: [&str; 6] = [
    "/VERYSILENT",
    "/SUPPRESSMSGBOXES",
    "/NORESTART",
    "/SP-",
    "/CURRENTUSER",
    "/NOCLOSEAPPLICATIONS",
];
/// Registry key of the user's environment variables.
const USER_ENVIRONMENT_KEY: &str = r"HKCU\Environment";
/// Variable the per-user Windows install adds its folder to, so hosts find the plugin.
const PLUGIN_PATH_VARIABLE: &str = "OFX_PLUGIN_PATH";
/// How long the Windows uninstaller may take to remove the bundle; it finishes in the background.
const UNINSTALL_TIMEOUT: Duration = Duration::from_secs(60);
/// Pause between checks while waiting for the uninstaller.
const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// Number of plugins the library exposes through `OfxGetNumberOfPlugins`.
const EXPECTED_PLUGIN_COUNT: c_int = 1;

/// A plugin bundle installed from the host's installer into a scratch folder.
pub struct InstalledPlugin {
    /// Scratch folder holding the installation; removed when this value is dropped.
    scratch: tempfile::TempDir,
    /// The installed (or, on macOS, expanded) bundle.
    bundle: PathBuf,
    /// The installer it came from.
    installer: PathBuf,
}

impl InstalledPlugin {
    /// Builds the installer for the host and installs it into a temporary folder.
    ///
    /// # Errors
    /// Fails when the build or the installer fails.
    pub fn install() -> Result<Self> {
        let installer = package_ofx()?;
        let scratch = tempfile::tempdir().context("Creating the scratch folder")?;
        let bundle = install(&installer, scratch.path())?;
        Ok(Self {
            scratch,
            bundle,
            installer,
        })
    }

    /// Folder that contains the installed bundle, usable as `OFX_PLUGIN_PATH`.
    ///
    /// # Errors
    /// Fails when the bundle path has no parent folder.
    pub fn plugin_directory(&self) -> Result<&Path> {
        self.bundle
            .parent()
            .context("The installed bundle has no parent folder")
    }

    /// Removes the installation with the platform's own uninstaller and checks it is gone.
    ///
    /// # Errors
    /// Fails when the uninstaller fails or leaves the bundle behind.
    pub fn uninstall(self) -> Result<()> {
        uninstall(self.scratch.path(), &self.bundle)
    }
}

/// Builds the installer for the host, installs it into a temporary folder, verifies the
/// installed bundle, loads its library and removes it again.
///
/// # Errors
/// Fails when the build or the installer fails, the installed bundle is incomplete, the
/// library does not load, or the uninstaller leaves the bundle behind.
pub fn test_installer() -> Result<()> {
    let installed = InstalledPlugin::install()?;
    check_bundle(&installed.bundle)?;
    load_plugin(&installed.bundle)?;
    if std::env::consts::OS == "windows" {
        check_user_install(&installed)?;
        update_over_loaded_library(&installed.installer, &installed.bundle)?;
    }
    installed.uninstall()?;
    log::info!("Installer test passed");
    Ok(())
}

/// Installs `installer` below `scratch` and returns where the bundle ends up. macOS packages
/// are expanded instead of installed, because installing needs administrator rights and
/// changes the machine.
///
/// # Errors
/// Fails when the platform has no installer or the installer exits with an error.
fn install(installer: &Path, scratch: &Path) -> Result<PathBuf> {
    match std::env::consts::OS {
        "linux" => install_linux(installer, scratch),
        "windows" => install_windows(installer, scratch),
        "macos" => expand_macos(installer, scratch),
        other => bail!("No installer test for {other}"),
    }
}

/// Extracts the archive and runs its `install.sh` twice into a scratch prefix, the second
/// time to cover the replacement of an existing install.
///
/// # Errors
/// Fails when extraction or the script fails.
fn install_linux(archive: &Path, scratch: &Path) -> Result<PathBuf> {
    let extracted = scratch.join("extracted");
    std::fs::create_dir_all(&extracted)?;
    cmd!("tar", "-xzf", archive, "-C", &extracted).run()?;
    let prefix = scratch.join("prefix");
    for _ in 0..2 {
        cmd!("sh", extracted.join("install.sh"), "--prefix", &prefix).run()?;
    }
    Ok(prefix.join("OFX").join("Plugins").join(BUNDLE_NAME))
}

/// Runs the Inno Setup installer silently into a scratch folder.
///
/// # Errors
/// Fails when the installer exits with an error.
fn install_windows(setup: &Path, scratch: &Path) -> Result<PathBuf> {
    let plugins = scratch.join("Plugins");
    cmd(
        setup.as_os_str(),
        [
            "/VERYSILENT".into(),
            "/SUPPRESSMSGBOXES".into(),
            "/NORESTART".into(),
            "/SP-".into(),
            format!("/DIR={}", plugins.display()),
        ],
    )
    .run()?;
    Ok(plugins.join(BUNDLE_NAME))
}

/// Expands the product archive and checks that its component installs into the OFX folder.
/// Returns the bundle inside the expanded payload.
///
/// # Errors
/// Fails when the package cannot be expanded, has no bundle, or installs elsewhere.
fn expand_macos(package: &Path, scratch: &Path) -> Result<PathBuf> {
    let expanded = scratch.join("expanded");
    cmd!("pkgutil", "--expand-full", package, &expanded).run()?;
    let info = find_entry(&expanded, "PackageInfo").context("The package has no PackageInfo")?;
    let info = std::fs::read_to_string(info)?;
    ensure!(
        info.contains(&format!("install-location=\"{MACOS_INSTALL_LOCATION}\"")),
        "The package does not install into {MACOS_INSTALL_LOCATION}"
    );
    find_entry(&expanded, BUNDLE_NAME).context("The package payload has no bundle")
}

/// Removes the installed bundle with the platform's own mechanism and checks it is gone.
///
/// # Errors
/// Fails when the uninstaller fails or the bundle is still there afterwards.
fn uninstall(scratch: &Path, bundle: &Path) -> Result<()> {
    match std::env::consts::OS {
        "linux" => {
            let script = scratch.join("extracted").join("uninstall.sh");
            cmd!("sh", script, "--prefix", scratch.join("prefix")).run()?;
        }
        "windows" => {
            let uninstaller = scratch.join("Plugins").join("unins000.exe");
            cmd!(
                uninstaller,
                "/VERYSILENT",
                "/SUPPRESSMSGBOXES",
                "/NORESTART"
            )
            .run()?;
            wait_until_removed(bundle)?;
            let plugins = scratch.join("Plugins");
            wait_until(
                &format!("{PLUGIN_PATH_VARIABLE} to drop {}", plugins.display()),
                || user_plugin_path().is_ok_and(|paths| !lists_directory(&paths, &plugins)),
            )?;
        }
        _ => return Ok(()),
    }
    ensure!(
        !bundle.exists(),
        "The uninstaller left {}",
        bundle.display()
    );
    Ok(())
}

/// Waits until `path` no longer exists.
///
/// # Errors
/// Fails when the path still exists after `UNINSTALL_TIMEOUT`.
fn wait_until_removed(path: &Path) -> Result<()> {
    wait_until(&format!("{} to be removed", path.display()), || {
        !path.exists()
    })
}

/// Polls `done` until it returns true, because the Windows uninstaller hands the work to a copy
/// of itself and returns before it has finished. `what` names the wait in the error.
///
/// # Errors
/// Fails when `done` is still false after `UNINSTALL_TIMEOUT`.
fn wait_until(what: &str, mut done: impl FnMut() -> bool) -> Result<()> {
    let started = Instant::now();
    while !done() {
        ensure!(
            started.elapsed() < UNINSTALL_TIMEOUT,
            "Waited {} s for {what}",
            UNINSTALL_TIMEOUT.as_secs()
        );
        std::thread::sleep(POLL_INTERVAL);
    }
    Ok(())
}

/// Finds the first file or folder called `name` below `root`.
fn find_entry(root: &Path, name: &str) -> Option<PathBuf> {
    for entry in std::fs::read_dir(root).ok()?.flatten() {
        let path = entry.path();
        if entry.file_name() == name {
            return Some(path);
        }
        if path.is_dir()
            && let Some(found) = find_entry(&path, name)
        {
            return Some(found);
        }
    }
    None
}

/// Returns the path of the plugin library inside `bundle`: the only file with the plugin
/// name below `Contents`, whatever the architecture folder is called.
///
/// # Errors
/// Fails when the library is missing.
fn plugin_binary(bundle: &Path) -> Result<PathBuf> {
    let contents = bundle.join("Contents");
    find_entry(&contents, PLUGIN_BINARY)
        .with_context(|| format!("No {PLUGIN_BINARY} below {}", contents.display()))
}

/// Verifies that the installed bundle holds a plausible plugin library and the icon.
///
/// # Errors
/// Fails when the library is missing or too small, or a file the bundle needs is absent.
fn check_bundle(bundle: &Path) -> Result<()> {
    ensure!(bundle.is_dir(), "{} was not installed", bundle.display());
    let binary = plugin_binary(bundle)?;
    let size = std::fs::metadata(&binary)?.len();
    ensure!(
        size >= MINIMUM_BINARY_BYTES,
        "{} is only {size} bytes",
        binary.display()
    );
    let icon = bundle.join("Contents").join("Resources").join(PLUGIN_ICON);
    ensure!(icon.is_file(), "The bundle has no {PLUGIN_ICON}");
    if std::env::consts::OS == "macos" {
        let plist = bundle.join("Contents").join("Info.plist");
        ensure!(plist.is_file(), "The bundle has no Info.plist");
    }
    Ok(())
}

/// Loads the installed library and calls `OfxGetNumberOfPlugins`, which is what a host does
/// first. This catches a library built for another platform or missing a dependency.
///
/// # Errors
/// Fails when the library does not load, lacks the entry point, or reports another count.
fn load_plugin(bundle: &Path) -> Result<()> {
    let binary = plugin_binary(bundle)?;
    // SAFETY: loading runs the library's initializers; this is the OpenDefocus plugin that
    // was just built by this workflow, and the entry point has the OpenFX signature.
    let count = unsafe {
        let library = libloading::Library::new(&binary)
            .with_context(|| format!("Loading {}", binary.display()))?;
        let entry: libloading::Symbol<unsafe extern "C" fn() -> c_int> = library
            .get(b"OfxGetNumberOfPlugins\0")
            .context("The library has no OfxGetNumberOfPlugins")?;
        entry()
    };
    ensure!(
        count == EXPECTED_PLUGIN_COUNT,
        "The library reports {count} plugins instead of {EXPECTED_PLUGIN_COUNT}"
    );
    Ok(())
}

/// Checks that the default Windows install is per user and added its folder to the user's
/// `OFX_PLUGIN_PATH`.
///
/// # Errors
/// Fails when the variable cannot be read or does not list the plugin folder.
fn check_user_install(installed: &InstalledPlugin) -> Result<()> {
    let plugins = installed.plugin_directory()?;
    let paths = user_plugin_path()?;
    ensure!(
        lists_directory(&paths, plugins),
        "{PLUGIN_PATH_VARIABLE} ({paths}) does not list {}",
        plugins.display()
    );
    Ok(())
}

/// Updates a per-user install the way the plugin's update button does: with the library loaded,
/// moves it aside and runs the setup silently, then checks the new bundle.
///
/// # Errors
/// Fails when the loaded library cannot be moved, the setup fails, or the new bundle is
/// incomplete.
fn update_over_loaded_library(setup: &Path, bundle: &Path) -> Result<()> {
    let binary = plugin_binary(bundle)?;
    let plugins = bundle.parent().context("The bundle has no parent folder")?;
    // SAFETY: as in `load_plugin`, this is the plugin library this workflow just built.
    let library = unsafe { libloading::Library::new(&binary) }
        .with_context(|| format!("Loading {}", binary.display()))?;
    let aside = binary.with_extension("ofx.old");
    std::fs::rename(&binary, &aside).context("Moving the loaded library aside")?;
    let mut args: Vec<String> = SILENT_UPDATE_ARGS
        .iter()
        .map(|&arg| arg.to_owned())
        .collect();
    args.push(format!("/DIR={}", plugins.display()));
    cmd(setup.as_os_str(), args).run()?;
    check_bundle(bundle)?;
    drop(library);
    std::fs::remove_file(&aside).context("Removing the library that was moved aside")?;
    Ok(())
}

/// Returns the user's `OFX_PLUGIN_PATH` from the registry, or an empty string when it is not set.
///
/// # Errors
/// Fails when `reg` cannot be started.
fn user_plugin_path() -> Result<String> {
    let output = cmd!(
        "reg",
        "query",
        USER_ENVIRONMENT_KEY,
        "/v",
        PLUGIN_PATH_VARIABLE
    )
    .stdout_capture()
    .stderr_null()
    .unchecked()
    .run()?;
    let text = String::from_utf8_lossy(&output.stdout);
    // A value line reads `OFX_PLUGIN_PATH    REG_EXPAND_SZ    <paths>`.
    let value = text.lines().find_map(|line| {
        let (_, value) = line
            .trim()
            .strip_prefix(PLUGIN_PATH_VARIABLE)?
            .trim_start()
            .split_once(char::is_whitespace)?;
        Some(value.trim().to_owned())
    });
    Ok(value.unwrap_or_default())
}

/// Returns whether the `;`-separated `paths` list `directory`. Compares the last two folder names
/// without case, because Windows may spell the temporary folder with its short 8.3 name.
fn lists_directory(paths: &str, directory: &Path) -> bool {
    let tail = |path: &Path| -> Vec<String> {
        path.iter()
            .rev()
            .take(2)
            .map(|part| part.to_string_lossy().to_lowercase())
            .collect()
    };
    let wanted = tail(directory);
    paths
        .split(';')
        .any(|entry| tail(Path::new(entry.trim())) == wanted)
}

/// Tests for the bundle checks.
#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a bundle with a library of `size` bytes and, optionally, the icon.
    fn bundle_with(root: &Path, size: usize, icon: bool) -> PathBuf {
        let bundle = root.join(BUNDLE_NAME);
        let binary_dir = bundle.join("Contents").join("Arch");
        std::fs::create_dir_all(&binary_dir).unwrap();
        std::fs::write(binary_dir.join(PLUGIN_BINARY), vec![0u8; size]).unwrap();
        let resources = bundle.join("Contents").join("Resources");
        std::fs::create_dir_all(&resources).unwrap();
        if icon {
            std::fs::write(resources.join(PLUGIN_ICON), b"png").unwrap();
        }
        bundle
    }

    /// Verifies that a complete bundle passes the check on Linux and Windows.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn test_complete_bundle_passes() {
        let root = tempfile::tempdir().unwrap();
        let bundle = bundle_with(root.path(), MINIMUM_BINARY_BYTES as usize, true);
        assert!(check_bundle(&bundle).is_ok());
    }

    /// Verifies that a tiny library and a missing icon are rejected.
    #[test]
    fn test_broken_bundles_are_rejected() {
        let root = tempfile::tempdir().unwrap();
        let tiny = bundle_with(&root.path().join("a"), 10, true);
        assert!(check_bundle(&tiny).is_err());
        let no_icon = bundle_with(&root.path().join("b"), MINIMUM_BINARY_BYTES as usize, false);
        assert!(check_bundle(&no_icon).is_err());
        assert!(check_bundle(&root.path().join("missing")).is_err());
    }

    /// Verifies that entries are found at any depth and a missing one is reported.
    #[test]
    fn test_find_entry_searches_nested_folders() {
        let root = tempfile::tempdir().unwrap();
        let deep = root.path().join("a").join("b");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("target.txt"), b"x").unwrap();
        assert_eq!(
            find_entry(root.path(), "target.txt"),
            Some(deep.join("target.txt"))
        );
        assert_eq!(find_entry(root.path(), "other.txt"), None);
    }

    /// Verifies that a folder is found among other entries, whatever its case.
    #[test]
    fn test_lists_directory_matches_the_folder() {
        let folder = Path::new("scratch").join("Plugins");
        let paths = format!(
            "other;{};more",
            Path::new("SCRATCH").join("plugins").display()
        );
        assert!(lists_directory(&paths, &folder));
        assert!(!lists_directory("other;more", &folder));
        assert!(!lists_directory("", &folder));
    }

    /// Verifies that waiting for a path that is already gone returns at once.
    #[test]
    fn test_wait_until_removed_returns_for_missing_path() {
        let root = tempfile::tempdir().unwrap();
        assert!(wait_until_removed(&root.path().join("gone")).is_ok());
    }
}
