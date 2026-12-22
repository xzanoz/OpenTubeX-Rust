//! Port of `src/renderer/helpers/playlistBookmarkRefresh.js`.
//!
//! Caller boundary: fetching playlist metadata from the local API or
//! Invidious, parsing counts and dates, the store and the abort signal
//! stay with the caller. This module maps fetched metadata to the saved
//! bookmark shape, picks the primary and fallback backends, and decides
//! the shared refresh run's state, failure count and result. Only one
//! refresh runs at a time, shared by every Playlists tab.

/// How many saved playlists refresh at once.
pub const REFRESH_CONCURRENCY: usize = 3;

/// The thumbnail of a playlist's first video, or `None` without one.
pub fn first_video_thumbnail(video_id: Option<&str>) -> Option<String> {
    video_id
        .filter(|id| !id.is_empty())
        .map(|id| format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"))
}

/// Saved-playlist metadata as a refresh produces it. `video_count` and
/// `updated_at` (epoch milliseconds) arrive parsed by the caller.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistBookmarkMetadata {
    pub title: String,
    pub description: String,
    pub thumbnail_url: Option<String>,
    pub video_count: Option<f64>,
    pub uploader_id: String,
    pub uploader_name: String,
    pub uploader_avatar: Option<String>,
    pub updated_at: Option<f64>,
}

/// Local-API metadata, reduced to the fields the mapping reads. It reads
/// the same metadata as the playlist page, so opening a playlist after a
/// refresh does not change it again.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LocalPlaylistMetadata {
    pub title: String,
    pub description: Option<String>,
    /// The first thumbnail's URL, when there is one.
    pub thumbnail_url: Option<String>,
    /// The first parsed video's id, for the thumbnail fallback.
    pub first_video_id: Option<String>,
    pub video_count: Option<f64>,
    pub author_id: Option<String>,
    pub channel_name: Option<String>,
    pub author_avatar: Option<String>,
    pub updated_at: Option<f64>,
}

pub fn local_bookmark_metadata(
    playlist_id: &str,
    local: LocalPlaylistMetadata,
) -> PlaylistBookmarkMetadata {
    let thumbnail_url = local
        .thumbnail_url
        .filter(|url| !url.is_empty())
        .or_else(|| first_video_thumbnail(local.first_video_id.as_deref()));
    PlaylistBookmarkMetadata {
        description: local.description.unwrap_or_default(),
        thumbnail_url,
        video_count: local.video_count,
        uploader_id: local
            .author_id
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| playlist_id.to_string()),
        uploader_name: local
            .channel_name
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| local.title.clone()),
        uploader_avatar: local.author_avatar,
        updated_at: local.updated_at,
        title: local.title,
    }
}

/// Invidious metadata, reduced likewise. `author_avatar` arrives already
/// rewritten to the Invidious host by the caller, and `updated_seconds`
/// is converted to milliseconds here.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InvidiousPlaylistMetadata {
    pub title: String,
    pub description: String,
    pub first_video_id: Option<String>,
    pub video_count: Option<f64>,
    pub author_id: Option<String>,
    pub author: Option<String>,
    pub author_avatar: Option<String>,
    pub updated_seconds: Option<f64>,
}

pub fn invidious_bookmark_metadata(
    playlist_id: &str,
    invidious: InvidiousPlaylistMetadata,
) -> PlaylistBookmarkMetadata {
    PlaylistBookmarkMetadata {
        thumbnail_url: first_video_thumbnail(invidious.first_video_id.as_deref()),
        video_count: invidious.video_count,
        uploader_id: invidious
            .author_id
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| playlist_id.to_string()),
        uploader_name: invidious
            .author
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| invidious.title.clone()),
        uploader_avatar: invidious.author_avatar,
        updated_at: invidious.updated_seconds.map(|seconds| seconds * 1000.0),
        title: invidious.title,
        description: invidious.description,
    }
}

/// Which backend serves a playlist's metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataBackend {
    Local,
    Invidious,
}

