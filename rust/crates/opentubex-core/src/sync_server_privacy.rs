//! Port of `src/renderer/helpers/sync-server-privacy.js`.
//!
//! Caller boundary: the crypto itself (in the privacy-crypto
//! helper), background-job execution, HTTP, and structured
//! cloning stay with the caller; this module captures the
//! padding sizes, collection shapes, response revision rules,
//! change folding, empty-document defaults, the legacy playback
//! speed migration, and the adapter's pure collection edits.

use std::collections::{HashMap, HashSet};

/// Re-exported from the crypto helper.
pub const PRIVACY_KEY_FORMAT: i64 = 1;
pub const SYNC_EVENT_CONTEXT: &str = "event";
pub const SYNC_LEGACY_DOCUMENT_CONTEXT: &str = "legacy";

/// Background job names the encrypt/decrypt wrappers dispatch.
pub const DECRYPT_JOB: &str = "decryptSyncDocument";
pub const DECRYPT_LEGACY_JOB: &str = "decryptLegacySyncDocument";
pub const ENCRYPT_JOB: &str = "encryptSyncDocument";

/// A change usually holds a few entries; collection-sized
/// padding would make each one as large as a small collection.
pub const SYNC_CHANGE_PADDING_BYTES: usize = 4 * 1024;
/// An activity record or device request holds a few short
/// strings. The server keeps a month of activity, so
/// collection-sized padding made each one 87 KB.
pub const SYNC_EVENT_PADDING_BYTES: usize = 1024;

/// Collections whose sync uploads may append a change instead of
/// the full value.
pub const SYNC_CHANGE_COLLECTIONS: [&str; 1] = ["history"];

pub fn is_sync_change_collection(collection: &str) -> bool {
    SYNC_CHANGE_COLLECTIONS.contains(&collection)
}

/// The deletion-marks collection name (from the deletions
/// helper), whose shape is a list like the others.
pub const SYNC_DELETION_MARKS_COLLECTION: &str = "syncDeletions";

/// The form of each collection's value, which the merges rely
/// on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectionShape {
    /// A JSON array.
    List,
    /// A JSON record (object, not an array).
    Record,
    /// Sessions: null, the older list form, or a record. A sync
    /// may upload no tabs yet.
    Sessions,
}

/// The expected shape of a collection, or `None` for an unknown
/// collection (the source throws `Unknown sync collection`).
pub fn collection_shape(collection: &str) -> Option<CollectionShape> {
    use CollectionShape::*;
    Some(match collection {
        "subscriptions"
        | "playlists"
        | "playlistBookmarks"
        | "history"
        | "watchStats"
        | "liveReminders"
        | "seenVideos"
        | "seenPosts"
        | "seenRssItems"
        | "playbackSpeeds"
        | "profiles"
        | "separateProfiles"
        | "settings"
        | SYNC_DELETION_MARKS_COLLECTION => List,
        "notificationDismissals" | "searchHistory" | "commentPins" => Record,
        "sessions" | "sessionsV2" => Sessions,
        _ => return None,
    })
}

/// Whether a decrypted value matches its collection's shape.
/// The caller classifies the JSON value; `is_null` only
/// satisfies the sessions shape.
pub fn shape_matches(
    shape: CollectionShape,
    is_array: bool,
    is_record: bool,
    is_null: bool,
) -> bool {
    match shape {
        CollectionShape::List => is_array,
        CollectionShape::Record => is_record,
        CollectionShape::Sessions => is_null || is_array || is_record,
    }
}

/// Whether an appended change is a known one: only history
/// changes exist, holding upsert and deletion lists. Anything
/// else means data from a newer version.
pub fn is_known_sync_change(
    collection: &str,
    is_object: bool,
    upserts_is_array: bool,
    deletions_is_array: bool,
) -> bool {
    is_sync_change_collection(collection) && is_object && upserts_is_array && deletions_is_array
}

