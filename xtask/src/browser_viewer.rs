//! Opens the built web viewer in a headless Chrome and checks that it renders.
use std::time::Duration;

use anyhow::{Context as _, Result};

use crate::{browser::report_of_page, util::target_directory};

/// Longest time that the browser may take to start and render the scene on its software GPU.
const DEADLINE: Duration = Duration::from_secs(240);
/// Script that asks the viewer for its smallest scene and posts how the render ended, which the viewer notes as
/// `data-render`, or why the page failed.
const REPORTER: &str = r"<script>
document.documentElement.dataset.sample = 'HDR emitters';
const post = report => fetch('/', { method: 'POST', body: JSON.stringify(report) });
addEventListener('error', ({ message }) => post({ Err: message }));
addEventListener('unhandledrejection', ({ reason }) => post({ Err: String(reason) }));
const look = setInterval(() => {
  const { render } = document.documentElement.dataset;
  const status = document.getElementById('status').textContent;
  if (render === undefined && !status.startsWith('Unable')) return;
  clearInterval(look);
  post(render === 'complete' ? { Ok: null } : { Err: render ?? status });
}, 100);
</script>";

/// Renders a small scene in the viewer that `cargo xtask --compile --web` built in `browser`, the executable of a
/// Chromium browser.
///
/// # Errors
/// Fails when the viewer is not built, the browser does not start, or the viewer reports an error or nothing in time.
pub fn render_viewer_in_browser(browser: &str) -> Result<()> {
    let viewer = target_directory().join("web/opendefocus-evaluation.html");
    let page = std::fs::read_to_string(&viewer).with_context(|| {
        format!(
            "Build the viewer with `cargo xtask --compile --web` first: {}",
            viewer.display()
        )
    })?;
    let report: Result<(), String> =
        report_of_page(browser, &format!("{page}{REPORTER}"), DEADLINE)?;
    report.map_err(|error| anyhow::anyhow!("The web viewer does not render: {error}"))?;
    log::info!("The web viewer renders in {browser}");
    Ok(())
}