/// The primary backend and whether the other may serve as fallback.
/// Without local API support Invidious is primary and there is no
/// fallback; with it, the preference picks the primary and the fallback
/// setting allows the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackendPlan {
    pub primary: MetadataBackend,
    pub fallback_allowed: bool,
}

pub fn backend_plan(
    supports_local_api: bool,
    uses_invidious: bool,
    backend_fallback: bool,
) -> BackendPlan {
    BackendPlan {
        primary: if !supports_local_api || uses_invidious {
            MetadataBackend::Invidious
        } else {
            MetadataBackend::Local
        },
        fallback_allowed: supports_local_api && backend_fallback,
    }
}

/// A failed primary fetch falls back only when allowed and the run was
/// not cancelled meanwhile.
pub fn should_fallback(plan: BackendPlan, aborted: bool) -> bool {
    plan.fallback_allowed && !aborted
}

/// The shared refresh state: whether a run is going, and whether it is
/// still the current one (a cancelled run lets a new one start right
/// away, and its late finish must not clear the new run's state).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RefreshState {
    pub running: bool,
    pub has_controller: bool,
}

/// Starting a refresh, or `None` when one is already running.
pub fn start_refresh(state: RefreshState) -> Option<RefreshState> {
    if state.running {
        None
    } else {
        Some(RefreshState {
            running: true,
            has_controller: true,
        })
    }
}

/// Finishing a run: only the current controller clears the state.
pub fn finish_refresh(state: RefreshState, is_current_controller: bool) -> RefreshState {
    if is_current_controller {
        RefreshState::default()
    } else {
        state
    }
}

/// Cancelling: the run discards its results once its requests settle,
/// and a new refresh may start right away.
pub fn cancel_refresh(state: RefreshState) -> RefreshState {
    if state.has_controller {
        RefreshState::default()
    } else {
        state
    }
}

/// One bookmark's refresh outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookmarkRefreshOutcome {
    /// Cancelled before this bookmark started.
    Skipped,
    Refreshed,
    /// Fetching failed while the run was live; counted as failed.
    Failed,
    /// Fetching failed after cancellation; not counted.
    FailedAfterCancel,
}

pub fn outcome_counts_as_failed(outcome: BookmarkRefreshOutcome) -> bool {
    outcome == BookmarkRefreshOutcome::Failed
}

pub fn outcome_has_metadata(outcome: BookmarkRefreshOutcome) -> bool {
    outcome == BookmarkRefreshOutcome::Refreshed
}

/// The failure count after saving refreshed metadata: a save that did
/// not go through fails every refreshed bookmark. `saved` is `None`
/// when there was nothing to save.
pub fn failed_after_save(failed: usize, refreshed: usize, saved: Option<bool>) -> usize {
    if refreshed > 0 && saved == Some(false) {
        failed + refreshed
    } else {
        failed
    }
}

/// Whether a saved bookmark takes refreshed metadata. Applying results
/// to the saved list keeps bookmarks saved or removed in the meantime.
pub fn should_apply_metadata(is_valid_bookmark: bool, has_metadata: bool) -> bool {
    is_valid_bookmark && has_metadata
}

