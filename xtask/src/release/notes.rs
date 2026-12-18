//! Collects the "Release notes" sections of the pull requests merged since the previous release
//! and puts them, grouped by kind and followed by the release's new contributors, above the generated
//! changelog of a release body.
use crate::util::crate_root;
use anyhow::{Context, Result};
use duct::cmd;
use serde::Deserialize;
use std::{fs, path::PathBuf};

/// Repository whose pull requests are read.
const DEFAULT_REPOSITORY: &str = "opendefocus/opendefocus";
/// Heading of the section in a pull request description that holds its release notes.
const SECTION_HEADING: &str = "## release notes";
/// Markers around the generated notes, so a later run replaces them instead of adding a copy.
const START_MARKER: &str = "<!-- release-notes -->";
/// Closing marker, see [`START_MARKER`].
const END_MARKER: &str = "<!-- /release-notes -->";
/// Headings of the groups, in the order they appear, and the commit types that belong to each.
/// Types not listed go to the last group.
const GROUPS: [(&str, &[&str]); 4] = [
    ("New features", &["feat"]),
    ("Performance", &["perf"]),
    ("Fixes", &["fix"]),
    ("Other changes", &[]),
];
/// Heading of the list of authors whose first merged pull request is in the release.
const NEW_CONTRIBUTORS_HEADING: &str = "New contributors";
/// Most merged pull requests read per author to find their first; far above any author's count.
const MERGED_LIMIT: &str = "1000";

/// Arguments of `cargo xtask release-notes`.
#[derive(clap::Args, Debug)]
pub struct Args {
    /// Tag or commit of the previous release; pull requests merged after it are included.
    #[arg(long)]
    from: String,
    /// Last commit to include.
    #[arg(long, default_value = "HEAD")]
    to: String,
    /// Release body that receives the notes above its text; edited in place.
    #[arg(long)]
    body: PathBuf,
    /// GitHub repository, as `owner/name`.
    #[arg(long, default_value = DEFAULT_REPOSITORY)]
    repository: String,
}

/// The fields of a pull request that the notes are built from.
#[derive(Deserialize, Debug)]
struct PullRequest {
    /// Number of the pull request.
    number: u64,
    /// Title, a Conventional Commit subject.
    title: String,
    /// Description in Markdown.
    body: String,
    /// Account that opened the pull request.
    author: Author,
}

/// The account that opened a pull request.
#[derive(Deserialize, Debug)]
struct Author {
    /// GitHub login, without `@`.
    login: String,
    /// Whether the account is a bot or app, which is never listed as a contributor.
    is_bot: bool,
}

/// A merged pull request of one author, read to find their first.
#[derive(Deserialize, Debug)]
struct Merged {
    /// Number of the pull request.
    number: u64,
    /// Merge time in ISO 8601, which sorts chronologically as text.
    #[serde(rename = "mergedAt")]
    merged_at: String,
}

/// An author whose first merged pull request is in the release.
#[derive(Debug, PartialEq, Eq)]
struct NewContributor {
    /// GitHub login, without `@`.
    login: String,
    /// Their first merged pull request.
    number: u64,
}

/// Writes the release notes of the pull requests merged in `from..to` into the body file.
///
/// # Errors
/// Fails when Git or the GitHub CLI fails, or when the body file cannot be read or written.
pub fn run(args: &Args) -> Result<()> {
    let subjects = cmd!(
        "git",
        "log",
        "--first-parent",
        "--format=%s",
        format!("{}..{}", args.from, args.to)
    )
    .dir(crate_root())
    .read()
    .context("Listing the merged commits")?;
    let mut pull_requests = Vec::new();
    for number in subjects.lines().filter_map(pull_request_number) {
        let json = cmd!(
            "gh",
            "pr",
            "view",
            number.to_string(),
            "--repo",
            &args.repository,
            "--json",
            "number,title,body,author"
        )
        .read()
        .with_context(|| format!("Reading pull request #{number}"))?;
        pull_requests.push(serde_json::from_str::<PullRequest>(&json)?);
    }
    pull_requests.reverse(); // git log lists the newest first
    let body = fs::read_to_string(&args.body)
        .with_context(|| format!("Reading {}", args.body.display()))?;
    let newcomers = new_contributors(&pull_requests, |login| {
        first_merged(login, &args.repository)
    })?;
    let notes = render(&pull_requests, &newcomers, &args.repository);
    fs::write(&args.body, splice(&body, &notes))
        .with_context(|| format!("Writing {}", args.body.display()))?;
    println!(
        "Release notes from {} of {} pull requests",
        pull_requests
            .iter()
            .filter(|pull| section(&pull.body).is_some())
            .count(),
        pull_requests.len()
    );
    Ok(())
}

