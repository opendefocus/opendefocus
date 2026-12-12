//! Generates the downloads page from the OpenFX installers attached to the GitHub releases.
use crate::consts::REPOSITORY;
use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::util::crate_root;

/// Prefix of the installer archives attached to a release.
const INSTALLER_PREFIX: &str = "OpenDefocus-OFX-";

/// Installers per system column of the table (Linux, macOS, Windows), as file name suffix and
/// link text. The `.sha256` files next to the installers do not match any suffix.
const SYSTEMS: [&[(&str, &str)]; 3] = [
    &[
        ("-linux-x86_64.tar.gz", "x86_64"),
        ("-linux-aarch64.tar.gz", "aarch64"),
    ],
    &[
        ("-macos-arm64.pkg", "Apple silicon"),
        ("-macos-x86_64.pkg", "Intel"),
    ],
    &[("-windows-x86_64-setup.exe", "x86_64")],
];

/// Tag prefix of OpenDefocus releases; the other crates are released under their own prefix.
const RELEASE_TAG_PREFIX: &str = "v";

/// Number of releases requested per GitHub API page.
const RELEASES_PER_PAGE: u32 = 100;

/// Builds the HTTP client for the GitHub REST API. It sends the API version header and,
/// when `GITHUB_TOKEN` is set, a bearer token marked as sensitive. Fails when the token
/// is not a valid header value.
fn github_client() -> Result<reqwest::Client> {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::ACCEPT,
        reqwest::header::HeaderValue::from_static("application/vnd.github+json"),
    );
    headers.insert(
        "x-github-api-version",
        reqwest::header::HeaderValue::from_static("2022-11-28"),
    );
    if let Ok(token) = std::env::var("GITHUB_TOKEN") {
        let mut value = reqwest::header::HeaderValue::from_str(&format!("Bearer {token}"))?;
        value.set_sensitive(true);
        headers.insert(reqwest::header::AUTHORIZATION, value);
    }
    Ok(reqwest::Client::builder()
        .user_agent("OpenDefocus xtask")
        .default_headers(headers)
        .build()?)
}

/// Subset of a GitHub release response used by the downloads page.
#[derive(Debug, Deserialize)]
struct GithubRelease {
    /// Git tag of the release, such as `v0.2.0`.
    tag_name: String,
    /// Publication time; `None` for drafts.
    published_at: Option<DateTime<Utc>>,
    /// Files attached to the release.
    assets: Vec<GithubAsset>,
}

/// A file attached to a GitHub release.
#[derive(Debug, Deserialize)]
struct GithubAsset {
    /// File name of the asset.
    name: String,
    /// Public URL the asset can be downloaded from.
    browser_download_url: String,
}

/// An OpenDefocus release with its installers, ready to be rendered.
#[derive(Debug, PartialEq)]
struct Release {
    /// Plugin version without the `v` prefix.
    version: String,
    /// Publication date.
    date: DateTime<Utc>,
    /// Installer file name and download URL.
    installers: Vec<(String, String)>,
}

impl Release {
    /// Builds the release from its GitHub data. Returns `None` when it is not an OpenDefocus
    /// release (other tag prefix), is a draft, or has no OpenFX installer attached.
    fn from_github(release: GithubRelease) -> Option<Self> {
        let version = release.tag_name.strip_prefix(RELEASE_TAG_PREFIX)?;
        if !version.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let installers: Vec<(String, String)> = release
            .assets
            .into_iter()
            .filter(|asset| {
                asset.name.starts_with(INSTALLER_PREFIX)
                    && SYSTEMS
                        .iter()
                        .copied()
                        .flatten()
                        .any(|(suffix, _)| asset.name.ends_with(suffix))
            })
            .map(|asset| (asset.name, asset.browser_download_url))
            .collect();
        if installers.is_empty() {
            return None;
        }
        Some(Self {
            version: version.to_owned(),
            date: release.published_at?,
            installers,
        })
    }
}

/// Renders the downloads page as a Markdown table with one row per release.
fn releases_to_markdown(releases: &[Release]) -> String {
    let rows: String = releases.iter().map(table_row).collect();
    format!(
        "| Version | Date \
         | <i class=\"fa-brands fa-linux\"></i> Linux \
         | <i class=\"fa-brands fa-apple\"></i> macOS \
         | <i class=\"fa-brands fa-windows\"></i> Windows \
         | Changes |\n| - | - | - | - | - | - |\n{rows}"
    )
}