/// How a collection response resolves before changes apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectionResponse {
    /// A payload is present: decrypt it; its revision is the
    /// base revision when given, else the response revision.
    Payload { revision: i64 },
    /// No payload but a positive revision: the server omitted it
    /// because the changes extend the caller's `since` base,
    /// which must exist.
    ExtendBase,
    /// Never uploaded: revision 0, no data.
    Empty,
    /// No payload, positive revision, and no base to extend.
    Invalid,
}

pub fn resolve_collection_response(
    has_payload: bool,
    revision: i64,
    base_revision: Option<i64>,
    has_base: bool,
) -> CollectionResponse {
    if has_payload {
        CollectionResponse::Payload {
            revision: base_revision.unwrap_or(revision),
        }
    } else if revision > 0 {
        if has_base {
            CollectionResponse::ExtendBase
        } else {
            CollectionResponse::Invalid
        }
    } else {
        CollectionResponse::Empty
    }
}

/// Whether appended change revisions chain exactly from the
/// base revision to the response revision: each change is the
/// next revision, and together they land on the response's.
pub fn change_revisions_chain(
    base_revision: i64,
    change_revisions: &[i64],
    response_revision: i64,
) -> bool {
    change_revisions
        .iter()
        .enumerate()
        .all(|(index, revision)| *revision == base_revision + index as i64 + 1)
        && base_revision + change_revisions.len() as i64 == response_revision
}

/// Folds appended history changes into one: applying each would
/// rebuild the whole history once per change. The last change
/// of an entry wins, upserts move to the end in application
/// order, and a deletion removes a pending upsert (a later
/// upsert of the same id revives it, but the deletion id stays
/// in the folded set, as in the source).
#[allow(clippy::type_complexity)]
pub fn fold_history_changes<T: Clone>(
    changes: &[(Vec<(String, T)>, Vec<String>)],
) -> (Vec<T>, Vec<String>) {
    let mut upsert_order: Vec<String> = Vec::new();
    let mut upserts: HashMap<String, T> = HashMap::new();
    let mut deletions: Vec<String> = Vec::new();
    let mut deleted: HashSet<String> = HashSet::new();
    for (change_upserts, change_deletions) in changes {
        for id in change_deletions {
            if upserts.remove(id).is_some() {
                upsert_order.retain(|existing| existing != id);
            }
            if deleted.insert(id.clone()) {
                deletions.push(id.clone());
            }
        }
        for (id, entry) in change_upserts {
            // Re-inserting moves the entry to the end, like
            // applying the change would.
            if upserts.insert(id.clone(), entry.clone()).is_some() {
                upsert_order.retain(|existing| existing != id);
            }
            upsert_order.push(id.clone());
        }
    }
    (
        upsert_order
            .iter()
            .filter_map(|id| upserts.get(id).cloned())
            .collect(),
        deletions,
    )
}

/// Empty-document defaults: which collections start as lists,
/// which as records, and the nested defaults inside the
/// notification-dismissals and search-history records.
pub const EMPTY_LIST_COLLECTIONS: [&str; 14] = [
    "subscriptions",
    "playlists",
    "history",
    "watchStats",
    "liveReminders",
    "seenVideos",
    "seenPosts",
    "seenRssItems",
    "playbackSpeeds",
    "subscriptionGroups",
    "playlistBookmarks",
    "profiles",
    "separateProfiles",
    "settings",
];
/// Sessions start as an empty list; sessionsV2 as null.
pub const EMPTY_SESSIONS_IS_NULL: bool = false;
pub const EMPTY_SESSIONS_V2_IS_NULL: bool = true;
/// `notificationDismissals` starts `{ readThrough: 0,
/// clearedThrough: 0, dismissals: [] }` and `searchHistory`
/// `{ entries: [], removals: [], clearedAt: 0 }`; `commentPins`
/// is an empty record.
pub const EMPTY_NOTIFICATION_DISMISSALS: (i64, i64) = (0, 0);
pub const EMPTY_SEARCH_HISTORY_CLEARED_AT: i64 = 0;

