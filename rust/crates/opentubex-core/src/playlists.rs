//! Pure decisions of `src/renderer/store/modules/playlists.js`.
//!
//! Caller boundary: Vuex state, datastore handlers, local storage, random
//! id/name generation, deep copies, sync reporting and dispatch/commit
//! calls stay with the caller. It hands in ids, counts and plain flags.

pub const PLAYLIST_ID_PREFIX: &str = "ft-playlist--";
pub const QUICK_BOOKMARK_TARGET_STORAGE_PREFIX: &str = "quickBookmarkTarget/";
/// Attributes playlist entries are not meant to carry, even as `null`.
pub const UNDESIRED_VIDEO_ATTRIBUTES: [&str; 6] = [
    "authorUrl",
    "description",
    "index",
    "liveNow",
    "videoThumbnails",
    // Identifies an entry in the YouTube playlist it was synced from.
    "youTubeSetVideoId",
];
/// Load-time repair only strips this one from stored videos.
pub const REPAIR_STRIPPED_ATTRIBUTES: [&str; 1] = ["description"];
pub const DEFAULT_VIDEO_TYPE: &str = "video";
pub const ADD_RESULT_ADDED: &str = "added";
pub const ADD_RESULT_ALREADY_PRESENT: &str = "already-present";
pub const ADD_RESULT_PLAYLIST_MISSING: &str = "playlist-missing";
pub const GETTERS: [&str; 7] = [
    "getPlaylistsReady",
    "getAllPlaylists",
    "getPlaylistVideoCounts",
    "getPlaylistMembershipVersion",
    "getPlaylistsById",
    "getPlaylist",
    "getActiveQuickBookmarkTargetPlaylistId",
];
pub const MUTATIONS: [&str; 14] = [
    "applyPlaylistMetadataRepairs",
    "addPlaylist",
    "addPlaylists",
    "upsertPlaylistToList",
    "addVideo",
    "addVideos",
    "removeAllPlaylists",
    "removeAllVideos",
    "removeVideo",
    "removeVideos",
    "removePlaylist",
    "removePlaylists",
    "setAllPlaylists",
    "setPlaylistsReady",
];
/// Built-in playlists: id, name, description, quick bookmark icon.
pub const DEFAULT_PLAYLISTS: [(&str, &str, &str, Option<&str>); 2] = [
    ("favorites", "Favorites", "Your favorite videos", None),
    (
        "watchLater",
        "Watch Later",
        "Videos to watch later",
        Some("clock"),
    ),
];

pub fn playlist_id(unique_id: &str) -> String {
    format!("{PLAYLIST_ID_PREFIX}{unique_id}")
}

pub fn random_playlist_name(iso_timestamp: &str, random_below_10000: u32) -> String {
    format!("Playlist {iso_timestamp}-{random_below_10000}")
}

/// In-flight adds are keyed per playlist and video.
pub fn pending_add_key(playlist_id: &str, video_id: &str) -> String {
    format!("{playlist_id}:{video_id}")
}

/// Writes wait for the deferred startup load only while it is pending.
pub fn waits_for_playlists_load(playlists_deferred: bool) -> bool {
    playlists_deferred
}

/// Deleting stops when clearing the history references fails, as the
/// history would keep opening the deleted playlist.
pub fn deletion_proceeds(clear_last_viewed_result: bool) -> bool {
    clear_last_viewed_result
}

pub fn is_undesired_attribute(name: &str) -> bool {
    UNDESIRED_VIDEO_ATTRIBUTES.contains(&name)
}

/// Attribute names kept after stripping the undesired ones.
pub fn kept_attributes<'a>(names: &[&'a str]) -> Vec<&'a str> {
    names
        .iter()
        .copied()
        .filter(|name| !is_undesired_attribute(name))
        .collect()
}

/// A snapshot is taken only for playlists synced from YouTube.
pub fn youtube_snapshot_taken(has_youtube_link: bool) -> bool {
    has_youtube_link
}

/// The first empty playlist, else the most recently played one; with no
/// played playlist the first one. `None` only for an empty list.
pub fn empty_or_latest_played_index(
    video_counts: &[usize],
    last_played_at: &[Option<i64>],
) -> Option<usize> {
    if video_counts.is_empty() {
        return None;
    }
    if let Some(empty) = video_counts.iter().position(|count| *count == 0) {
        return Some(empty);
    }
    let mut max = -1i64;
    let mut max_index = 0usize;
    for (index, played) in last_played_at.iter().enumerate() {
        if let Some(at) = played {
            if *at > max {
                max = *at;
                max_index = index;
            }
        }
    }
    Some(max_index)
}

