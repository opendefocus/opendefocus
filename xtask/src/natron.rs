//! Integration check that renders the occlusion scene through the OFX bundle in
//! `NatronRenderer` and through the CLI, then compares the two images. On Linux and Windows the
//! plugin is first installed with the platform installer, so the installed bundle is rendered.
use crate::{
    compile::compile_cli,
    installer_test::InstalledPlugin,
    release::bundle_ofx,
    util::{crate_root, target_directory, validation_lock},
};
use anyhow::{Context, Result, bail, ensure};
use duct::cmd;
use std::{
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

/// Longest time a `NatronRenderer` run may take before it is killed.
const TIMEOUT: Duration = Duration::from_secs(300);
/// Plugin and CLI renders of the same scene on the same machine must match this closely.
const TOLERANCE: &str = "1e-6";
/// Windows exit code (`STATUS_ACCESS_VIOLATION`) of a `NatronRenderer` that crashed.
#[cfg(windows)]
const WINDOWS_ACCESS_VIOLATION: u32 = 0xC000_0005;
/// Line `render_occlusion.py` prints once the render has finished and the image is written.
#[cfg(windows)]
const SCRIPT_DONE_MARKER: &str = "DONE";
/// Occlusion scene settings, matching `test/natron/render_occlusion.py`.
const SETTINGS: &str = r#"{"defocus":{"use_direct_math":true,"camera_max_size":24.0,"circle_of_confusion":{"max_size":24.0}}}"#;

/// Depth of the layer in front, matching `test/natron/render_occlusion.py`.
const FRONT_DEPTH: &str = "8";

/// Natron.app locations checked before PATH; only macOS installs use app bundles.
fn natron_app_candidates(home: Option<&Path>) -> Vec<PathBuf> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    let mut candidates: Vec<PathBuf> = home
        .map(|home| home.join("Applications/Natron.app/Contents/MacOS/NatronRenderer"))
        .into_iter()
        .collect();
    candidates.push("/Applications/Natron.app/Contents/MacOS/NatronRenderer".into());
    candidates
}

/// Find `NatronRenderer`: `NATRON_RENDERER`, then the app candidates, then PATH.
fn locate_natron_renderer(
    env_value: Option<OsString>,
    app_candidates: Vec<PathBuf>,
    path_value: Option<&OsStr>,
) -> Result<PathBuf> {
    if let Some(value) = env_value {
        let path = PathBuf::from(value);
        ensure!(
            path.is_file(),
            "NATRON_RENDERER points to {}, which is not a file",
            path.display()
        );
        return Ok(path);
    }
    let name = format!("NatronRenderer{}", std::env::consts::EXE_SUFFIX);
    let path_candidates = path_value
        .map(std::env::split_paths)
        .into_iter()
        .flatten()
        .map(|dir| dir.join(&name));
    app_candidates
        .into_iter()
        .chain(path_candidates)
        .find(|path| path.is_file())
        .context("NatronRenderer not found: set NATRON_RENDERER to its path or install Natron")
}

/// Wait for the child, killing it when the timeout expires.
fn wait_with_timeout(mut child: std::process::Child, timeout: Duration) -> Result<ExitStatus> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if start.elapsed() >= timeout {
            child.kill()?;
            child.wait()?;
            bail!("Timed out after {} s and was killed", timeout.as_secs());
        }
        thread::sleep(Duration::from_millis(200));
    }
}

