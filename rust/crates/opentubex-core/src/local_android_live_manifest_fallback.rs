//! The Android live-manifest fallback of a video load, ported from
//! `decipherAndroidManifest` and its call sites inside
//! `loadLocalVideoInfo` in `src/renderer/helpers/api/local.js`. The
//! manifest URL rewriting is already ported in
//! `local_manifest_decipher`, and reading the URLs out of the Android
//! response in `live_manifest`.
//!
//! Caller boundary: the Android `/player` request, the player script,
//! and deciphering stay with the caller, which feeds each manifest
//! URL (or its absence) in and performs the decipher attempts this
//! module plans. There is no direct JavaScript unit test for this
//! fallback, so the tests follow the source branches.

/// Which Android manifest a fallback URL is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManifestKind {
    Hls,
    Dash,
}

impl ManifestKind {
    /// The `isDash` flag `decipherManifestUrl` is called with.
    pub fn is_dash(self) -> bool {
        self == ManifestKind::Dash
    }

    /// The warning logged when deciphering fails; the failure itself
    /// only loses the fallback, never the load.
    pub fn failure_warning(self) -> &'static str {
        match self {
            ManifestKind::Hls => "Failed to decipher the Android live HLS fallback",
            ManifestKind::Dash => "Failed to decipher the Android live DASH fallback",
        }
    }
}

/// Whether the load waits for the Android response at all: live
/// streams can need its manifest before they play, and a post-live
/// DVR stream its DASH fallback. Regular videos only need the
/// disclosure metadata, which can arrive after playback has started,
/// so their Android response is not awaited here.
pub fn android_response_awaited(is_live: bool, is_post_live_dvr: bool) -> bool {
    is_live || is_post_live_dvr
}

/// What to do with one manifest slot of the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManifestPlan {
    /// Run `decipherAndroidManifest` on the URL the Android response
    /// carried; a missing URL short-circuits there.
    Decipher,
    /// `Promise.resolve(null)`: no attempt, the slot stays empty.
    Skip,
}

/// The two fallback slots. The HLS decipher is always attempted (on
/// a regular video the Android response was never awaited, so its
/// URL reads as missing and the attempt returns `null` at once);
/// the DASH decipher runs only for a post-live DVR stream, the one
/// case Android supplies a DASH fallback for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManifestFallbackPlan {
    pub hls: ManifestPlan,
    pub dash: ManifestPlan,
}

pub fn manifest_fallback_plan(is_post_live_dvr: bool) -> ManifestFallbackPlan {
    ManifestFallbackPlan {
        hls: ManifestPlan::Decipher,
        dash: if is_post_live_dvr {
            ManifestPlan::Decipher
        } else {
            ManifestPlan::Skip
        },
    }
}

/// Whether a decipher attempt needs the player script: a missing URL
/// (`manifestUrl === null`) returns before `ensurePlayerReady`, so a
/// video without an Android manifest never waits for the script
/// here. An empty string is not `null` and would be attempted, as in
/// the source, though the URL reader never produces one.
pub fn needs_player_script(manifest_url: Option<&str>) -> bool {
    manifest_url.is_some()
}

/// The slot's final value: the deciphered URL, or `null` when there
/// was no URL or deciphering failed.
pub fn decipher_outcome(manifest_url: Option<&str>, deciphered: Option<&str>) -> Option<String> {
    manifest_url.and(deciphered).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_live_streams_wait_for_the_android_response() {
        assert!(android_response_awaited(true, false));
        assert!(android_response_awaited(false, true));
        assert!(android_response_awaited(true, true));
        assert!(!android_response_awaited(false, false));
    }

    #[test]
    fn dash_is_attempted_only_for_post_live_dvr() {
        let plan = manifest_fallback_plan(true);
        assert_eq!(plan.hls, ManifestPlan::Decipher);
        assert_eq!(plan.dash, ManifestPlan::Decipher);

        // A live stream that has not ended, and a regular video,
        // both leave the DASH slot empty without an attempt.
        let plan = manifest_fallback_plan(false);
        assert_eq!(plan.hls, ManifestPlan::Decipher);
        assert_eq!(plan.dash, ManifestPlan::Skip);
    }

    #[test]
    fn a_missing_url_never_waits_for_the_player_script() {
        assert!(!needs_player_script(None));
        assert!(needs_player_script(Some("https://example.com/live.m3u8")));
        // Only `null` short-circuits; an empty string would be
        // attempted and fail into the warning path.
        assert!(needs_player_script(Some("")));
    }

    #[test]
    fn the_outcome_is_the_deciphered_url_or_null() {
        assert_eq!(
            decipher_outcome(Some("https://example.com/a"), Some("https://example.com/b")),
            Some("https://example.com/b".to_string())
        );
        // Deciphering failed: the fallback is lost, the load is not.
        assert_eq!(decipher_outcome(Some("https://example.com/a"), None), None);
        assert_eq!(decipher_outcome(None, None), None);
        assert_eq!(decipher_outcome(None, Some("https://example.com/b")), None);
    }

    #[test]
    fn each_kind_names_itself_in_the_warning() {
        assert_eq!(
            ManifestKind::Hls.failure_warning(),
            "Failed to decipher the Android live HLS fallback"
        );
        assert_eq!(
            ManifestKind::Dash.failure_warning(),
            "Failed to decipher the Android live DASH fallback"
        );
        assert!(!ManifestKind::Hls.is_dash());
        assert!(ManifestKind::Dash.is_dash());
    }
}