/// Returns the number of the first merged pull request of `login` in `repository`, or `None` when
/// the author has none.
///
/// # Errors
/// Fails when the GitHub CLI fails or returns unexpected JSON.
fn first_merged(login: &str, repository: &str) -> Result<Option<u64>> {
    let json = cmd!(
        "gh",
        "pr",
        "list",
        "--repo",
        repository,
        "--author",
        login,
        "--state",
        "merged",
        "--limit",
        MERGED_LIMIT,
        "--json",
        "number,mergedAt"
    )
    .read()
    .with_context(|| format!("Listing the merged pull requests of {login}"))?;
    let merged: Vec<Merged> = serde_json::from_str(&json)?;
    Ok(merged
        .into_iter()
        .min_by(|a, b| a.merged_at.cmp(&b.merged_at))
        .map(|pull| pull.number))
}

/// Returns the authors of `pull_requests` whose first merged pull request, as `first_merged`
/// reports it, is one of them, in order of that pull request. Bots are skipped.
///
/// # Errors
/// Fails when `first_merged` fails.
fn new_contributors(
    pull_requests: &[PullRequest],
    mut first_merged: impl FnMut(&str) -> Result<Option<u64>>,
) -> Result<Vec<NewContributor>> {
    let mut newcomers = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for pull in pull_requests {
        let login = &pull.author.login;
        if pull.author.is_bot || !seen.insert(login.as_str()) {
            continue;
        }
        if let Some(number) = first_merged(login)?
            && pull_requests.iter().any(|other| other.number == number)
        {
            newcomers.push(NewContributor {
                login: login.clone(),
                number,
            });
        }
    }
    newcomers.sort_by_key(|newcomer| newcomer.number);
    Ok(newcomers)
}

/// Returns the pull request number of a squash-merged commit subject, which GitHub ends with
/// `(#<number>)`.
fn pull_request_number(subject: &str) -> Option<u64> {
    let digits = subject.trim_end().strip_suffix(')')?.rsplit_once("(#")?.1;
    digits.parse().ok()
}

/// Removes HTML comments, the template's writing hints.
fn strip_comments(text: &str) -> String {
    let mut rest = text;
    let mut kept = String::new();
    while let Some(start) = rest.find("<!--") {
        kept.push_str(&rest[..start]);
        rest = rest[start..]
            .find("-->")
            .map_or("", |end| &rest[start + end + 3..]);
    }
    kept.push_str(rest);
    kept
}

/// Returns the text of the "Release notes" section of a pull request description, or `None`
/// when it is missing, empty or "None".
fn section(body: &str) -> Option<String> {
    let body = strip_comments(&body.replace("\r\n", "\n"));
    let mut lines = body.lines();
    lines.find(|line| line.trim().eq_ignore_ascii_case(SECTION_HEADING))?;
    let text = lines
        .take_while(|line| !line.starts_with("# ") && !line.starts_with("## "))
        .collect::<Vec<_>>()
        .join("\n");
    let text = text.trim();
    let none = text.trim_end_matches('.').eq_ignore_ascii_case("none");
    (!text.is_empty() && !none).then(|| text.to_owned())
}

/// Splits a Conventional Commit title into its type and its description, with the first letter
/// of the description capitalised. Titles without a type have an empty one.
fn split_title(title: &str) -> (&str, String) {
    let (kind, description) = match title.split_once(": ") {
        Some((prefix, description)) if !prefix.contains(' ') => {
            let kind = prefix.split('(').next().unwrap_or(prefix);
            (kind.trim_end_matches('!'), description)
        }
        _ => ("", title),
    };
    let mut characters = description.chars();
    let capitalised = characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    });
    (kind, capitalised)
}