/// Collections the adapter fills with defaults when absent, in
/// constructor order. `subscriptionGroups` is not among them:
/// the adapter reads profiles instead.
pub const ADAPTER_DEFAULTED_COLLECTIONS: [&str; 17] = [
    "subscriptions",
    "playlists",
    "history",
    "watchStats",
    "liveReminders",
    "notificationDismissals",
    "searchHistory",
    "commentPins",
    "seenVideos",
    "seenPosts",
    "seenRssItems",
    "playbackSpeeds",
    "profiles",
    "separateProfiles",
    "settings",
    "sessions",
    "sessionsV2",
];

/// Legacy playback speeds migrate only above this floor; at or
/// below it they are not real per-channel speeds.
pub const LEGACY_PLAYBACK_SPEED_FLOOR: f64 = 0.07;
pub const CHANNEL_PLAYBACK_SPEEDS_KEY: &str = "channelPlaybackSpeeds";

/// Whether a legacy playback-speed entry migrates: a channel id
/// and a finite speed above the floor.
pub fn legacy_speed_migrates(channel_id: Option<&str>, speed: f64) -> bool {
    channel_id.is_some_and(|id| !id.is_empty())
        && speed.is_finite()
        && speed > LEGACY_PLAYBACK_SPEED_FLOOR
}

/// Whether the migration runs at all: not when the settings
/// already hold channel playback speeds, and not when no legacy
/// entry qualifies. Local values win over legacy ones per
/// channel when both exist (the caller merges the records).
pub fn should_migrate_legacy_speeds(
    settings_has_channel_speeds: bool,
    qualifying_legacy_count: usize,
) -> bool {
    !settings_has_channel_speeds && qualifying_legacy_count > 0
}

/// The adapter's capability answers.
pub const SUPPORTS_BULK_SYNC: bool = true;
pub const SUPPORTS_PLAYLIST_THUMBNAILS: bool = true;
pub const SUPPORTS_PLAYLIST_SORT_ORDER: bool = true;
pub const SUPPORTS_PLAYLIST_VIDEO_ORDER: bool = true;
/// Playlist videos keep the time they were added at in
/// `time_added`.
pub const SUPPORTS_PLAYLIST_VIDEO_TIMES_ADDED: bool = true;

/// Adds videos to a playlist entry list: existing ids are
/// replaced in place, new ones append in order. Returns the
/// merged id order; the caller swaps the entries themselves.
pub fn add_playlist_video_ids(current: &[&str], added: &[&str]) -> Vec<String> {
    let mut order: Vec<String> = current.iter().map(|id| id.to_string()).collect();
    for id in added {
        if !order.iter().any(|existing| existing == id) {
            order.push(id.to_string());
        }
    }
    order
}

/// Reorders playlist videos to the given id order: listed
/// videos take their listed positions, unlisted ones keep
/// their relative order after them (stable sort), and the
/// `ordered` mark lists exactly the listed videos present, in
/// their new order, so older versions keep the mark and append
/// new videos after it.
pub fn reorder_playlist_video_ids(
    current: &[&str],
    ordered_ids: &[&str],
) -> (Vec<String>, Vec<String>) {
    let position = |id: &str| {
        ordered_ids
            .iter()
            .position(|listed| *listed == id)
            .unwrap_or(ordered_ids.len())
    };
    let mut videos: Vec<&str> = current.to_vec();
    videos.sort_by_key(|id| position(id));
    let ordered: Vec<String> = videos
        .iter()
        .filter(|id| ordered_ids.contains(id))
        .map(|id| id.to_string())
        .collect();
    (videos.iter().map(|id| id.to_string()).collect(), ordered)
}

