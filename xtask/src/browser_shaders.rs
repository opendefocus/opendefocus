//! Compiles the WGSL shaders with the compiler of a headless Chrome, which rejects some WGSL that naga accepts.
use std::{collections::BTreeMap, time::Duration};

use anyhow::{Result, ensure};

use crate::{browser::report_of_page, util::crate_root};

/// Longest time that the browser may take to start and compile every shader.
const DEADLINE: Duration = Duration::from_secs(60);
/// Page that compiles `SOURCES` and posts the errors of each shader, or why it could not compile, as a `Report`.
const PAGE: &str = r"<!doctype html><script type=module>
const report = async () => {
  const adapter = await navigator.gpu.requestAdapter();
  const device = await adapter.requestDevice();
  const errors = {};
  for (const [name, code] of Object.entries(SOURCES)) {
    const { messages } = await device.createShaderModule({ code }).getCompilationInfo();
    errors[name] = messages.filter(({ type }) => type === 'error')
      .map(({ lineNum, linePos, message }) => `${lineNum}:${linePos}: ${message}`);
  }
  return { Ok: errors };
};
const body = JSON.stringify(await report().catch(error => ({ Err: String(error) })));
await fetch('/', { method: 'POST', body });
</script>";

/// Compile errors per shader file, or why the browser could not compile at all.
type Report = Result<BTreeMap<String, Vec<String>>, String>;

/// Compiles every WGSL shader in `browser`, the executable of a Chromium browser, on its software GPU and with an empty
/// profile.
///
/// # Errors
/// Fails when the browser does not start, does not answer in time or rejects a shader.
pub fn validate_shaders_in_browser(browser: &str) -> Result<()> {
    let mut sources = BTreeMap::new();
    for entry in std::fs::read_dir(crate_root().join("crates/opendefocus/src/kernel/shaders"))? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "wgsl")
        {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            sources.insert(name.into_owned(), std::fs::read_to_string(&path)?);
        }
    }
    ensure!(!sources.is_empty(), "No WGSL shaders found");
    // JSON preserves every byte; escape '<' so a shader cannot close the script tag.
    let json = serde_json::to_string(&sources)?.replace('<', "\\u003c");
    let errors: Report = report_of_page(browser, &PAGE.replace("SOURCES", &json), DEADLINE)?;
    let errors = errors.map_err(|error| anyhow::anyhow!("{browser} has no WebGPU: {error}"))?;
    ensure!(
        errors.keys().eq(sources.keys()),
        "{browser} did not compile every shader"
    );
    let rejected: Vec<_> = errors
        .iter()
        .flat_map(|(name, errors)| errors.iter().map(move |error| format!("{name}:{error}")))
        .collect();
    ensure!(
        rejected.is_empty(),
        "{browser} rejects:\n{}",
        rejected.join("\n")
    );
    log::info!("{browser} compiles all {} GPU shaders", errors.len());
    Ok(())
}
