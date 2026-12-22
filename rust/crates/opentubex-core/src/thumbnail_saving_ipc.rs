//! Port of `src/main/thumbnailSavingIpc.js`: the decision rules of
//! the main-process thumbnail-saving IPC handlers.
//!
//! Caller boundary: Electron IPC registration, the folder picker,
//! the settings store, the saved-thumbnail records file, fetching
//! and image decoding, and writing bytes stay with the caller. This
//! module decides which requests are accepted, claims automatic
//! saves so simultaneous windows skip them, and judges fetched
//! responses. File-name building from the pattern is
//! `thumbnailFileName.js` (ported elsewhere); the caller supplies
//! the built name. There is no JavaScript unit test for this file,
//! so the tests below follow its branches. Preserved quirks: a
//! missing or unparsable content length does not reject a response
//! (the bounded read enforces the cap), and credentials are never
//! forwarded through a redirect.

use std::collections::HashSet;

/// Per-URL fetch timeout for closed-app thumbnail saving.
pub const THUMBNAIL_TIMEOUT_MS: u64 = 20_000;
/// Largest thumbnail accepted, by header or by bounded read.
pub const MAX_THUMBNAIL_BYTES: u64 = 16 * 1024 * 1024;
/// YouTube answers a missing thumbnail size with this placeholder.
pub const MISSING_THUMBNAIL_WIDTH: u32 = 120;
pub const MISSING_THUMBNAIL_HEIGHT: u32 = 90;

/// A video ID is eleven word or `-` characters (`sharedUtils.js`).
pub fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Videos whose automatic save is in progress. Claiming happens
/// before any waiting, so a window refreshing at the same time
/// skips the video; the claim is released when the save ends,
/// however it ends.
#[derive(Debug, Default)]
pub struct AutomaticSaves {
    claimed: HashSet<String>,
}

impl AutomaticSaves {
    /// Claims a video for an automatic save; `false` when another
    /// save already holds it.
    pub fn claim(&mut self, video_id: &str) -> bool {
        self.claimed.insert(video_id.to_string())
    }

    pub fn release(&mut self, video_id: &str) {
        self.claimed.remove(video_id);
    }

    pub fn is_claimed(&self, video_id: &str) -> bool {
        self.claimed.contains(video_id)
    }
}

/// Whether a save request is well-formed: a valid video ID, a file
/// name string, and byte data. Malformed requests answer `null`.
pub fn save_request_accepted(video_id: &str, has_file_name: bool, has_data: bool) -> bool {
    is_video_id(video_id) && has_file_name && has_data
}

/// Only a plain file name may be written, directly inside the chosen
/// folder: no path separators, and not `.` or `..`. The caller
/// compares against its platform basename; this is the POSIX form.
pub fn is_plain_file_name(file_name: &str) -> bool {
    !file_name.is_empty() && file_name != "." && file_name != ".." && !file_name.contains('/')
}

/// What to do when no writable folder is configured: automatic
/// saves give up silently, manual saves ask for a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderDecision {
    UseConfigured,
    SkipAutomatic,
    AskUser,
}

pub fn folder_decision(has_writable_folder: bool, automatic: bool) -> FolderDecision {
    if has_writable_folder {
        FolderDecision::UseConfigured
    } else if automatic {
        FolderDecision::SkipAutomatic
    } else {
        FolderDecision::AskUser
    }
}

/// A configured folder path is usable only as a non-empty string;
/// writability itself is the caller's filesystem check.
pub fn configured_folder_usable(path: Option<&str>) -> bool {
    path.is_some_and(|p| !p.is_empty())
}

/// Whether a fetched response may be read: HTTP success, an image
/// content type (parameters stripped, case-insensitive), and a
/// declared length within the cap. A missing or unparsable length
/// (`None`, JavaScript `NaN`) does not reject; the bounded read
/// still enforces the cap.
pub fn response_accepted(
    ok: bool,
    content_type: Option<&str>,
    content_length: Option<u64>,
) -> bool {
    let mime = content_type
        .map(|value| {
            value
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        })
        .unwrap_or_default();
    ok && mime.starts_with("image/")
        && content_length.is_none_or(|length| length <= MAX_THUMBNAIL_BYTES)
}

/// After reading: an incomplete (over-cap) body rejects, and the
/// placeholder size means try the next URL, but only when a next
/// URL exists; undecodable formats are saved as they are, which the
/// caller models as a non-placeholder size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchOutcome {
    Save,
    TryNextSize,
    TooLarge,
}

pub fn fetch_outcome(complete: bool, width: u32, height: u32, has_next_url: bool) -> FetchOutcome {
    if !complete {
        FetchOutcome::TooLarge
    } else if has_next_url && width == MISSING_THUMBNAIL_WIDTH && height == MISSING_THUMBNAIL_HEIGHT
    {
        FetchOutcome::TryNextSize
    } else {
        FetchOutcome::Save
    }
}

/// The authorization sent with one thumbnail URL: only to the
/// configured Invidious instance itself, never elsewhere; and when
/// credentials are sent, redirects are refused so they cannot be
/// forwarded.
pub fn authorization_for<'a>(
    authorization: Option<&'a str>,
    instance_url: Option<&str>,
    url_is_instance: bool,
) -> Option<&'a str> {
    match (authorization, instance_url) {
        (Some(auth), Some(instance))
            if !auth.is_empty() && !instance.is_empty() && url_is_instance =>
        {
            Some(auth)
        }
        _ => None,
    }
}

