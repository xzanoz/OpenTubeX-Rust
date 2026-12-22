//! Port of `src/renderer/helpers/youtube-sync.js`.
//!
//! Pure sync decisions: which playlists and subscriptions take part, when
//! a part is due or reset, how edits batch, and what a playlist change
//! sends. The store, network calls, locks, toasts, and merge helpers stay
//! with the caller.

pub const LOCK_NAME: &str = "opentubex-youtube-sync";
pub const LIKED_VIDEOS: &str = "LL";
pub const WATCH_LATER: &str = "WL";
/// How many edits one request carries.
pub const EDIT_BATCH_SIZE: usize = 50;
pub const ACCOUNT_CHANGED_MESSAGE: &str =
    "Signed out, or switched YouTube channels, during the sync";
/// The characters YouTube refuses in playlist names and descriptions.
pub const YOUTUBE_REJECTED_PLAYLIST_CHARACTERS: &str = "< >";
pub const UNLINK_ATTEMPTS: usize = 20;
pub const UNLINK_RETRY_MS: u64 = 100;

/// The shared playlists show only outside a separate profile and its load.
pub fn shows_shared_playlists(data_scope_is_none: bool, scope_loading: bool) -> bool {
    data_scope_is_none && !scope_loading
}

/// Only YouTube channels (`UC` plus 22 word or hyphen characters) can be
/// subscribed to on YouTube.
pub fn is_youtube_channel_id(channel_id: &str) -> bool {
    channel_id.len() == 24
        && channel_id.starts_with("UC")
        && channel_id[2..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn mirrorable_channel_ids<'a>(channel_ids: &[&'a str]) -> Vec<&'a str> {
    channel_ids
        .iter()
        .copied()
        .filter(|id| is_youtube_channel_id(id))
        .collect()
}

/// A subscription mirror goes out only signed in, with sync on, and with
/// at least one YouTube channel.
pub fn should_mirror_subscriptions(
    signed_in: bool,
    sync_subscriptions: bool,
    channel_count: usize,
) -> bool {
    signed_in && sync_subscriptions && channel_count > 0
}

/// Playlists linked to the given sign-in and channel.
pub fn linked_playlist_ids<'a>(
    playlists: &[(&'a str, Option<&str>)],
    key: Option<&str>,
) -> Vec<&'a str> {
    playlists
        .iter()
        .filter(|(_, account_key)| account_key.is_some() && *account_key == key)
        .map(|(id, _)| *id)
        .collect()
}

/// Playlists of a sign-in or channel no longer in use, or all of them once
/// playlist sync is off (key `None`).
pub fn unsynced_playlist_ids<'a>(
    playlists: &[(&'a str, Option<&str>)],
    key: Option<&str>,
) -> Vec<&'a str> {
    playlists
        .iter()
        .filter(|(_, account_key)| account_key.is_some() && *account_key != key)
        .map(|(id, _)| *id)
        .collect()
}

/// While keeping playlists, ones the sync still covers stay linked.
pub fn keep_playlist_linked(key: Option<&str>, account_key: &str) -> bool {
    key == Some(account_key)
}

/// The playlists to sync: the account's own, Watch later (owned), and
/// Liked videos. Playlists saved from other channels are left out.
pub fn is_synced_playlist(playlist_id: &str, owned: bool) -> bool {
    playlist_id == LIKED_VIDEOS || owned
}

/// A saved playlist is re-read when forced, renamed, or its signature of
/// count and first video changed.
pub fn should_pull_playlist(
    saved: bool,
    force: bool,
    renamed: bool,
    saved_signature: Option<&str>,
    summary_signature: &str,
) -> bool {
    !saved || force || renamed || saved_signature != Some(summary_signature)
}

/// Liked videos only gains videos at its start, so the start and count
/// show every change; other playlists are read whole.
pub fn playlist_read_all(playlist_id: &str) -> bool {
    playlist_id != LIKED_VIDEOS
}

/// The playlist name: the list's, else the page's, else the ID.
pub fn playlist_name<'a>(
    summary_title: &'a str,
    page_title: Option<&'a str>,
    id: &'a str,
) -> &'a str {
    if !summary_title.is_empty() {
        summary_title
    } else if let Some(title) = page_title.filter(|title| !title.is_empty()) {
        title
    } else {
        id
    }
}

/// YouTube names Watch later and Liked videos itself and gives them no
/// description, so the ones here stay here.
pub fn playlist_has_own_description(playlist_id: &str) -> bool {
    playlist_id != LIKED_VIDEOS && playlist_id != WATCH_LATER
}

/// The description to store on the link: YouTube's when the page gave one,
/// else the saved one.
pub fn linked_description<'a>(
    playlist_id: &str,
    remote: Option<&'a str>,
    saved: Option<&'a str>,
) -> Option<&'a str> {
    let remote = if playlist_has_own_description(playlist_id) {
        remote
    } else {
        None
    };
    remote.or(saved)
}

