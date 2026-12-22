//! Port of `src/renderer/helpers/versionDisplay.js`. There is no JS unit
//! test for this module; the tests below cover the branches of the source
//! function.
//!
//! The caller supplies the app version and the build commit (an ASCII hash,
//! as the JS `slice(0, 7)` assumes) and shows the returned short commit
//! next to nightly builds, or nothing when it is empty.

/// Whether `version` matches the JS `/^\d+\.\d+\.\d+-nightly-\d+$/`, where
/// `\d` is an ASCII digit.
fn is_nightly_version(version: &str) -> bool {
    let Some((release, nightly)) = version.split_once("-nightly-") else {
        return false;
    };
    let mut parts = release.split('.');
    let three_numeric_parts = (0..3).all(|_| {
        parts
            .next()
            .is_some_and(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    });
    three_numeric_parts
        && parts.next().is_none()
        && !nightly.is_empty()
        && nightly.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn get_nightly_commit<'a>(version: &str, commit: &'a str) -> &'a str {
    if is_nightly_version(version) && !commit.is_empty() {
        // The first seven characters; a commit hash is ASCII, so this is
        // the JS `commit.slice(0, 7)`.
        let end = commit
            .char_indices()
            .nth(7)
            .map_or(commit.len(), |(index, _)| index);
        &commit[..end]
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nightly_versions_show_the_short_commit() {
        assert_eq!(
            get_nightly_commit("1.2.3-nightly-20261222", "abcdef0123456789"),
            "abcdef0"
        );
        assert_eq!(get_nightly_commit("0.24.0-nightly-1", "abc"), "abc");
        assert_eq!(
            get_nightly_commit("10.20.30-nightly-456", "1234567"),
            "1234567"
        );
    }

    #[test]
    fn release_and_malformed_versions_show_nothing() {
        for version in [
            "1.2.3",
            "1.2-nightly-4",
            "1.2.3.4-nightly-5",
            "1.2.3-nightly-",
            "1.2.3-nightly-4a",
            "1.2.3-Nightly-4",
            "v1.2.3-nightly-4",
            "1.2.3-nightly-4 ",
            "1..3-nightly-4",
            "",
        ] {
            assert_eq!(get_nightly_commit(version, "abcdef0123"), "", "{version}");
        }
    }

    #[test]
    fn an_empty_commit_shows_nothing() {
        assert_eq!(get_nightly_commit("1.2.3-nightly-4", ""), "");
    }
}