/// New-playlist normalization: a missing id is generated, name and
/// description trim, non-finite timestamps become now.
pub fn needs_generated_id(id: Option<&str>) -> bool {
    id.is_none()
}

pub fn trimmed(value: Option<&str>) -> Option<&str> {
    value.map(str::trim)
}

pub fn timestamp_or_now(value: Option<f64>, now: f64) -> f64 {
    value.filter(|at| at.is_finite()).unwrap_or(now)
}

pub fn scoped_quick_bookmark_key(scope: &str) -> String {
    format!("{QUICK_BOOKMARK_TARGET_STORAGE_PREFIX}{scope}")
}

/// The active target: the synced setting for shared playlists, the scoped
/// choice while a separate profile is active.
pub fn active_quick_bookmark_target<'a>(
    scope_is_none: bool,
    root_target: Option<&'a str>,
    scoped_target: Option<&'a str>,
) -> Option<&'a str> {
    if scope_is_none {
        root_target
    } else {
        scoped_target
    }
}

/// No usable target is set when it is missing or names no shown playlist.
pub fn no_quick_bookmark_set(target: Option<&str>, playlist_ids: &[&str]) -> bool {
    target.is_none_or(|id| id.is_empty() || !playlist_ids.contains(&id))
}

/// The quick bookmark icon is a regular-style icon when it is a name.
pub fn quick_bookmark_icon(icon: Option<&str>) -> Option<(&'static str, &str)> {
    icon.map(|name| ("far", name))
}

/// Videos a YouTube-synced playlist does not take are filtered out only
/// when the linked playlist is synced and some video is refused.
pub fn keep_videos_filter_applies(
    linked_has_youtube: bool,
    has_videos: bool,
    all_taken: bool,
) -> bool {
    linked_has_youtube && has_videos && !all_taken
}

/// Which playlist decides what a write may keep: the payload itself when
/// it is synced, else the saved playlist.
pub fn linked_playlist_source(payload_has_youtube: bool) -> &'static str {
    if payload_has_youtube {
        "payload"
    } else {
        "saved"
    }
}

/// Details worth reporting after an update: changed name/description of a
/// YouTube-synced playlist.
pub fn reported_detail_changes<'a>(
    name: Option<&'a str>,
    previous_name: &str,
    description: Option<&'a str>,
    previous_description: &str,
) -> (Option<&'a str>, Option<&'a str>) {
    (
        name.filter(|value| *value != previous_name),
        description.filter(|value| *value != previous_description),
    )
}

/// A backup merge trims the name and a string description, and stamps one
/// shared update time.
pub fn backup_description(description: Option<&str>) -> Option<&str> {
    trimmed(description)
}

/// Sort-order and last-played updates leave `lastUpdatedAt` alone.
pub fn update_stamps_last_updated(action: &str) -> bool {
    !matches!(
        action,
        "updatePlaylistSortOrder" | "updatePlaylistLastPlayedAt"
    )
}

/// Single add: only an actual addition commits and reports; already
/// present still succeeds, a missing playlist fails.
pub fn add_video_commits(status: &str) -> bool {
    status == ADD_RESULT_ADDED
}

pub fn add_video_succeeds(status: &str) -> bool {
    status != ADD_RESULT_PLAYLIST_MISSING
}

/// Bulk add fails outright when every offered video was refused.
pub fn bulk_add_rejected(kept_count: usize, offered_count: usize) -> bool {
    kept_count == 0 && offered_count > 0
}

/// Bulk-added entries gain time, a fresh item id and the video type.
pub fn added_video_time_added(existing: Option<i64>, now: i64) -> i64 {
    existing.unwrap_or(now)
}

pub fn added_video_type(existing: Option<&str>) -> &str {
    existing.unwrap_or(DEFAULT_VIDEO_TYPE)
}