pub fn redirect_policy(sends_authorization: bool) -> &'static str {
    if sends_authorization {
        "error"
    } else {
        "follow"
    }
}

/// Whether closed-app saving runs at all: a video list and a
/// thumbnail base URL, and a writable folder (the caller's check).
pub fn closed_app_saving_runs(has_video_list: bool, base_url: Option<&str>) -> bool {
    has_video_list && base_url.is_some()
}

/// Whether one closed-app video is attempted: valid ID and not
/// already claimed. Already-recorded videos are skipped by the
/// caller after claiming, like the window path.
pub fn closed_app_video_attempted(video_id: Option<&str>, saves: &AutomaticSaves) -> bool {
    video_id.is_some_and(|id| is_video_id(id) && !saves.is_claimed(id))
}

/// Whether a saved thumbnail can be shown in its folder: a string
/// video ID with a recorded path that still exists.
pub fn show_saved_accepted(
    video_id: Option<&str>,
    recorded_path: Option<&str>,
    path_exists: bool,
) -> bool {
    video_id.is_some() && recorded_path.is_some() && path_exists
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_id_and_file_name_rules() {
        assert!(is_video_id("dQw4w9WgXcQ"));
        assert!(is_video_id("a_b-cdefghi"));
        assert!(!is_video_id("short"));
        assert!(!is_video_id("dQw4w9WgXc!"));
        assert!(is_plain_file_name("thumb.jpg"));
        assert!(!is_plain_file_name("sub/thumb.jpg"));
        assert!(!is_plain_file_name(".."));
        assert!(!is_plain_file_name("."));
        assert!(!is_plain_file_name(""));
        assert!(save_request_accepted("dQw4w9WgXcQ", true, true));
        assert!(!save_request_accepted("dQw4w9WgXcQ", true, false));
    }

    #[test]
    fn automatic_claims_exclude_simultaneous_saves() {
        let mut saves = AutomaticSaves::default();
        assert!(saves.claim("dQw4w9WgXcQ"));
        assert!(!saves.claim("dQw4w9WgXcQ"));
        saves.release("dQw4w9WgXcQ");
        assert!(saves.claim("dQw4w9WgXcQ"));
        assert!(!closed_app_video_attempted(Some("dQw4w9WgXcQ"), &saves));
        assert!(closed_app_video_attempted(Some("a_b-cdefghi"), &saves));
        assert!(!closed_app_video_attempted(None, &saves));
    }

    #[test]
    fn folder_decision_differs_for_automatic_saves() {
        assert_eq!(folder_decision(true, true), FolderDecision::UseConfigured);
        assert_eq!(folder_decision(false, true), FolderDecision::SkipAutomatic);
        assert_eq!(folder_decision(false, false), FolderDecision::AskUser);
        assert!(!configured_folder_usable(Some("")));
        assert!(!configured_folder_usable(None));
        assert!(configured_folder_usable(Some("/tmp/thumbs")));
    }

    #[test]
    fn response_judging_and_placeholder_retry() {
        assert!(response_accepted(true, Some("image/jpeg"), Some(1000)));
        assert!(response_accepted(
            true,
            Some("IMAGE/PNG; charset=binary"),
            None
        ));
        assert!(!response_accepted(false, Some("image/jpeg"), Some(1000)));
        assert!(!response_accepted(true, Some("text/html"), Some(1000)));
        assert!(!response_accepted(true, None, Some(1000)));
        assert!(!response_accepted(
            true,
            Some("image/jpeg"),
            Some(MAX_THUMBNAIL_BYTES + 1)
        ));
        assert!(response_accepted(
            true,
            Some("image/jpeg"),
            Some(MAX_THUMBNAIL_BYTES)
        ));
        assert_eq!(
            fetch_outcome(true, 120, 90, true),
            FetchOutcome::TryNextSize
        );
        assert_eq!(fetch_outcome(true, 120, 90, false), FetchOutcome::Save);
        assert_eq!(fetch_outcome(true, 1280, 720, true), FetchOutcome::Save);
        assert_eq!(
            fetch_outcome(false, 1280, 720, true),
            FetchOutcome::TooLarge
        );
    }

    #[test]
    fn credentials_only_to_the_instance_and_never_redirected() {
        assert_eq!(
            authorization_for(Some("Bearer x"), Some("https://inv.example"), true),
            Some("Bearer x")
        );
        assert_eq!(
            authorization_for(Some("Bearer x"), Some("https://inv.example"), false),
            None
        );
        assert_eq!(
            authorization_for(None, Some("https://inv.example"), true),
            None
        );
        assert_eq!(authorization_for(Some("Bearer x"), None, true), None);
        assert_eq!(redirect_policy(true), "error");
        assert_eq!(redirect_policy(false), "follow");
        assert!(closed_app_saving_runs(true, Some("https://i.ytimg.com")));
        assert!(!closed_app_saving_runs(true, None));
        assert!(!closed_app_saving_runs(false, Some("https://i.ytimg.com")));
        assert!(show_saved_accepted(
            Some("dQw4w9WgXcQ"),
            Some("/tmp/a.jpg"),
            true
        ));
        assert!(!show_saved_accepted(
            Some("dQw4w9WgXcQ"),
            Some("/tmp/a.jpg"),
            false
        ));
        assert!(!show_saved_accepted(None, Some("/tmp/a.jpg"), true));
    }
}