/// Renders one table row of the downloads page, ending in a newline.
fn table_row(release: &Release) -> String {
    let [linux, macos, windows] = SYSTEMS.map(|system| system_cell(release, system));
    format!(
        "| v{version} | {date} | {linux} | {macos} | {windows} | [Release notes](https://github.com/{REPOSITORY}/releases/tag/v{version}) |\n",
        version = release.version,
        date = release.date.format("%d-%m-%Y"),
    )
}

/// Renders the links to the installers of one entry of [`SYSTEMS`], or a dash when the release
/// has none.
fn system_cell(release: &Release, system: &[(&str, &str)]) -> String {
    let links: Vec<String> = system
        .iter()
        .filter_map(|(suffix, label)| {
            let (_, url) = release
                .installers
                .iter()
                .find(|(name, _)| name.ends_with(suffix))?;
            Some(format!("[{label}]({url})"))
        })
        .collect();
    if links.is_empty() {
        "–".to_owned()
    } else {
        links.join("<br>")
    }
}

/// Lists the published OpenDefocus releases that carry OpenFX installers, newest first.
/// Walks every page of results and fails on any API error.
async fn get_releases() -> Result<Vec<Release>> {
    let client = github_client()?;
    let mut releases = Vec::new();
    for page in 1.. {
        let github_releases: Vec<GithubRelease> = client
            .get(format!(
                "https://api.github.com/repos/{REPOSITORY}/releases?per_page={RELEASES_PER_PAGE}&page={page}"
            ))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if github_releases.is_empty() {
            break;
        }
        releases.extend(github_releases.into_iter().filter_map(Release::from_github));
    }
    Ok(releases)
}

/// Writes `docs/src/downloads.md` from the published releases.
pub(super) async fn create_downloads_table() -> Result<()> {
    log::info!("Creating downloads markdown...");
    let markdown = releases_to_markdown(&get_releases().await?);
    tokio::fs::write(
        crate_root().join("docs").join("src").join("downloads.md"),
        markdown,
    )
    .await?;
    log::info!("Downloads markdown written");
    Ok(())
}

/// Tests for the downloads page.
#[cfg(test)]
mod tests {
    use super::*;

    /// Parses a GitHub release response for a tag with the given asset names.
    fn github_release(tag: &str, assets: &[&str]) -> GithubRelease {
        serde_json::from_value(serde_json::json!({
            "tag_name": tag,
            "published_at": "2026-10-24T09:00:00Z",
            "assets": assets.iter().map(|name| serde_json::json!({
                "name": name,
                "browser_download_url": format!("https://example.test/{name}"),
            })).collect::<Vec<_>>(),
        }))
        .unwrap()
    }

    /// Verifies that installers land in the column of their system and that a system without
    /// an installer gets a dash.
    #[test]
    fn release_with_installers_is_rendered() {
        let release = Release::from_github(github_release(
            "v0.2.0",
            &[
                "OpenDefocus-OFX-0.2.0-linux-aarch64.tar.gz",
                "OpenDefocus-OFX-0.2.0-linux-x86_64.tar.gz",
                "OpenDefocus-OFX-0.2.0-linux-x86_64.tar.gz.sha256",
                "OpenDefocus-OFX-0.2.0-macos-x86_64.pkg",
                "OpenDefocus-OFX-0.2.0-macos-x86_64.pkg.sha256",
            ],
        ))
        .unwrap();
        assert_eq!(
            table_row(&release),
            "| v0.2.0 | 24-10-2026 \
             | [x86_64](https://example.test/OpenDefocus-OFX-0.2.0-linux-x86_64.tar.gz)\
             <br>[aarch64](https://example.test/OpenDefocus-OFX-0.2.0-linux-aarch64.tar.gz) \
             | [Intel](https://example.test/OpenDefocus-OFX-0.2.0-macos-x86_64.pkg) \
             | – \
             | [Release notes](https://github.com/opendefocus/opendefocus/releases/tag/v0.2.0) |\n"
        );
    }

    /// Verifies that releases of other crates and releases without installers are skipped.
    #[test]
    fn other_releases_are_skipped() {
        assert!(Release::from_github(github_release("bokeh-creator-v0.2.0", &[])).is_none());
        assert!(
            Release::from_github(github_release("v0.1.10", &["opendefocus-nuke-0.1.10.zip"]))
                .is_none()
        );
    }
}
