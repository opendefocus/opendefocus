//! Opens a page in a headless Chromium browser with a software GPU and waits for what the page posts back.
use std::{
    io::{BufRead as _, BufReader, ErrorKind, Read as _, Write as _},
    net::{TcpListener, TcpStream},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, ensure};
use serde::de::DeserializeOwned;

/// Longest wait for the request on a connection. Browsers also open connections that they do not use.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);
/// Pause between two looks for a new connection.
const POLL: Duration = Duration::from_millis(20);

/// Opens `page` in `browser`, the executable of a Chromium browser, with an empty profile, and returns the JSON that the
/// page posts to `/`.
///
/// # Errors
/// Fails when the browser does not start or the page posts nothing readable before the `deadline`.
pub fn report_of_page<R: DeserializeOwned>(
    browser: &str,
    page: &str,
    deadline: Duration,
) -> Result<R> {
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
    let report = wait_for_report(&listener, page, deadline);
    process.kill()?;
    process.wait()?;
    report
}

/// Serves `page` on `listener` until the browser posts its report.
///
/// # Errors
/// Fails when no readable report arrives before the `deadline`.
fn wait_for_report<R: DeserializeOwned>(
    listener: &TcpListener,
    page: &str,
    deadline: Duration,
) -> Result<R> {
    listener.set_nonblocking(true)?;
    let start = Instant::now();
    while start.elapsed() < deadline {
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
    anyhow::bail!("The browser did not answer within {deadline:?}")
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
    use std::collections::BTreeMap;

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
        let report = wait_for_report::<Result<BTreeMap<String, Vec<String>>, String>>(
            &listener,
            "the page",
            Duration::from_secs(60),
        )
        .unwrap()
        .unwrap();
        assert_eq!(report["a.wgsl"], ["1:2: bad"]);
        assert!(browser.join().unwrap().ends_with("\r\n\r\nthe page"));
    }
}