/// A name changed here stays until the playlist is renamed on YouTube or
/// restored after a refused edit.
pub fn pulled_playlist_name<'a>(
    renamed: bool,
    restore_name: bool,
    remote_name: &'a str,
    local_name: &'a str,
) -> &'a str {
    if renamed || restore_name {
        remote_name
    } else {
        local_name
    }
}

/// Turning a sync on again starts over: subscriptions without the changes
/// from meanwhile, and both parts right away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncReset {
    pub subscriptions: bool,
    pub playlists: bool,
}

pub fn sync_reset(
    sync_subscriptions: bool,
    subscriptions_synced_at: i64,
    pending_count: usize,
    sync_playlists: bool,
    playlists_synced_at: i64,
) -> SyncReset {
    SyncReset {
        subscriptions: !sync_subscriptions && (subscriptions_synced_at != 0 || pending_count > 0),
        playlists: !sync_playlists && playlists_synced_at != 0,
    }
}

/// A part runs when asked for, turned on, and synced at least the given
/// interval ago.
pub fn sync_part_due(
    requested: bool,
    enabled: bool,
    now: i64,
    synced_at: i64,
    if_older_than: i64,
) -> bool {
    requested && enabled && now - synced_at >= if_older_than
}

/// Until playlists and profiles load, they would all look new.
pub fn sync_ready(playlists_ready: bool, profile_count: usize) -> bool {
    playlists_ready && profile_count > 0
}

/// Edit batches as start offsets, at most `EDIT_BATCH_SIZE` per request.
pub fn edit_batch_starts(action_count: usize) -> Vec<usize> {
    (0..action_count).step_by(EDIT_BATCH_SIZE).collect()
}

/// Whether YouTube refuses this playlist name or description.
pub fn is_rejected_by_youtube(text: &str) -> bool {
    text.contains('<') || text.contains('>')
}

/// New playlists can be created on YouTube only with playlist sync on, an
/// account, and the shared playlists showing.
pub fn can_create_youtube_playlists(
    sync_playlists: bool,
    signed_in: bool,
    shared_showing: bool,
) -> bool {
    sync_playlists && signed_in && shared_showing
}

/// A description YouTube refuses stays here only.
pub fn description_to_send(description: Option<&str>) -> &str {
    match description {
        Some(text) if !text.is_empty() && !is_rejected_by_youtube(text) => text,
        _ => "",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistChangeKind {
    Add,
    Remove,
    Reorder,
    Details,
    Order,
    Delete,
}

/// What a change sends. Liked videos go through ratings, its order and
/// details are YouTube's own, and Watch later's details stay here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistChangePlan {
    RateLike,
    RateIndifferent,
    EditBatches,
    Reorder,
    Details,
    SetOrder,
    Delete,
    Nothing,
}

pub fn playlist_change_plan(kind: PlaylistChangeKind, playlist_id: &str) -> PlaylistChangePlan {
    let liked = playlist_id == LIKED_VIDEOS;
    match kind {
        PlaylistChangeKind::Add if liked => PlaylistChangePlan::RateLike,
        PlaylistChangeKind::Remove if liked => PlaylistChangePlan::RateIndifferent,
        PlaylistChangeKind::Add | PlaylistChangeKind::Remove => PlaylistChangePlan::EditBatches,
        PlaylistChangeKind::Reorder if liked => PlaylistChangePlan::Nothing,
        PlaylistChangeKind::Reorder => PlaylistChangePlan::Reorder,
        PlaylistChangeKind::Details if liked || playlist_id == WATCH_LATER => {
            PlaylistChangePlan::Nothing
        }
        PlaylistChangeKind::Details => PlaylistChangePlan::Details,
        PlaylistChangeKind::Order if liked => PlaylistChangePlan::Nothing,
        PlaylistChangeKind::Order => PlaylistChangePlan::SetOrder,
        PlaylistChangeKind::Delete => PlaylistChangePlan::Delete,
    }
}

/// The detail edits a change carries, name before description.
pub fn detail_actions<'a>(
    playlist_name: Option<&'a str>,
    description: Option<&'a str>,
) -> Vec<(&'static str, &'a str)> {
    let mut actions = Vec::new();
    if let Some(name) = playlist_name {
        actions.push(("ACTION_SET_PLAYLIST_NAME", name));
    }
    if let Some(description) = description {
        actions.push(("ACTION_SET_PLAYLIST_DESCRIPTION", description));
    }
    actions
}

/// After adding, a playlist sorted on YouTube (not custom order) is read
/// again in YouTube's order.
pub fn add_reorders_on_youtube(is_custom_order: bool, sorted_by_youtube: bool) -> bool {
    !is_custom_order && sorted_by_youtube
}