/// Formats the notes of the pull requests that have them, grouped by kind, then the new
/// contributors, followed by a rule that separates them from the changelog, between the markers.
/// Returns an empty string when there is neither.
fn render(pull_requests: &[PullRequest], newcomers: &[NewContributor], repository: &str) -> String {
    let mut groups: Vec<String> = vec![String::new(); GROUPS.len()];
    for pull in pull_requests {
        let Some(notes) = section(&pull.body) else {
            continue;
        };
        let (kind, description) = split_title(&pull.title);
        let group = GROUPS
            .iter()
            .position(|(_, kinds)| kinds.contains(&kind))
            .unwrap_or(GROUPS.len() - 1);
        let number = pull.number;
        let entry = format!(
            "#### {description} ([#{number}](https://github.com/{repository}/pull/{number}))\n\n{notes}\n\n"
        );
        groups[group].push_str(&entry);
    }
    if groups.iter().all(String::is_empty) && newcomers.is_empty() {
        return String::new();
    }
    let mut text = format!("{START_MARKER}\n## What changed\n\n");
    for ((heading, _), entries) in GROUPS.iter().zip(&groups) {
        if !entries.is_empty() {
            let group = format!("### {heading}\n\n{entries}");
            text.push_str(&group);
        }
    }
    if !newcomers.is_empty() {
        let list = newcomers
            .iter()
            .map(|NewContributor { login, number }| {
                format!(
                    "- @{login} made their first contribution in [#{number}](https://github.com/{repository}/pull/{number})\n"
                )
            })
            .collect::<Vec<_>>()
            .concat();
        let section = format!("### {NEW_CONTRIBUTORS_HEADING}\n\n{list}\n");
        text.push_str(&section);
    }
    text.push_str("---\n");
    text.push_str(END_MARKER);
    text.push_str("\n\n");
    text
}

/// Puts `notes` above `body`, replacing notes that an earlier run put there.
fn splice(body: &str, notes: &str) -> String {
    let body = match (body.find(START_MARKER), body.find(END_MARKER)) {
        (Some(start), Some(end)) if start < end => {
            format!("{}{}", &body[..start], &body[end + END_MARKER.len()..])
        }
        _ => body.to_owned(),
    };
    format!("{notes}{}", body.trim_start())
}

