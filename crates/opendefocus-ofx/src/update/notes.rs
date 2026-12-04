//! What's new in a release: the change titles from the "What changed" part of its GitHub
//! release notes, for the update notice.

use std::io::Read;

/// GitHub API address of a release by tag; the tag `v<version>` is appended.
const RELEASE_API_URL: &str =
    "https://api.github.com/repos/opendefocus/opendefocus/releases/tags/v";
/// Largest release response read, in bytes. Release notes are a few kilobytes.
const MAX_RESPONSE_BYTES: u64 = 1 << 20;
/// Marker that opens the release notes collected from pull requests.
const NOTES_START: &str = "<!-- release-notes -->";
/// Marker that closes them; the changelog follows.
const NOTES_END: &str = "<!-- /release-notes -->";
/// Heading prefix of one change in the release notes.
const CHANGE_HEADING: &str = "#### ";
/// Most change titles shown, so the notice stays short.
pub(super) const MAX_CHANGES: usize = 8;

/// Fetches the release notes of `version` and returns their change titles, or an empty list on
/// any failure.
pub(super) fn fetch_whats_new(agent: &ureq::Agent, version: &str) -> Vec<String> {
    release_body(agent, version)
        .map(|body| whats_new(&body))
        .unwrap_or_default()
}

/// Returns the release notes body of `version`, or `None` on any network, HTTP or JSON failure.
fn release_body(agent: &ureq::Agent, version: &str) -> Option<String> {
    let mut response = agent
        .get(format!("{RELEASE_API_URL}{version}"))
        .header("Accept", "application/vnd.github+json")
        .call()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut text = String::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_RESPONSE_BYTES)
        .read_to_string(&mut text)
        .ok()?;
    let release: serde_json::Value = serde_json::from_str(&text).ok()?;
    release.get("body")?.as_str().map(str::to_owned)
}

/// Returns the change titles between the release notes markers of `body`, without their pull
/// request links, at most [`MAX_CHANGES`].
fn whats_new(body: &str) -> Vec<String> {
    let Some((_, notes)) = body.split_once(NOTES_START) else {
        return Vec::new();
    };
    let notes = notes
        .split_once(NOTES_END)
        .map_or(notes, |(notes, _)| notes);
    notes
        .lines()
        .filter_map(|line| line.trim().strip_prefix(CHANGE_HEADING))
        .map(|title| title.split_once(" ([#").map_or(title, |(title, _)| title))
        .map(|title| title.trim().to_owned())
        .filter(|title| !title.is_empty())
        .take(MAX_CHANGES)
        .collect()
}

/// Tests for reading change titles from release notes.
#[cfg(test)]
mod tests {
    use super::*;

    /// Release notes as `cargo xtask release-notes` writes them, followed by a changelog.
    const BODY: &str = "<!-- release-notes -->\n## What changed\n\n### New features\n\n\
        #### Add eclipsed bokeh ([#109](https://github.com/opendefocus/opendefocus/pull/109))\n\n\
        Text with a #### inside.\n\n### Fixes\n\n\
        #### Squeeze the bokeh by the pixel aspect again ([#130](https://github.com/x/y/pull/130))\n\n\
        ---\n<!-- /release-notes -->\n\n### Added\n\n#### Not a release note\n";

    /// Verifies that only the change headings inside the markers count, without their links.
    #[test]
    fn test_whats_new_reads_change_titles() {
        assert_eq!(
            whats_new(BODY),
            [
                "Add eclipsed bokeh",
                "Squeeze the bokeh by the pixel aspect again"
            ]
        );
    }

    /// Verifies that notes without markers give nothing and long notes are cut.
    #[test]
    fn test_whats_new_handles_missing_and_long_notes() {
        assert_eq!(
            whats_new("## Changelog\n#### Something\n"),
            Vec::<String>::new()
        );
        let long = format!("{NOTES_START}\n{}", "#### Change\n".repeat(MAX_CHANGES + 3));
        assert_eq!(whats_new(&long).len(), MAX_CHANGES);
    }
}
