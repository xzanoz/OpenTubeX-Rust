//! Port of the pure decisions in
//! `src/renderer/helpers/shareActions.js`.
//!
//! Caller boundary: the store, translations, extracting links from
//! the shared text, loading video metadata and shared media entries,
//! the download machinery, and abort signals stay with the caller,
//! which passes what they answered in and carries out the plan and
//! message keys these decisions name. The scope case mirrors
//! `tests/unit/share-actions.test.mjs`.

/// What the entries of the system share menu do with a shared video,
/// besides opening it in the app.
pub const SHARE_ACTIONS: [&str; 4] = ["favorites", "playlist", "queue", "download"];

/// Whether a string names a share action.
pub fn is_share_action(action: &str) -> bool {
    SHARE_ACTIONS.contains(&action)
}

/// `shareActionScope`: the data scope a queued action runs in, the
/// one of the profile the app showed when it was queued, or the
/// shared data (`None`) when that profile is gone or shares its data
/// now. The app starts with the default profile, so it can differ
/// from the active one. `profiles` pairs each profile id with
/// whether its data is separate.
pub fn share_action_scope<'a>(
    scope: Option<&'a str>,
    profiles: &[(&str, bool)],
) -> Option<&'a str> {
    let scope = scope.filter(|scope| !scope.is_empty())?;
    profiles
        .iter()
        .any(|(id, separate)| *id == scope && *separate)
        .then_some(scope)
}

/// What running a share action does first, once the shared text's
/// YouTube link is resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharePlan {
    /// A YouTube video: load its metadata, then act on it.
    LoadVideo,
    /// Like on its page, media from other sites can be saved in
    /// playlists and queued.
    ExternalMedia,
    /// Nothing usable was shared; tell the user, with this message
    /// key.
    NothingShared(&'static str),
    /// Downloading is unavailable here; tell the user the download
    /// failed.
    DownloadUnavailable,
}

/// Plans a share action. `youtube_video` is whether the resolved
/// link is a video with a well-formed id, `media_link_found` whether
/// other media was extracted from the text, which the caller only
/// looks for when there is no YouTube link, the action is not a
/// download, and yt-dlp is supported.
pub fn share_plan(
    action: &str,
    youtube_video: bool,
    media_link_found: bool,
    supports_yt_dlp: bool,
    downloads_enabled: bool,
) -> SharePlan {
    if !youtube_video {
        if media_link_found {
            return SharePlan::ExternalMedia;
        }
        return SharePlan::NothingShared(if action != "download" && supports_yt_dlp {
            "Share.No Media Link"
        } else {
            "Share.No YouTube Video"
        });
    }
    if action == "download" && (!supports_yt_dlp || !downloads_enabled) {
        return SharePlan::DownloadUnavailable;
    }
    SharePlan::LoadVideo
}

/// Whether other media is even looked for in the shared text: only
/// without a YouTube link, never for a download, and only where
/// yt-dlp can fetch it.
pub fn looks_for_media_link(youtube_link_found: bool, action: &str, supports_yt_dlp: bool) -> bool {
    !youtube_link_found && action != "download" && supports_yt_dlp
}

/// What acting on a loaded video does. The profile check runs right
/// before writing, as the user can switch profiles while the video
/// loads; a changed profile aborts and leaves the action queued.
/// Downloads write nothing to the profile, so they skip the check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoAction {
    Queue,
    Download,
    Save,
    AbortProfileChanged,
}

pub fn video_action(action: &str, can_write: bool) -> VideoAction {
    if action != "download" && !can_write {
        return VideoAction::AbortProfileChanged;
    }
    match action {
        "queue" => VideoAction::Queue,
        "download" => VideoAction::Download,
        _ => VideoAction::Save,
    }
}

/// What acting on a loaded shared media entry does. Live streams
/// play from their channel's address, so playlists do not take them;
/// such an entry loads as `None` and nothing is shared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternalMediaAction {
    Queue,
    Save,
    AbortProfileChanged,
    NothingShared,
}

pub fn external_media_action(
    action: &str,
    entry_found: bool,
    can_write: bool,
) -> ExternalMediaAction {
    if !entry_found {
        return ExternalMediaAction::NothingShared;
    }
    if !can_write {
        return ExternalMediaAction::AbortProfileChanged;
    }
    if action == "queue" {
        ExternalMediaAction::Queue
    } else {
        ExternalMediaAction::Save
    }
}

/// The outcome of saving a shared video or other media, as the
/// message key to tell the user and whether it worked. Playlists
/// synced with YouTube only take YouTube videos, which the caller
/// judges as `playlist_takes_video`.
pub fn save_outcome(
    playlist_found: bool,
    playlist_takes_video: bool,
    saved: bool,
) -> (bool, &'static str) {
    if !playlist_found {
        (false, "Share.Playlist Not Found")
    } else if !playlist_takes_video {
        (
            false,
            "User Playlists.Only YouTube Videos Can Be Saved In {playlistName}",
        )
    } else if saved {
        (true, "Video.Video has been saved to {playlistName}")
    } else {
        (
            false,
            "Video.There was a problem saving the video to {playlistName}",
        )
    }
}

/// The thumbnail a share download targets, as the download prompt
/// would show it.
pub fn download_thumbnail_url(video_id: &str) -> String {
    format!("https://i.ytimg.com/vi/{video_id}/mqdefault.jpg")
}

/// Whether a share download may start: not while the same download
/// is already active, including one the download menu is starting.
pub fn download_may_start(active_download_found: bool) -> bool {
    !active_download_found
}