/// Load-time repairs for one stored playlist, by field name.
pub fn playlist_repair_fields(
    has_id: bool,
    has_name: bool,
    has_created_at: bool,
    has_last_updated_at: bool,
    videos_is_array: bool,
) -> Vec<&'static str> {
    let mut fields = Vec::new();
    if !has_id {
        fields.push("_id");
    }
    if !has_name {
        fields.push("playlistName");
    }
    if !has_created_at {
        fields.push("createdAt");
    }
    if !has_last_updated_at {
        fields.push("lastUpdatedAt");
    }
    if !videos_is_array {
        fields.push("videos");
    }
    fields
}

pub fn video_repair_fields(
    has_time_added: bool,
    has_playlist_item_id: bool,
    has_type: bool,
    has_description: bool,
) -> Vec<&'static str> {
    let mut fields = Vec::new();
    if !has_time_added {
        fields.push("timeAdded");
    }
    if !has_playlist_item_id {
        fields.push("playlistItemId");
    }
    if !has_type {
        fields.push("type");
    }
    if has_description {
        fields.push("description");
    }
    fields
}

/// Only the stable id identifies a built-in; its protected flag is
/// restored without touching a namesake user playlist.
pub fn protected_flag_repaired(id: &str, protected: bool) -> Option<bool> {
    DEFAULT_PLAYLISTS
        .iter()
        .find(|(default_id, _, _, _)| *default_id == id)
        .and(if protected { Some(false) } else { None })
}

/// Removed ids are those requested and no longer present; protected
/// playlists survive, so only removed ones unpin.
pub fn removed_playlist_ids<'a>(requested: &[&'a str], remaining: &[&str]) -> Vec<&'a str> {
    requested
        .iter()
        .copied()
        .filter(|id| !remaining.contains(id))
        .collect()
}

pub fn unpinned_ids<'a>(pinned: &[&'a str], removed: &[&str]) -> Vec<&'a str> {
    pinned
        .iter()
        .copied()
        .filter(|id| !removed.contains(id))
        .collect()
}

pub fn unpin_dispatch_needed(pinned: &[&str], removed: &[&str]) -> bool {
    pinned.iter().any(|id| removed.contains(id))
}

/// Removed videos a change report names, matched by item id when given.
pub fn reported_removed_indices(
    playlist_item_ids: &[Option<&str>],
    video_ids: &[&str],
    target_item_id: Option<&str>,
    target_video_id: &str,
) -> Vec<usize> {
    playlist_item_ids
        .iter()
        .enumerate()
        .filter(|(index, item_id)| match target_item_id {
            Some(target) => **item_id == Some(target),
            None => video_ids.get(*index) == Some(&target_video_id),
        })
        .map(|(index, _)| index)
        .collect()
}

/// Ensuring the deferred load re-reads when the running load is for
/// another scope, and fails if playlists are still deferred after it.
pub fn ensure_load_source(has_running_load: bool, running_scope_matches: bool) -> &'static str {
    if has_running_load && running_scope_matches {
        "running"
    } else {
        "grab"
    }
}

/// Partition into kept and removed indices, in one pass.
pub fn drop_partition(matches: &[bool]) -> (Vec<usize>, Vec<usize>) {
    let mut kept = Vec::new();
    let mut removed = Vec::new();
    for (index, matched) in matches.iter().enumerate() {
        if *matched {
            removed.push(index);
        } else {
            kept.push(index);
        }
    }
    (kept, removed)
}

/// Membership version bumps: only when membership actually changed.
pub fn membership_bump_on_add(video_count: usize) -> bool {
    video_count > 0
}

pub fn membership_bump_on_add_playlists(playlist_count: usize) -> bool {
    playlist_count > 0
}

/// Upsert recounts and bumps only when the update replaces the video
/// list; a brand-new playlist bumps when it carries videos.
pub fn membership_bump_on_upsert(exists: bool, replaces_videos: bool, video_count: usize) -> bool {
    if exists {
        replaces_videos
    } else {
        video_count > 0
    }
}

pub fn membership_bump_on_drop(removed_count: usize) -> bool {
    removed_count > 0
}

/// Added videos go to the top or the end of the list.
pub fn added_videos_first(add_videos_to_top: Option<bool>) -> bool {
    add_videos_to_top == Some(true)
}