/// Whether adding a channel to a subscription group changes
/// anything: a channel already in the group is left alone.
pub fn group_channel_adds(existing_channel_ids: &[&str], channel_id: &str) -> bool {
    !existing_channel_ids.contains(&channel_id)
}

/// Which sessions value the adapter returns: sessionsV2 when
/// present, else the older sessions.
pub fn sessions_source(sessions_v2_present: bool) -> &'static str {
    if sessions_v2_present {
        "sessionsV2"
    } else {
        "sessions"
    }
}

/// Separate profiles must be a list; merging another form would
/// replace it on the server, and every profile in it.
pub fn separate_profiles_valid(is_array: bool) -> bool {
    is_array
}

/// The adapter's pending history change exists only for the
/// history collection, and only once history was touched.
pub fn pending_change_exists(collection: &str, history_touched: bool) -> bool {
    collection == "history" && history_touched
}

/// Legacy document loading: playlists fetch per header after
/// the parallel first wave; missing history, playback speeds,
/// and playlist bookmarks default to empty lists, while
/// subscriptions, profiles (from subscription groups), and
/// settings (empty) pass through.
pub const LEGACY_LOAD_PARALLEL_CALLS: [&str; 6] = [
    "getSubscriptions",
    "getPlaylists",
    "getWatchHistory",
    "getChannelPlaybackSpeeds",
    "getSubscriptionGroups",
    "getPlaylistBookmarks",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding_and_change_collections() {
        assert_eq!(std::hint::black_box(SYNC_CHANGE_PADDING_BYTES), 4096);
        assert_eq!(std::hint::black_box(SYNC_EVENT_PADDING_BYTES), 1024);
        assert!(is_sync_change_collection("history"));
        assert!(!is_sync_change_collection("playlists"));
        assert!(is_known_sync_change("history", true, true, true));
        assert!(!is_known_sync_change("playlists", true, true, true));
        assert!(!is_known_sync_change("history", true, false, true));
        assert!(!is_known_sync_change("history", false, true, true));
    }

    #[test]
    fn collection_shapes() {
        assert_eq!(collection_shape("history"), Some(CollectionShape::List));
        assert_eq!(
            collection_shape("commentPins"),
            Some(CollectionShape::Record)
        );
        assert_eq!(
            collection_shape("sessionsV2"),
            Some(CollectionShape::Sessions)
        );
        assert_eq!(
            collection_shape(SYNC_DELETION_MARKS_COLLECTION),
            Some(CollectionShape::List)
        );
        assert_eq!(collection_shape("unknown"), None);
        assert!(shape_matches(CollectionShape::List, true, false, false));
        assert!(!shape_matches(CollectionShape::List, false, true, false));
        assert!(shape_matches(CollectionShape::Record, false, true, false));
        // Sessions accept null, a list, or a record.
        assert!(shape_matches(CollectionShape::Sessions, false, false, true));
        assert!(shape_matches(CollectionShape::Sessions, true, false, false));
        assert!(shape_matches(CollectionShape::Sessions, false, true, false));
        assert!(!shape_matches(
            CollectionShape::Sessions,
            false,
            false,
            false
        ));
    }

    #[test]
    fn response_resolution_and_revision_chains() {
        assert_eq!(
            resolve_collection_response(true, 10, Some(7), false),
            CollectionResponse::Payload { revision: 7 }
        );
        assert_eq!(
            resolve_collection_response(true, 10, None, false),
            CollectionResponse::Payload { revision: 10 }
        );
        assert_eq!(
            resolve_collection_response(false, 10, None, true),
            CollectionResponse::ExtendBase
        );
        assert_eq!(
            resolve_collection_response(false, 10, None, false),
            CollectionResponse::Invalid
        );
        assert_eq!(
            resolve_collection_response(false, 0, None, false),
            CollectionResponse::Empty
        );
        assert!(change_revisions_chain(7, &[8, 9, 10], 10));
        assert!(change_revisions_chain(7, &[], 7));
        assert!(!change_revisions_chain(7, &[8, 10], 10));
        assert!(!change_revisions_chain(7, &[8, 9], 10));
        assert!(!change_revisions_chain(7, &[9], 9));
    }

    #[test]
    fn folding_history_changes_last_wins() {
        let changes = vec![
            (vec![("a".to_string(), 1), ("b".to_string(), 2)], vec![]),
            (vec![("a".to_string(), 3)], vec!["b".to_string()]),
            (vec![], vec!["c".to_string()]),
        ];
        let (upserts, deletions) = fold_history_changes(&changes);
        // a's last value wins and moves to the end; b was deleted.
        assert_eq!(upserts, vec![3]);
        assert_eq!(deletions, vec!["b".to_string(), "c".to_string()]);
        // A deletion followed by an upsert revives the entry but
        // keeps the deletion id, as the source's sets do.
        let changes = vec![
            (vec![], vec!["a".to_string()]),
            (vec![("a".to_string(), 9)], vec![]),
        ];
        let (upserts, deletions) = fold_history_changes(&changes);
        assert_eq!(upserts, vec![9]);
        assert_eq!(deletions, vec!["a".to_string()]);
    }

    #[test]
    fn legacy_speed_migration_rules() {
        assert!(legacy_speed_migrates(Some("chan"), 1.5));
        assert!(!legacy_speed_migrates(Some("chan"), 0.07));
        assert!(!legacy_speed_migrates(Some("chan"), f64::NAN));
        assert!(!legacy_speed_migrates(None, 1.5));
        assert!(!legacy_speed_migrates(Some(""), 1.5));
        assert!(should_migrate_legacy_speeds(false, 2));
        assert!(!should_migrate_legacy_speeds(true, 2));
        assert!(!should_migrate_legacy_speeds(false, 0));
    }

    #[test]
    fn adapter_playlist_and_group_edits() {
        // Replacements keep position; new ids append in order.
        assert_eq!(
            add_playlist_video_ids(&["a", "b"], &["b", "c", "a", "d"]),
            vec!["a", "b", "c", "d"]
        );
        let (videos, ordered) = reorder_playlist_video_ids(&["a", "b", "c", "d"], &["c", "a"]);
        assert_eq!(videos, vec!["c", "a", "b", "d"]);
        assert_eq!(ordered, vec!["c", "a"]);
        // Listed ids not in the playlist mark nothing.
        let (videos, ordered) = reorder_playlist_video_ids(&["a", "b"], &["x"]);
        assert_eq!(videos, vec!["a", "b"]);
        assert!(ordered.is_empty());
        assert!(group_channel_adds(&["a"], "b"));
        assert!(!group_channel_adds(&["a"], "a"));
        assert_eq!(sessions_source(true), "sessionsV2");
        assert_eq!(sessions_source(false), "sessions");
        assert!(separate_profiles_valid(true));
        assert!(!separate_profiles_valid(false));
        assert!(pending_change_exists("history", true));
        assert!(!pending_change_exists("history", false));
        assert!(!pending_change_exists("playlists", true));
    }

    #[test]
    fn empty_document_defaults() {
        assert!(EMPTY_LIST_COLLECTIONS.contains(&"subscriptions"));
        assert!(EMPTY_LIST_COLLECTIONS.contains(&"subscriptionGroups"));
        assert!(!ADAPTER_DEFAULTED_COLLECTIONS.contains(&"subscriptionGroups"));
        assert!(ADAPTER_DEFAULTED_COLLECTIONS.contains(&"sessionsV2"));
        assert_eq!(EMPTY_NOTIFICATION_DISMISSALS, (0, 0));
        assert_eq!(std::hint::black_box(EMPTY_SEARCH_HISTORY_CLEARED_AT), 0);
        assert_eq!(LEGACY_LOAD_PARALLEL_CALLS.len(), 6);
    }
}