/// The template a share download uses: the last used one, or the
/// best video when it no longer resolves to options. It starts
/// without asking, so the folder picker never shows.
pub fn download_template(last_used: &str, last_used_resolves: bool) -> &str {
    if last_used_resolves {
        last_used
    } else {
        "video:best"
    }
}

/// How a started share download is reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadOutcome {
    Started,
    /// The share menu cannot show the folder picker.
    FolderRequired,
    /// The caller's download error message stands.
    Failed,
}

/// Judges a download result: an id means it started, a folder error
/// is reported as such, and anything else, including no result, is
/// the caller's failure message.
pub fn download_outcome(result_id_found: bool, result_error: Option<&str>) -> DownloadOutcome {
    if result_id_found {
        DownloadOutcome::Started
    } else if matches!(
        result_error,
        Some("download-folder-required" | "download-folder-unavailable")
    ) {
        DownloadOutcome::FolderRequired
    } else {
        DownloadOutcome::Failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_share_actions_are_the_four_menu_entries() {
        for action in SHARE_ACTIONS {
            assert!(is_share_action(action));
        }
        assert!(!is_share_action("open"));
        assert!(!is_share_action(""));
    }

    #[test]
    fn queued_actions_run_in_their_profiles_data_or_the_shared_data() {
        let profiles = [
            ("allChannels", false),
            ("separate", true),
            ("joined", false),
        ];
        assert_eq!(
            share_action_scope(Some("separate"), &profiles),
            Some("separate")
        );
        for scope in [Some("joined"), Some("deleted"), Some(""), None] {
            assert_eq!(share_action_scope(scope, &profiles), None);
        }
    }

    #[test]
    fn a_video_loads_and_other_media_saves_or_queues() {
        assert_eq!(
            share_plan("favorites", true, false, true, true),
            SharePlan::LoadVideo
        );
        assert_eq!(
            share_plan("queue", false, true, true, true),
            SharePlan::ExternalMedia
        );
        assert_eq!(
            share_plan("favorites", false, false, true, true),
            SharePlan::NothingShared("Share.No Media Link")
        );
        // Without yt-dlp, and for downloads, only a YouTube video
        // was ever expected.
        assert_eq!(
            share_plan("favorites", false, false, false, true),
            SharePlan::NothingShared("Share.No YouTube Video")
        );
        assert_eq!(
            share_plan("download", false, false, true, true),
            SharePlan::NothingShared("Share.No YouTube Video")
        );
        assert!(looks_for_media_link(false, "queue", true));
        assert!(!looks_for_media_link(true, "queue", true));
        assert!(!looks_for_media_link(false, "download", true));
        assert!(!looks_for_media_link(false, "queue", false));
    }

    #[test]
    fn downloads_need_yt_dlp_and_the_setting() {
        assert_eq!(
            share_plan("download", true, false, true, true),
            SharePlan::LoadVideo
        );
        assert_eq!(
            share_plan("download", true, false, false, true),
            SharePlan::DownloadUnavailable
        );
        assert_eq!(
            share_plan("download", true, false, true, false),
            SharePlan::DownloadUnavailable
        );
        // Saving does not care about either.
        assert_eq!(
            share_plan("favorites", true, false, false, false),
            SharePlan::LoadVideo
        );
    }

    #[test]
    fn a_changed_profile_aborts_writes_but_not_downloads() {
        assert_eq!(video_action("queue", true), VideoAction::Queue);
        assert_eq!(video_action("favorites", true), VideoAction::Save);
        assert_eq!(video_action("playlist", true), VideoAction::Save);
        assert_eq!(video_action("download", true), VideoAction::Download);
        assert_eq!(
            video_action("queue", false),
            VideoAction::AbortProfileChanged
        );
        assert_eq!(
            video_action("favorites", false),
            VideoAction::AbortProfileChanged
        );
        assert_eq!(video_action("download", false), VideoAction::Download);

        assert_eq!(
            external_media_action("queue", true, true),
            ExternalMediaAction::Queue
        );
        assert_eq!(
            external_media_action("favorites", true, true),
            ExternalMediaAction::Save
        );
        assert_eq!(
            external_media_action("queue", true, false),
            ExternalMediaAction::AbortProfileChanged
        );
        assert_eq!(
            external_media_action("queue", false, true),
            ExternalMediaAction::NothingShared
        );
    }

    #[test]
    fn saving_reports_what_happened() {
        assert_eq!(
            save_outcome(false, true, true),
            (false, "Share.Playlist Not Found")
        );
        assert_eq!(
            save_outcome(true, false, true).1,
            "User Playlists.Only YouTube Videos Can Be Saved In {playlistName}"
        );
        assert_eq!(
            save_outcome(true, true, true),
            (true, "Video.Video has been saved to {playlistName}")
        );
        assert_eq!(
            save_outcome(true, true, false),
            (
                false,
                "Video.There was a problem saving the video to {playlistName}"
            )
        );
    }

    #[test]
    fn share_downloads_start_once_with_the_last_template() {
        assert_eq!(
            download_thumbnail_url("dQw4w9WgXcQ"),
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg"
        );
        assert!(download_may_start(false));
        assert!(!download_may_start(true));
        assert_eq!(download_template("audio:best", true), "audio:best");
        assert_eq!(download_template("gone", false), "video:best");

        assert_eq!(download_outcome(true, None), DownloadOutcome::Started);
        assert_eq!(
            download_outcome(false, Some("download-folder-required")),
            DownloadOutcome::FolderRequired
        );
        assert_eq!(
            download_outcome(false, Some("download-folder-unavailable")),
            DownloadOutcome::FolderRequired
        );
        assert_eq!(
            download_outcome(false, Some("network")),
            DownloadOutcome::Failed
        );
        assert_eq!(download_outcome(false, None), DownloadOutcome::Failed);
    }
}