/// A change is pushed only for a linked playlist of the current account
/// while playlist sync is on.
pub fn should_push_playlist_change(
    linked: bool,
    signed_in: bool,
    sync_playlists: bool,
    account_key_matches: bool,
) -> bool {
    linked && signed_in && sync_playlists && account_key_matches
}

/// The initial sync state for a sign-in and channel.
pub fn initial_sync_state(key: &str) -> (&str, Option<Vec<String>>, i64, i64) {
    (key, None, 0, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_and_mirroring() {
        let id = "UC12345678901234567890ab";
        assert!(is_youtube_channel_id(id));
        assert!(!is_youtube_channel_id("UCshort"));
        assert_eq!(mirrorable_channel_ids(&[id, "local"]), [id]);
        assert!(should_mirror_subscriptions(true, true, 1));
        assert!(!should_mirror_subscriptions(true, false, 1));
        assert!(shows_shared_playlists(true, false));
        assert!(!shows_shared_playlists(true, true));
    }

    #[test]
    fn linked_and_unsynced_playlists() {
        let playlists = [("a", Some("k1")), ("b", Some("k2")), ("c", None)];
        assert_eq!(linked_playlist_ids(&playlists, Some("k1")), ["a"]);
        assert_eq!(unsynced_playlist_ids(&playlists, Some("k1")), ["b"]);
        assert_eq!(unsynced_playlist_ids(&playlists, None), ["a", "b"]);
        assert!(keep_playlist_linked(Some("k1"), "k1"));
        assert!(!keep_playlist_linked(None, "k1"));
        assert!(is_synced_playlist(LIKED_VIDEOS, false));
        assert!(is_synced_playlist("PLx", true));
        assert!(!is_synced_playlist("PLx", false));
    }

    #[test]
    fn pulling_playlists() {
        assert!(should_pull_playlist(false, false, false, None, "s"));
        assert!(!should_pull_playlist(true, false, false, Some("s"), "s"));
        assert!(should_pull_playlist(true, false, true, Some("s"), "s"));
        assert!(playlist_read_all("PLx"));
        assert!(!playlist_read_all(LIKED_VIDEOS));
        assert_eq!(playlist_name("", Some("Page"), "PLx"), "Page");
        assert_eq!(playlist_name("", None, "PLx"), "PLx");
        assert_eq!(
            linked_description(WATCH_LATER, Some("remote"), Some("saved")),
            Some("saved")
        );
        assert_eq!(
            linked_description("PLx", None, Some("saved")),
            Some("saved")
        );
        assert_eq!(
            pulled_playlist_name(false, false, "remote", "local"),
            "local"
        );
        assert_eq!(
            pulled_playlist_name(true, false, "remote", "local"),
            "remote"
        );
    }

    #[test]
    fn resets_due_and_batches() {
        assert_eq!(
            sync_reset(false, 5, 0, false, 0),
            SyncReset {
                subscriptions: true,
                playlists: false
            }
        );
        assert_eq!(
            sync_reset(true, 5, 2, true, 5),
            SyncReset {
                subscriptions: false,
                playlists: false
            }
        );
        assert!(sync_part_due(true, true, 100, 40, 60));
        assert!(!sync_part_due(true, true, 100, 41, 60));
        assert!(sync_ready(true, 1));
        assert!(!sync_ready(true, 0));
        assert_eq!(edit_batch_starts(120), [0, 50, 100]);
        assert!(edit_batch_starts(0).is_empty());
    }

    #[test]
    fn rejection_and_change_plans() {
        assert!(is_rejected_by_youtube("a < b"));
        assert!(!is_rejected_by_youtube("plain"));
        assert_eq!(description_to_send(Some("ok")), "ok");
        assert_eq!(description_to_send(Some("a>b")), "");
        assert_eq!(description_to_send(None), "");
        assert!(can_create_youtube_playlists(true, true, true));
        assert_eq!(
            playlist_change_plan(PlaylistChangeKind::Add, LIKED_VIDEOS),
            PlaylistChangePlan::RateLike
        );
        assert_eq!(
            playlist_change_plan(PlaylistChangeKind::Details, WATCH_LATER),
            PlaylistChangePlan::Nothing
        );
        assert_eq!(
            playlist_change_plan(PlaylistChangeKind::Order, "PLx"),
            PlaylistChangePlan::SetOrder
        );
        assert_eq!(
            detail_actions(Some("n"), None),
            [("ACTION_SET_PLAYLIST_NAME", "n")]
        );
        assert!(add_reorders_on_youtube(false, true));
        assert!(!add_reorders_on_youtube(true, true));
        assert!(should_push_playlist_change(true, true, true, true));
        assert_eq!(initial_sync_state("k").0, "k");
    }
}
