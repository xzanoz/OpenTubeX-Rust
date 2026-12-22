//! Release version comparison and update selection, ported from
//! `src/renderer/helpers/releaseUpdates.js`.
//!
//! Caller boundary: fetching release pages, the update-check timer,
//! and filtering release notes by platform stay with the caller.
//! This module decides, from the tags and flags of the releases a
//! page carried, which are updates, whether paging can stop, and
//! where the next page is. The unit tests below mirror
//! `tests/unit/release-updates.test.mjs`.

/// The channel a version belongs to: a `-nightly-<build>` suffix
/// makes it a nightly, everything else the pattern accepts
/// (including `-beta`) is stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseChannel {
    Stable,
    Nightly,
}

/// A parsed release version: its channel and its numeric parts,
/// major, minor, patch, and nightly build (0 for stable).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseVersion {
    pub channel: ReleaseChannel,
    pub parts: [u64; 4],
}

/// Parses a version tag such as `v0.30.0-beta` or
/// `0.30.0-nightly-595`, as the JavaScript pattern
/// `/^v?(\d+)\.(\d+)\.(\d+)(?:-beta|-nightly-(\d+))?$/` does.
/// Anything else is `None`.
pub fn parse_release_version(version: &str) -> Option<ReleaseVersion> {
    let version = version.strip_prefix('v').unwrap_or(version);
    let (core, nightly_build) = match version.split_once("-nightly-") {
        Some((core, build)) => (core, Some(build)),
        None => (version.strip_suffix("-beta").unwrap_or(version), None),
    };
    let mut fields = core.split('.');
    let mut parts = [0u64; 4];
    for part in &mut parts[..3] {
        *part = parse_digits(fields.next()?)?;
    }
    if fields.next().is_some() {
        return None;
    }
    let channel = match nightly_build {
        Some(build) => {
            parts[3] = parse_digits(build)?;
            ReleaseChannel::Nightly
        }
        None => ReleaseChannel::Stable,
    };
    Some(ReleaseVersion { channel, parts })
}

fn parse_digits(field: &str) -> Option<u64> {
    if field.is_empty() || !field.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    field.parse().ok()
}

/// Compares two versions part by part, as the JavaScript
/// `compareVersionParts` subtraction does: negative when `left` is
/// older, positive when it is newer, zero when they are equal.
pub fn compare_release_versions(left: &ReleaseVersion, right: &ReleaseVersion) -> i64 {
    for index in 0..4 {
        if left.parts[index] != right.parts[index] {
            return if left.parts[index] < right.parts[index] {
                -1
            } else {
                1
            };
        }
    }
    0
}

/// Whether a release tag names an older version than another one.
/// An unparseable tag on either side is never older.
pub fn is_older_release(tag_name: &str, other_tag_name: &str) -> bool {
    match (
        parse_release_version(tag_name),
        parse_release_version(other_tag_name),
    ) {
        (Some(version), Some(other)) => compare_release_versions(&version, &other) < 0,
        _ => false,
    }
}

/// One release as the update selection reads it: the fields of a
/// GitHub release the JavaScript looks at. A missing tag arrives as
/// an empty string, as `release.tag_name ?? ''` makes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseCandidate<'a> {
    pub draft: bool,
    pub prerelease: bool,
    pub tag_name: &'a str,
}

