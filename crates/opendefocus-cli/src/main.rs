//! Entry point for the `opendefocus-cli` binary: parses arguments, installs the
//! interrupt handler, and hands the parsed arguments to the render pipeline.

/// GPU adaptive classification and CoC helpers, available with the `gpu` feature.
#[cfg(feature = "gpu")]
mod adaptive;
/// Command-line argument definitions.
mod args;
/// Reading and writing images, depth maps and reports.
mod image_files;
/// Fixed preview conversion of a float result for PNG output.
mod preview;
/// Frame rendering, including striped rendering with padded bands.
mod render;
/// Full CLI workflow: validation, rendering, and report generation.
mod run;
/// Settings file loading and quality overrides.
mod settings;

use anyhow::Result;
use args::Args;
use clap::Parser;
use opendefocus::abort;
use run::run;
use std::{io::IsTerminal, sync::OnceLock};

/// Version of a newer release, once the check found one.
static NEWER: OnceLock<String> = OnceLock::new();

/// Parses the command line, marks the render as aborted on Ctrl-C, and runs it. Prints a notice
/// when a newer release is out, if somebody is there to read it.
///
/// # Errors
///
/// Returns an error if the signal handler cannot be registered or the render fails.
#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    // Register synchronously before loading or rendering; polling a ctrl_c future
    // in a spawned task can leave a startup window with the default signal action.
    #[cfg(unix)]
    let mut interrupts = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
    #[cfg(windows)]
    let mut interrupts = tokio::signal::windows::ctrl_c()?;
    #[cfg(any(unix, windows))]
    tokio::spawn(async move {
        if interrupts.recv().await.is_some() {
            abort::set_aborted(true);
        }
    });
    if std::io::stderr().is_terminal() {
        opendefocus_update::start_daily("opendefocus-cli", |version| {
            // Only this call sets the value, so it cannot be set already.
            NEWER.set(version).ok();
        });
    }
    let result = run(args).await;
    if let Some(version) = NEWER.get() {
        eprintln!(
            "OpenDefocus {version} is available: {}",
            opendefocus_update::RELEASES_URL
        );
    }
    result
}
