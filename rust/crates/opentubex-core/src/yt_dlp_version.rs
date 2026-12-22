//! Port of `src/ytDlpVersion.js`.
//!
//! Caller boundary: `useManagedExternalSoftware.js` and
//! `ExternalSoftwareSettings.vue` own detecting the installed yt-dlp and
//! whether signed-in playback is configured; this module only compares the
//! reported version string against the minimums.
//! The tests mirror the version cases exercised through
//! `tests/unit/managed-tools-offline.test.mjs`, plus the source branches it
//! does not reach.

/// The oldest yt-dlp whose default player clients provide every audio track
/// and the HLS manifests that YouTube playback uses. Older releases still
/// play, but without alternate audio tracks.
pub const MINIMUM_RECOMMENDED_YT_DLP_VERSION: &str = "2026.08.19";

/// The oldest yt-dlp that can still solve the challenges of YouTube's player
/// for signed-in sessions, so it matters only with a cookie source. The
/// yt-dlp bundled on Android and iOS must be at least this version.
pub const MINIMUM_SIGNED_IN_YT_DLP_VERSION: &str = "2026.11.23";

/// `signed_in` is whether playback can use a configured cookie source.
pub fn minimum_recommended_yt_dlp_version(signed_in: bool) -> &'static str {
    if signed_in {
        MINIMUM_SIGNED_IN_YT_DLP_VERSION
    } else {
        MINIMUM_RECOMMENDED_YT_DLP_VERSION
    }
}

/// Whether a yt-dlp release, including nightlies like 2026.11.24.232912,
/// predates the minimum recommended version. Unknown versions are not
/// reported.
pub fn is_outdated_yt_dlp_version(version: Option<&str>, signed_in: bool) -> bool {
    let Some(date) = version.and_then(date_prefix) else {
        return false;
    };
    date < minimum_recommended_yt_dlp_version(signed_in)
}

/// The leading `YYYY.MM.DD` the JS regex `/^\d{4}\.\d{2}\.\d{2}/` matches.
/// Like the regex, anything may follow the date.
fn date_prefix(version: &str) -> Option<&str> {
    let bytes = version.as_bytes();
    let digits = |range: std::ops::Range<usize>| {
        bytes
            .get(range)
            .is_some_and(|part| part.iter().all(u8::is_ascii_digit))
    };
    (digits(0..4)
        && bytes.get(4) == Some(&b'.')
        && digits(5..7)
        && bytes.get(7) == Some(&b'.')
        && digits(8..10))
    .then(|| &version[..10])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimum_depends_on_signed_in_playback() {
        assert_eq!(
            minimum_recommended_yt_dlp_version(false),
            MINIMUM_RECOMMENDED_YT_DLP_VERSION
        );
        assert_eq!(
            minimum_recommended_yt_dlp_version(true),
            MINIMUM_SIGNED_IN_YT_DLP_VERSION
        );
    }

    #[test]
    fn versions_before_the_minimum_are_outdated() {
        // The outdated managed version in managed-tools-offline.test.mjs.
        assert!(is_outdated_yt_dlp_version(Some("2026.06.09"), false));
        assert!(is_outdated_yt_dlp_version(Some("2026.08.18"), false));
        // Current for anonymous playback, too old once signed in.
        assert!(!is_outdated_yt_dlp_version(
            Some(MINIMUM_RECOMMENDED_YT_DLP_VERSION),
            false
        ));
        assert!(is_outdated_yt_dlp_version(
            Some(MINIMUM_RECOMMENDED_YT_DLP_VERSION),
            true
        ));
        assert!(!is_outdated_yt_dlp_version(
            Some(MINIMUM_SIGNED_IN_YT_DLP_VERSION),
            true
        ));
    }

    #[test]
    fn nightly_suffixes_compare_by_their_date() {
        assert!(is_outdated_yt_dlp_version(Some("2026.11.22.232912"), true));
        assert!(!is_outdated_yt_dlp_version(Some("2026.11.24.232912"), true));
    }

    #[test]
    fn unknown_versions_are_not_reported() {
        for version in [None, Some(""), Some("unknown"), Some("2026.8.19")] {
            assert!(!is_outdated_yt_dlp_version(version, false), "{version:?}");
            assert!(!is_outdated_yt_dlp_version(version, true), "{version:?}");
        }
    }
}