/// Finds all updates available to the installed build, newest first.
/// Stable builds stay on stable releases, while nightly builds can
/// update to a newer nightly or fall back to a newer stable
/// version. Drafts, releases whose prerelease flag disagrees with
/// their tag's channel, and unparseable tags are not updates, and
/// an unparseable installed version has none. Equal versions keep
/// their input order, as the JavaScript sort is stable.
pub fn find_update_releases<'a>(
    releases: &[ReleaseCandidate<'a>],
    installed_version: &str,
) -> Vec<ReleaseCandidate<'a>> {
    let Some(installed) = parse_release_version(installed_version) else {
        return Vec::new();
    };
    let mut updates: Vec<(ReleaseVersion, ReleaseCandidate<'a>)> = releases
        .iter()
        .filter_map(|release| {
            let version = parse_release_version(release.tag_name)?;
            let is_nightly = version.channel == ReleaseChannel::Nightly;
            (!release.draft
                && release.prerelease == is_nightly
                && !(installed.channel == ReleaseChannel::Stable && is_nightly)
                && compare_release_versions(&version, &installed) > 0)
                .then_some((version, *release))
        })
        .collect();
    updates.sort_by(|left, right| compare_release_versions(&right.0, &left.0).cmp(&0));
    updates.into_iter().map(|(_, release)| release).collect()
}

/// Whether a fetched page ends the search for updates: it reaches a
/// release of the installed channel that is not newer than the
/// installed build. GitHub lists a stable release ahead of the
/// nightlies built on its version, so only releases of the same
/// channel are in version order. An unparseable installed version
/// ends the search on the first page, as the JavaScript does.
pub fn release_page_reached_installed(page_tag_names: &[&str], installed_version: &str) -> bool {
    let Some(installed) = parse_release_version(installed_version) else {
        return true;
    };
    page_tag_names.iter().any(|tag_name| {
        parse_release_version(tag_name).is_some_and(|version| {
            version.channel == installed.channel
                && compare_release_versions(&version, &installed) <= 0
        })
    })
}

/// The next-page URL of a GitHub `Link` header, the link whose
/// relation is `next`, or `None` when the header has none. The
/// caller passes the header value it read, or `None` when the
/// response had none.
pub fn next_release_page_url(link_header: Option<&str>) -> Option<String> {
    let link = link_header?
        .split(',')
        .find(|link| has_next_relation(link))?;
    let start = link.find('<')? + 1;
    let end = link[start..].find('>')? + start;
    if end == start {
        return None;
    }
    Some(link[start..end].to_string())
}