/// Render the occlusion scene through the OFX bundle in `NatronRenderer` and through the CLI,
/// then compare the two with idiff at TOLERANCE.
pub fn test_natron() -> Result<()> {
    let _lock = validation_lock()?;
    let home = std::env::var_os("HOME");
    let renderer = locate_natron_renderer(
        std::env::var_os("NATRON_RENDERER"),
        natron_app_candidates(home.as_deref().map(Path::new)),
        std::env::var_os("PATH").as_deref(),
    )?;
    println!("NatronRenderer: {}", renderer.display());
    let installed = if installs_from_installer() {
        Some(InstalledPlugin::install()?)
    } else {
        None
    };
    let plugin_path = match &installed {
        Some(installed) => installed.plugin_directory()?.to_path_buf(),
        None => bundle_ofx()?
            .parent()
            .context("OFX bundle has no parent folder")?
            .to_path_buf(),
    };

    let out = target_directory().join("natron-test");
    fs::create_dir_all(&out)?;
    let plugin_exr = out.join("plugin.exr");
    let project_exr = out.join("project.exr");
    let layered_exr = out.join("layered.exr");
    let log = out.join("natron.log");
    remove_file_if_present(&plugin_exr)?;
    remove_file_if_present(&project_exr)?;
    remove_file_if_present(&layered_exr)?;

    let log_file = fs::File::create(&log)?;
    let child = Command::new(&renderer)
        .arg("-t")
        .arg(crate_root().join("test/natron/render_occlusion.py"))
        .env("OFX_PLUGIN_PATH", &plugin_path)
        .env("OPENDEFOCUS_REPO", crate_root())
        .env("OPENDEFOCUS_NATRON_OUT", &plugin_exr)
        .env("OPENDEFOCUS_NATRON_PROJECT", out.join("v0.4.0.ntp"))
        .env("OPENDEFOCUS_NATRON_PROJECT_OUT", &project_exr)
        .env("OPENDEFOCUS_NATRON_LAYERED_OUT", &layered_exr)
        .stdin(Stdio::null())
        .stdout(log_file.try_clone()?)
        .stderr(log_file)
        .spawn()
        .with_context(|| format!("Starting {}", renderer.display()))?;
    let status = wait_with_timeout(child, TIMEOUT)?;
    ensure!(
        status.success() || crashed_after_render(status, &log),
        "NatronRenderer exited with {status}; see {}",
        log.display()
    );
    for image in [&plugin_exr, &project_exr, &layered_exr] {
        ensure!(
            image.is_file(),
            "NatronRenderer did not write {}; see {}",
            image.display(),
            log.display()
        );
    }

    compare_with_cli(&renderer, &out, &[&plugin_exr, &project_exr], &layered_exr)?;
    if let Some(installed) = installed {
        installed.uninstall()?;
    }
    println!("PASS: OFX plugin and CLI renders agree within {TOLERANCE}");
    Ok(())
}

/// Renders the scenes of `render_occlusion.py` with the CLI into the folder `out`, and compares them with the renders
/// in Natron: `single` those of OpenDefocus and `layered` that of `OpenDefocusLayered`.
///
/// # Errors
/// Returns an error when the CLI does not build or render, or when a pair of images differs.
fn compare_with_cli(renderer: &Path, out: &Path, single: &[&Path], layered: &Path) -> Result<()> {
    compile_cli()?;
    let settings = out.join("settings.json");
    fs::write(&settings, SETTINGS)?;
    let cli = target_directory()
        .join("release")
        .join(format!("opendefocus-cli{}", std::env::consts::EXE_SUFFIX));
    let scenes = crate_root().join("test/images/scenes");
    let idiff = locate_idiff(renderer);
    let front = scenes.join("alpha_edges/color.exr");
    let layers = [
        OsStr::new("--layer"),
        front.as_os_str(),
        OsStr::new("--layer-depth"),
        OsStr::new(FRONT_DEPTH),
    ];
    let renders: [(&str, &[&OsStr], &[&Path]); 2] = [
        ("cli.exr", &[], single),
        ("cli-layered.exr", &layers, &[layered]),
    ];
    for (name, layers, images) in renders {
        let reference = out.join(name);
        let status = Command::new(&cli)
            .arg(scenes.join("occlusion/color.exr"))
            .arg("--output")
            .arg(&reference)
            .arg("--depth")
            .arg(scenes.join("occlusion/coc.exr"))
            .args(["--quality", "unified", "--settings"])
            .arg(&settings)
            .args(layers)
            .status()?;
        ensure!(status.success(), "The CLI render failed with {status}");
        for image in images {
            compare(&idiff, image, &reference)?;
        }
    }
    Ok(())
}

/// Compares the plugin render `image` with the CLI render `cli` through `idiff`.
///
/// # Errors
/// Returns an error when `idiff` cannot run or the images differ by more than [`TOLERANCE`].
fn compare(idiff: &OsStr, image: &Path, cli: &Path) -> Result<()> {
    let compared = cmd!(idiff, "-fail", TOLERANCE, "-warn", TOLERANCE, image, cli)
        .stderr_to_stdout()
        .unchecked()
        .run()
        .with_context(|| format!("Running {}", Path::new(idiff).display()))?;
    print!("{}", String::from_utf8_lossy(&compared.stdout));
    ensure!(
        compared.status.success(),
        "{} and the CLI render differ by more than {TOLERANCE} (idiff exit {})",
        image.display(),
        compared.status
    );
    Ok(())
}