/// Single removal matches by playlist item id, else by video id, else
/// does nothing.
pub fn remove_video_match(has_playlist_item_id: bool, has_video_id: bool) -> Option<&'static str> {
    if has_playlist_item_id {
        Some("playlistItemId")
    } else if has_video_id {
        Some("videoId")
    } else {
        None
    }
}

/// Protected playlists are kept through removal requests.
pub fn playlist_kept(id: &str, protected: bool, removed_ids: &[&str]) -> bool {
    !removed_ids.contains(&id) || protected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_attributes() {
        assert_eq!(playlist_id("abc"), "ft-playlist--abc");
        assert_eq!(pending_add_key("pl", "vid"), "pl:vid");
        assert_eq!(
            scoped_quick_bookmark_key("prof"),
            "quickBookmarkTarget/prof"
        );
        assert_eq!(
            kept_attributes(&["title", "description", "index", "videoId"]),
            ["title", "videoId"]
        );
        assert_eq!(
            random_playlist_name("2026-01-01T00:00:00.000Z", 42),
            "Playlist 2026-01-01T00:00:00.000Z-42"
        );
    }

    #[test]
    fn quick_bookmark_target() {
        assert_eq!(
            empty_or_latest_played_index(&[3, 0, 5], &[Some(9), None, Some(1)]),
            Some(1)
        );
        assert_eq!(
            empty_or_latest_played_index(&[3, 5], &[Some(9), Some(10)]),
            Some(1)
        );
        assert_eq!(
            empty_or_latest_played_index(&[3, 5], &[None, None]),
            Some(0)
        );
        assert_eq!(empty_or_latest_played_index(&[], &[]), None);
        assert_eq!(
            active_quick_bookmark_target(true, Some("root"), Some("scoped")),
            Some("root")
        );
        assert_eq!(
            active_quick_bookmark_target(false, Some("root"), Some("scoped")),
            Some("scoped")
        );
        assert!(no_quick_bookmark_set(Some("gone"), &["a"]));
        assert!(!no_quick_bookmark_set(Some("a"), &["a"]));
        assert_eq!(quick_bookmark_icon(Some("clock")), Some(("far", "clock")));
    }

    #[test]
    fn normalization_and_repairs() {
        assert_eq!(trimmed(Some("  Mix ")), Some("Mix"));
        assert_eq!(timestamp_or_now(Some(f64::NAN), 7.0), 7.0);
        assert_eq!(timestamp_or_now(Some(3.0), 7.0), 3.0);
        assert_eq!(
            playlist_repair_fields(false, true, false, true, false),
            ["_id", "createdAt", "videos"]
        );
        assert_eq!(
            video_repair_fields(true, false, false, true),
            ["playlistItemId", "type", "description"]
        );
        assert_eq!(protected_flag_repaired("favorites", true), Some(false));
        assert_eq!(protected_flag_repaired("custom", true), None);
    }

    #[test]
    fn add_results() {
        assert!(add_video_commits(ADD_RESULT_ADDED));
        assert!(!add_video_commits(ADD_RESULT_ALREADY_PRESENT));
        assert!(add_video_succeeds(ADD_RESULT_ALREADY_PRESENT));
        assert!(!add_video_succeeds(ADD_RESULT_PLAYLIST_MISSING));
        assert!(bulk_add_rejected(0, 3));
        assert!(!bulk_add_rejected(0, 0));
        assert_eq!(added_video_type(None), "video");
        assert_eq!(
            reported_detail_changes(Some("New"), "Old", Some("Same"), "Same"),
            (Some("New"), None)
        );
    }

    #[test]
    fn removal_and_membership() {
        assert_eq!(removed_playlist_ids(&["a", "b"], &["b"]), ["a"]);
        assert_eq!(unpinned_ids(&["a", "c"], &["a"]), ["c"]);
        assert!(playlist_kept("favorites", true, &["favorites"]));
        assert!(!playlist_kept("custom", false, &["custom"]));
        assert_eq!(drop_partition(&[false, true, true]), (vec![0], vec![1, 2]));
        assert!(membership_bump_on_upsert(true, true, 0));
        assert!(!membership_bump_on_upsert(true, false, 5));
        assert_eq!(remove_video_match(false, true), Some("videoId"));
        assert_eq!(remove_video_match(false, false), None);
        assert_eq!(
            reported_removed_indices(&[Some("i1"), None], &["v1", "v2"], None, "v2"),
            [1]
        );
    }
}
