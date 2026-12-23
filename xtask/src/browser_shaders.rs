//! Compiles the WGSL shaders with the compiler of a headless Chrome, which rejects some WGSL that naga accepts.
use std::{
    collections::BTreeMap,
    io::{BufRead as _, BufReader, ErrorKind, Read as _, Write as _},
    net::{TcpListener, TcpStream},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, ensure};

use crate::util::crate_root;

/// Longest time that the browser may take to start and compile every shader.
const DEADLINE: Duration = Duration::from_secs(60);
/// Longest wait for the request on a connection. Browsers also open connections that they do not use.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);
/// Pause between two looks for a new connection.
const POLL: Duration = Duration::from_millis(20);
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
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let profile = tempfile::tempdir()?;
    let mut process = Command::new(browser)
        .args(["--headless=new", "--no-first-run", "--enable-unsafe-webgpu"])
        // The last two are for a machine without a GPU: Linux offers WebGPU only with Vulkan, and newer browsers use
        // the software adapter only when asked.
        .args([
            "--use-webgpu-adapter=swiftshader",
            "--enable-features=Vulkan",
            "--enable-unsafe-swiftshader",
        ])
        .arg(format!("--user-data-dir={}", profile.path().display()))
        .arg(format!("http://{}/", listener.local_addr()?))
        .stdout(Stdio::null())
        .spawn()
        .with_context(|| format!("Could not start the browser {browser}"))?;
    let report = wait_for_report(&listener, &PAGE.replace("SOURCES", &json));
    process.kill()?;
    process.wait()?;
    let errors = report?.map_err(|error| anyhow::anyhow!("{browser} has no WebGPU: {error}"))?;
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

/// Serves `page` on `listener` until the browser posts its report.
///
/// # Errors
/// Fails when no readable report arrives before [`DEADLINE`].
fn wait_for_report(listener: &TcpListener, page: &str) -> Result<Report> {
    listener.set_nonblocking(true)?;
    let start = Instant::now();
    while start.elapsed() < DEADLINE {
        match listener.accept() {
            Ok((stream, _)) => match answer(stream, page) {
                Ok(Some(body)) => return Ok(serde_json::from_slice(&body)?),
                Ok(None) => {}
                Err(error) => log::debug!("Unused browser connection: {error}"),
            },
            Err(error) if error.kind() == ErrorKind::WouldBlock => std::thread::sleep(POLL),
            Err(error) => return Err(error.into()),
        }
    }
    anyhow::bail!("The browser did not answer within {DEADLINE:?}")
}

/// Answers one HTTP request with `page`. Returns the body if it is a POST.
///
/// # Errors
/// Fails when the connection closes or stays silent before a whole request arrived.
fn answer(mut stream: TcpStream, page: &str) -> Result<Option<Vec<u8>>> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(REQUEST_TIMEOUT))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request = String::new();
    reader.read_line(&mut request)?;
    ensure!(!request.is_empty(), "closed without a request");
    let mut length = 0;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse()?;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    )?;
    Ok(request.starts_with("POST ").then_some(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies that the page is served, an unused connection is skipped and the posted report comes back.
    #[test]
    fn test_report_is_received() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let browser = std::thread::spawn(move || {
            drop(TcpStream::connect(address).unwrap());
            let send = |request: &str| {
                let mut stream = TcpStream::connect(address).unwrap();
                stream.write_all(request.as_bytes()).unwrap();
                let mut answer = String::new();
                stream.read_to_string(&mut answer).unwrap();
                answer
            };
            let page = send("GET / HTTP/1.1\r\n\r\n");
            let body = r#"{"Ok":{"a.wgsl":["1:2: bad"]}}"#;
            send(&format!(
                "POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ));
            page
        });
        let report = wait_for_report(&listener, "the page").unwrap().unwrap();
        assert_eq!(report["a.wgsl"], ["1:2: bad"]);
        assert!(browser.join().unwrap().ends_with("\r\n\r\nthe page"));
    }
}