/// Whether `NatronRenderer` crashed only while shutting down: on Windows it exits with an access
/// violation after the script printed `SCRIPT_DONE_MARKER`. This is a bug of Natron 2.5.0, which
/// does so after any render, also without this plugin installed (issue 57). The render is still
/// compared with the CLI, so a bad image fails the test; the crash is reported as a warning.
#[cfg(windows)]
fn crashed_after_render(status: ExitStatus, log: &Path) -> bool {
    let crashed = status.code().map(|code| code as u32) == Some(WINDOWS_ACCESS_VIOLATION);
    let finished = fs::read_to_string(log)
        .map(|text| text.lines().any(|line| line.trim() == SCRIPT_DONE_MARKER))
        .unwrap_or(false);
    if crashed && finished {
        println!("WARNING: NatronRenderer crashed while shutting down, after the render finished");
    }
    crashed && finished
}

/// Only Windows is known to crash `NatronRenderer` at shutdown; elsewhere any failure counts.
#[cfg(not(windows))]
fn crashed_after_render(_status: ExitStatus, _log: &Path) -> bool {
    false
}

/// Whether the plugin under test is installed with the platform installer first. macOS
/// packages are only expanded, never installed, so there the build output is used directly.
fn installs_from_installer() -> bool {
    !cfg!(target_os = "macos")
}

/// Returns the `idiff` that ships next to `renderer`, or plain `idiff` so the `PATH` lookup
/// finds an `OpenImageIO` install when the Natron package does not include the tool. The
/// result is an `OsString` because duct searches `PATH` for a bare name only when it is not a
/// `Path`.
fn locate_idiff(renderer: &Path) -> OsString {
    let name = format!("idiff{}", std::env::consts::EXE_SUFFIX);
    let bundled = renderer.with_file_name(&name);
    if bundled.is_file() {
        bundled.into_os_string()
    } else {
        OsString::from(name)
    }
}

/// Removes the file at `path`; a file that does not exist is not an error.
fn remove_file_if_present(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// Tests for the `NatronRenderer` lookup and the render timeout.
#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies that a child process that outlives the timeout is killed and reported as an
    /// error.
    #[cfg(unix)]
    #[test]
    fn test_hung_renderer_is_killed_at_timeout() -> Result<()> {
        let child = Command::new("sleep").arg("30").spawn()?;
        let started = Instant::now();
        assert!(wait_with_timeout(child, Duration::from_millis(300)).is_err());
        assert!(started.elapsed() < Duration::from_secs(20));
        Ok(())
    }

    /// Verifies removing a missing file succeeds and an existing file is deleted.
    #[test]
    fn test_remove_file_if_present() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("out.exr");
        remove_file_if_present(&file)?;
        fs::write(&file, "")?;
        remove_file_if_present(&file)?;
        assert!(!file.exists());
        Ok(())
    }

    /// Verifies `idiff` is taken from beside the renderer when present and from `PATH`
    /// otherwise.
    #[test]
    fn test_idiff_lookup_prefers_the_bundled_tool() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let renderer = dir.path().join("NatronRenderer");
        let name = format!("idiff{}", std::env::consts::EXE_SUFFIX);
        assert_eq!(locate_idiff(&renderer), OsString::from(&name));
        fs::write(dir.path().join(&name), "")?;
        assert_eq!(
            locate_idiff(&renderer),
            dir.path().join(&name).into_os_string()
        );
        Ok(())
    }

    /// Verifies the lookup order: `NATRON_RENDERER`, then the app bundle, then `PATH`. A
    /// `NATRON_RENDERER` path that does not exist must not fall back to the other sources.
    #[test]
    fn test_natron_renderer_lookup_order() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let touch = |path: PathBuf| -> Result<PathBuf> {
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(&path, "")?;
            Ok(path)
        };
        let app_binary = touch(dir.path().join("app/NatronRenderer"))?;
        let path_binary = touch(dir.path().join(format!(
            "bin/NatronRenderer{}",
            std::env::consts::EXE_SUFFIX
        )))?;
        let env_binary = touch(dir.path().join("env/NatronRenderer"))?;
        let path_value = std::env::join_paths([dir.path().join("bin")])?;
        let apps = vec![dir.path().join("app/NatronRenderer")];
        let missing = dir.path().join("missing");

        assert!(
            locate_natron_renderer(Some(missing.into_os_string()), apps.clone(), None).is_err(),
            "a missing NATRON_RENDERER must not fall back"
        );
        assert_eq!(
            locate_natron_renderer(
                Some(env_binary.clone().into_os_string()),
                apps.clone(),
                Some(&path_value)
            )?,
            env_binary
        );
        assert_eq!(
            locate_natron_renderer(None, apps, Some(&path_value))?,
            app_binary
        );
        assert_eq!(
            locate_natron_renderer(None, vec![], Some(&path_value))?,
            path_binary
        );
        assert!(locate_natron_renderer(None, vec![], None).is_err());
        Ok(())
    }
}