/// Whether a `Link` header entry carries `rel="next"` as a word, as
/// the JavaScript `/\brel="next"/` test reads it.
fn has_next_relation(link: &str) -> bool {
    let needle = "rel=\"next\"";
    link.match_indices(needle).any(|(index, _)| {
        index == 0
            || !link[..index]
                .chars()
                .next_back()
                .is_some_and(|before| before.is_alphanumeric() || before == '_')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(tag_name: &str) -> ReleaseCandidate<'_> {
        ReleaseCandidate {
            draft: false,
            prerelease: tag_name.contains("nightly"),
            tag_name,
        }
    }

    fn tags<'a>(releases: &[ReleaseCandidate<'a>]) -> Vec<&'a str> {
        releases.iter().map(|release| release.tag_name).collect()
    }

    // Mirrors tests/unit/release-updates.test.mjs.
    #[test]
    fn stable_builds_only_update_from_normal_releases() {
        let releases = [candidate("v0.31.0-nightly-200"), candidate("v0.30.0-beta")];
        assert_eq!(
            tags(&find_update_releases(&releases, "0.29.0")),
            ["v0.30.0-beta"]
        );
    }

    #[test]
    fn nightly_builds_fall_back_to_a_newer_stable_release() {
        let releases = [candidate("v0.30.1-beta")];
        assert_eq!(
            tags(&find_update_releases(&releases, "0.30.0-nightly-595")),
            ["v0.30.1-beta"]
        );
    }

    #[test]
    fn nightly_builds_prefer_the_newer_version_either_way() {
        let releases = [candidate("v0.30.0-nightly-596"), candidate("v0.30.1-beta")];
        assert_eq!(
            tags(&find_update_releases(&releases, "0.30.0-nightly-595"))[0],
            "v0.30.1-beta"
        );
        let releases = [candidate("v0.30.1-beta"), candidate("v0.30.1-nightly-600")];
        assert_eq!(
            tags(&find_update_releases(&releases, "0.30.0-nightly-595"))[0],
            "v0.30.1-nightly-600"
        );
    }

    #[test]
    fn nightly_build_numbers_compare_as_whole_numbers() {
        let releases = [
            candidate("v0.29.0-nightly-99"),
            candidate("v0.29.0-nightly-101"),
        ];
        assert_eq!(
            tags(&find_update_releases(&releases, "0.29.0-nightly-100")),
            ["v0.29.0-nightly-101"]
        );
        assert!(find_update_releases(&releases[..1], "0.29.0-nightly-100").is_empty());
    }

    #[test]
    fn the_newest_version_wins_regardless_of_order() {
        let releases = [candidate("v1.0.0-beta"), candidate("v0.30.0-beta")];
        assert_eq!(
            tags(&find_update_releases(&releases, "0.29.0")),
            ["v1.0.0-beta", "v0.30.0-beta"]
        );
        let releases = [
            candidate("v0.30.0-beta"),
            candidate("v0.29.0-beta"),
            candidate("v0.28.0-beta"),
        ];
        assert_eq!(
            tags(&find_update_releases(&releases, "0.29.0")),
            ["v0.30.0-beta"]
        );
    }

    #[test]
    fn paging_stops_at_the_installed_channel_and_version() {
        // Updates from later pages are included: the first page has
        // only newer releases, the second reaches the installed one.
        assert!(!release_page_reached_installed(&["v0.30.1-beta"], "0.29.0"));
        assert!(release_page_reached_installed(
            &["v0.30.0-beta", "v0.29.0-beta"],
            "0.29.0"
        ));
        // A stable release ahead of newer nightlies does not stop a
        // nightly build's search; an older nightly does.
        let page = ["v0.37.3-beta", "v0.37.2-nightly-2633", "v0.37.2-beta"];
        assert!(!release_page_reached_installed(
            &page,
            "0.37.2-nightly-2590"
        ));
        assert!(release_page_reached_installed(
            &["v0.37.2-nightly-2559"],
            "0.37.2-nightly-2590"
        ));
        assert!(release_page_reached_installed(&["v0.30.1-beta"], "junk"));
    }

    #[test]
    fn the_next_page_comes_from_the_link_header() {
        let header = "<https://api.github.com/releases?per_page=100&page=2>; rel=\"next\", \
                      <https://api.github.com/releases?per_page=100&page=2>; rel=\"last\"";
        assert_eq!(
            next_release_page_url(Some(header)).as_deref(),
            Some("https://api.github.com/releases?per_page=100&page=2")
        );
        assert_eq!(next_release_page_url(None), None);
        assert_eq!(
            next_release_page_url(Some("<https://example.com>; rel=\"last\"")),
            None
        );
    }

    #[test]
    fn update_notifications_dismiss_only_older_releases() {
        assert!(is_older_release("v0.9.0-beta", "v0.10.0-beta"));
        assert!(!is_older_release("v0.40.0-beta", "v0.39.0-beta"));
        assert!(!is_older_release("v0.39.0-beta", "v0.39.0-beta"));
        assert!(is_older_release("v0.39.0-nightly-5", "v0.39.0-nightly-12"));
        assert!(is_older_release("0.38.1", "v0.39.0-beta"));
        assert!(!is_older_release("", "v0.39.0-beta"));
    }

    #[test]
    fn drafts_and_mismatched_flags_are_not_updates() {
        let draft = ReleaseCandidate {
            draft: true,
            ..candidate("v0.31.0-beta")
        };
        let mismatched = ReleaseCandidate {
            prerelease: true,
            ..candidate("v0.31.0-beta")
        };
        assert!(find_update_releases(&[draft, mismatched], "0.29.0").is_empty());
        assert!(find_update_releases(&[candidate("v0.31.0-beta")], "junk").is_empty());
        assert_eq!(parse_release_version("v0.30"), None);
        assert_eq!(parse_release_version("v0.30.0-alpha"), None);
        assert_eq!(parse_release_version("v0.30.0-nightly-"), None);
    }
}