/// Tests for extracting, grouping and splicing the notes.
#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a pull request by a maintainer.
    fn pull(number: u64, title: &str, body: &str) -> PullRequest {
        by(number, title, body, "maintainer", false)
    }

    /// Builds a pull request by `login`.
    fn by(number: u64, title: &str, body: &str, login: &str, is_bot: bool) -> PullRequest {
        PullRequest {
            number,
            title: title.into(),
            body: body.into(),
            author: Author {
                login: login.into(),
                is_bot,
            },
        }
    }

    /// Verifies that the number is read from squash-merge subjects only.
    #[test]
    fn test_pull_request_number_from_subject() {
        assert_eq!(pull_request_number("feat: add x (#109)"), Some(109));
        assert_eq!(pull_request_number("chore: release v0.2.3"), None);
        assert_eq!(pull_request_number("fix: (#abc)"), None);
    }

    /// Verifies that the section ends at the next heading, loses the template hint, and that
    /// "None" and a missing section give nothing.
    #[test]
    fn test_section_extracts_text_until_next_heading() {
        let body = "Closes #1\r\n\r\n## Release notes\r\n\r\n<!-- hint\r\nmore -->\r\nFaster **discs**.\r\n\r\n### Detail\r\nMore.\r\n## Verification\r\n- [x] ok\r\n";
        assert_eq!(
            section(body).as_deref(),
            Some("Faster **discs**.\n\n### Detail\nMore.")
        );
        assert_eq!(section("## Release notes\n<!-- hint -->\nNone.\n"), None);
        assert_eq!(section("## Release notes\n\n## Changes\n"), None);
        assert_eq!(section("## Changes\nx\n"), None);
    }

    /// Verifies the type and the capitalised description of titles with and without a scope.
    #[test]
    fn test_split_title() {
        assert_eq!(
            split_title("feat(non-uniform): add eclipsed bokeh"),
            ("feat", "Add eclipsed bokeh".to_owned())
        );
        assert_eq!(split_title("fix!: x"), ("fix", "X".to_owned()));
        assert_eq!(
            split_title("Update the docs: part 2"),
            ("", "Update the docs: part 2".to_owned())
        );
    }

    /// Verifies the group order, the links and that pull requests without notes are left out.
    #[test]
    fn test_render_groups_by_kind() {
        let pulls = [
            pull(1, "perf: faster discs", "## Release notes\nTwice as fast."),
            pull(2, "ci: bump", "## Release notes\nNone"),
            pull(3, "feat: add x", "## Release notes\nNew X."),
            pull(4, "docs: y", "## Release notes\nBetter docs."),
        ];
        let text = render(&pulls, &[], "o/r");
        let features = text.find("### New features").unwrap();
        let performance = text.find("### Performance").unwrap();
        let other = text.find("### Other changes").unwrap();
        assert!(features < performance && performance < other);
        assert!(
            text.contains(
                "#### Faster discs ([#1](https://github.com/o/r/pull/1))\n\nTwice as fast."
            )
        );
        assert!(!text.contains("#2") && !text.contains("### Fixes"));
        assert!(
            text.starts_with(START_MARKER) && text.ends_with(&format!("---\n{END_MARKER}\n\n"))
        );
        assert_eq!(render(&pulls[1..2], &[], "o/r"), "");
    }

    /// Verifies that the notes go above the changelog and that a second run replaces them.
    #[test]
    fn test_splice_replaces_earlier_notes() {
        let notes = render(&[pull(1, "feat: x", "## Release notes\nNew.")], &[], "o/r");
        let once = splice("## [0.3.0]\n- feat: x\n", &notes);
        assert!(once.starts_with(START_MARKER));
        assert!(once.ends_with(&format!("{END_MARKER}\n\n## [0.3.0]\n- feat: x\n")));
        assert_eq!(splice(&once, &notes), once);
        assert_eq!(splice(&once, ""), "## [0.3.0]\n- feat: x\n");
        assert_eq!(strip_comments("a<!-- b -->c<!-- open"), "ac");
    }

    /// Verifies that only non-bot authors whose first merged pull request is in the range are
    /// listed, once each, in order of that pull request.
    #[test]
    fn test_new_contributors_are_first_timers_only() {
        let pulls = [
            by(5, "fix: b", "", "second", false),
            by(4, "feat: a", "", "newcomer", false),
            by(6, "fix: c", "", "newcomer", false),
            by(7, "chore: d", "", "app/dependabot", true),
            by(8, "fix: e", "", "veteran", false),
        ];
        let first = |login: &str| -> Result<Option<u64>> {
            Ok(match login {
                "newcomer" => Some(4),
                "second" => Some(5),
                "veteran" => Some(2),
                other => panic!("{other} was looked up"),
            })
        };
        let newcomers = new_contributors(&pulls, first).unwrap();
        let listed: Vec<_> = newcomers
            .iter()
            .map(|n| (n.login.as_str(), n.number))
            .collect();
        assert_eq!(listed, [("newcomer", 4), ("second", 5)]);
    }

    /// Verifies the section's text, and that it renders without any release notes.
    #[test]
    fn test_render_lists_new_contributors() {
        let newcomers = [NewContributor {
            login: "max".into(),
            number: 9,
        }];
        let text = render(
            &[pull(9, "feat: x", "## Release notes\nNone")],
            &newcomers,
            "o/r",
        );
        assert!(text.contains(
            "### New contributors\n\n- @max made their first contribution in [#9](https://github.com/o/r/pull/9)\n\n---\n"
        ));
        assert!(!text.contains("### New features"));
    }
}