/// The run's result: `None` when cancelled or when the profile it
/// started in was switched away from, so a cancelled run saves nothing
/// and its late responses cannot overwrite a newer refresh.
pub fn refresh_result(aborted: bool, scope_changed: bool, failed: usize) -> Option<usize> {
    if aborted || scope_changed {
        None
    } else {
        Some(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_video_thumbnail_needs_a_video() {
        assert_eq!(
            first_video_thumbnail(Some("abc")).as_deref(),
            Some("https://i.ytimg.com/vi/abc/mqdefault.jpg")
        );
        assert_eq!(first_video_thumbnail(Some("")), None);
        assert_eq!(first_video_thumbnail(None), None);
    }

    #[test]
    fn local_metadata_falls_back_field_by_field() {
        let metadata = local_bookmark_metadata(
            "PL1",
            LocalPlaylistMetadata {
                title: "Mix".to_string(),
                first_video_id: Some("abc".to_string()),
                ..Default::default()
            },
        );
        assert_eq!(metadata.description, "");
        assert_eq!(
            metadata.thumbnail_url.as_deref(),
            Some("https://i.ytimg.com/vi/abc/mqdefault.jpg")
        );
        assert_eq!(metadata.uploader_id, "PL1");
        assert_eq!(metadata.uploader_name, "Mix");

        let metadata = local_bookmark_metadata(
            "PL1",
            LocalPlaylistMetadata {
                title: "Mix".to_string(),
                description: Some("Songs".to_string()),
                thumbnail_url: Some("https://img/pl.jpg".to_string()),
                first_video_id: Some("abc".to_string()),
                author_id: Some("UC1".to_string()),
                channel_name: Some("Channel".to_string()),
                ..Default::default()
            },
        );
        assert_eq!(
            metadata.thumbnail_url.as_deref(),
            Some("https://img/pl.jpg")
        );
        assert_eq!(metadata.uploader_id, "UC1");
        assert_eq!(metadata.uploader_name, "Channel");
    }

    #[test]
    fn invidious_metadata_converts_updated_seconds() {
        let metadata = invidious_bookmark_metadata(
            "PL1",
            InvidiousPlaylistMetadata {
                title: "Mix".to_string(),
                updated_seconds: Some(1_700_000_000.0),
                ..Default::default()
            },
        );
        assert_eq!(metadata.updated_at, Some(1_700_000_000_000.0));
        assert_eq!(metadata.uploader_id, "PL1");
        assert_eq!(metadata.uploader_name, "Mix");
        let metadata = invidious_bookmark_metadata("PL1", InvidiousPlaylistMetadata::default());
        assert_eq!(metadata.updated_at, None);
        assert_eq!(metadata.thumbnail_url, None);
    }

    #[test]
    fn backend_plan_picks_primary_and_fallback() {
        assert_eq!(
            backend_plan(false, false, true),
            BackendPlan {
                primary: MetadataBackend::Invidious,
                fallback_allowed: false,
            }
        );
        assert_eq!(
            backend_plan(true, true, true),
            BackendPlan {
                primary: MetadataBackend::Invidious,
                fallback_allowed: true,
            }
        );
        assert_eq!(
            backend_plan(true, false, false),
            BackendPlan {
                primary: MetadataBackend::Local,
                fallback_allowed: false,
            }
        );
        assert!(should_fallback(backend_plan(true, false, true), false));
        assert!(!should_fallback(backend_plan(true, false, true), true));
    }

    #[test]
    fn only_one_refresh_runs_at_a_time() {
        let running = start_refresh(RefreshState::default()).unwrap();
        assert!(running.running);
        assert_eq!(start_refresh(running), None);
        // A stale run finishing does not clear the current run.
        assert_eq!(finish_refresh(running, false), running);
        assert_eq!(finish_refresh(running, true), RefreshState::default());
        // Cancelling frees the slot at once.
        assert_eq!(cancel_refresh(running), RefreshState::default());
        assert_eq!(
            cancel_refresh(RefreshState::default()),
            RefreshState::default()
        );
    }

    #[test]
    fn failures_and_results_are_counted() {
        assert!(outcome_counts_as_failed(BookmarkRefreshOutcome::Failed));
        assert!(!outcome_counts_as_failed(
            BookmarkRefreshOutcome::FailedAfterCancel
        ));
        assert!(outcome_has_metadata(BookmarkRefreshOutcome::Refreshed));
        assert_eq!(failed_after_save(1, 3, Some(false)), 4);
        assert_eq!(failed_after_save(1, 3, Some(true)), 1);
        assert_eq!(failed_after_save(1, 0, None), 1);
        assert!(should_apply_metadata(true, true));
        assert!(!should_apply_metadata(false, true));
        assert_eq!(refresh_result(false, false, 2), Some(2));
        assert_eq!(refresh_result(true, false, 2), None);
        assert_eq!(refresh_result(false, true, 2), None);
    }
}
