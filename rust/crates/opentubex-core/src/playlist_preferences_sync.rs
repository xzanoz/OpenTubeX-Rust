//! Playlist preference sync groups, ported from
//! `src/renderer/helpers/playlist-preferences-sync.js`.
//!
//! Caller boundary: storage, the encrypted settings collection, JSON
//! equality of whole entries, and the store dispatch in
//! `applyPlaylistPreferencesSync` stay with the caller. It maps raw
//! playlist fields by type (a boolean field arrives as `Some` only
//! when it is a boolean, the threshold as `Some` only when it is a
//! number) and passes the current time in. This module owns the
//! group definitions, normalization, edit stamping, the entries
//! offered to sync, and the apply/skip/conflict decision.

/// Sync key of the original preference group.
pub const PLAYLIST_PREFERENCES_SYNC_KEY: &str = "playlistPreferences";
/// Sync key of the watched-threshold group. Released versions rewrite
/// `playlistPreferences` entries without fields they do not know, so
/// later preferences sync under their own key and edit time.
pub const PLAYLIST_WATCHED_THRESHOLD_SYNC_KEY: &str = "playlistWatchedThresholds";
/// Sync key of the remove-watched-elsewhere group.
pub const PLAYLIST_WATCHED_ELSEWHERE_SYNC_KEY: &str = "playlistRemoveWatchedElsewhere";
/// Sync key of the audio-only group.
pub const PLAYLIST_AUDIO_ONLY_SYNC_KEY: &str = "playlistAudioOnly";

/// One preference group, in source order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncKey {
    Preferences,
    WatchedThreshold,
    WatchedElsewhere,
    AudioOnly,
}

impl SyncKey {
    /// All groups, in the order `Object.keys(PREFERENCE_GROUPS)` gives.
    pub const ALL: [SyncKey; 4] = [
        SyncKey::Preferences,
        SyncKey::WatchedThreshold,
        SyncKey::WatchedElsewhere,
        SyncKey::AudioOnly,
    ];

    pub fn key(self) -> &'static str {
        match self {
            SyncKey::Preferences => PLAYLIST_PREFERENCES_SYNC_KEY,
            SyncKey::WatchedThreshold => PLAYLIST_WATCHED_THRESHOLD_SYNC_KEY,
            SyncKey::WatchedElsewhere => PLAYLIST_WATCHED_ELSEWHERE_SYNC_KEY,
            SyncKey::AudioOnly => PLAYLIST_AUDIO_ONLY_SYNC_KEY,
        }
    }

    /// The playlist field holding this group's edit time.
    pub fn timestamp_key(self) -> &'static str {
        match self {
            SyncKey::Preferences => "preferencesUpdatedAt",
            SyncKey::WatchedThreshold => "watchedThresholdUpdatedAt",
            SyncKey::WatchedElsewhere => "watchedElsewhereUpdatedAt",
            SyncKey::AudioOnly => "audioOnlyUpdatedAt",
        }
    }

    /// The group for a sync key. An unknown key makes the JavaScript
    /// throw when it reads the group's fields, so it maps to `None`
    /// here and the caller must not proceed.
    pub fn from_key(key: &str) -> Option<SyncKey> {
        SyncKey::ALL.into_iter().find(|group| group.key() == key)
    }
}

/// `PLAYLIST_PREFERENCES_SYNC_KEYS`, in source order.
pub const PLAYLIST_PREFERENCES_SYNC_KEYS: [&str; 4] = [
    PLAYLIST_PREFERENCES_SYNC_KEY,
    PLAYLIST_WATCHED_THRESHOLD_SYNC_KEY,
    PLAYLIST_WATCHED_ELSEWHERE_SYNC_KEY,
    PLAYLIST_AUDIO_ONLY_SYNC_KEY,
];

/// `PLAYLIST_PREFERENCE_TIMESTAMP_KEYS`, in source order.
pub const PLAYLIST_PREFERENCE_TIMESTAMP_KEYS: [&str; 4] = [
    "preferencesUpdatedAt",
    "watchedThresholdUpdatedAt",
    "watchedElsewhereUpdatedAt",
    "audioOnlyUpdatedAt",
];

/// Raw preference fields of one playlist, mapped by type by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawPreferences {
    pub add_videos_to_top: Option<bool>,
    pub shuffle_by_default: Option<bool>,
    pub remove_watched_videos: Option<bool>,
    pub remove_watched_videos_threshold: Option<f64>,
    pub remove_watched_videos_elsewhere: Option<bool>,
    pub audio_only: Option<bool>,
}

/// Normalized preferences of one group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupPreferences {
    Preferences {
        add_videos_to_top: bool,
        shuffle_by_default: bool,
        remove_watched_videos: bool,
    },
    WatchedThreshold {
        /// `None` uses the global watched percentage threshold.
        remove_watched_videos_threshold: Option<i64>,
    },
    WatchedElsewhere {
        remove_watched_videos_elsewhere: bool,
    },
    AudioOnly {
        audio_only: bool,
    },
}

/// `normalizeRemoveWatchedVideosThreshold`: an integer percentage, or
/// `None` for anything else (absent, fractional, out of range, NaN).
pub fn normalize_remove_watched_videos_threshold(value: Option<f64>) -> Option<i64> {
    match value {
        Some(value) if value.fract() == 0.0 && (0.0..=100.0).contains(&value) => Some(value as i64),
        _ => None,
    }
}

/// `normalizePlaylistPreferences` for one group. A boolean preference
/// is on only when it is exactly `true`; an absent playlist gives the
/// defaults.
pub fn normalize_group_preferences(
    playlist: Option<&RawPreferences>,
    sync_key: SyncKey,
) -> GroupPreferences {
    let raw = playlist.copied().unwrap_or_default();
    match sync_key {
        SyncKey::Preferences => GroupPreferences::Preferences {
            add_videos_to_top: raw.add_videos_to_top == Some(true),
            shuffle_by_default: raw.shuffle_by_default == Some(true),
            remove_watched_videos: raw.remove_watched_videos == Some(true),
        },
        SyncKey::WatchedThreshold => GroupPreferences::WatchedThreshold {
            remove_watched_videos_threshold: normalize_remove_watched_videos_threshold(
                raw.remove_watched_videos_threshold,
            ),
        },
        SyncKey::WatchedElsewhere => GroupPreferences::WatchedElsewhere {
            remove_watched_videos_elsewhere: raw.remove_watched_videos_elsewhere == Some(true),
        },
        SyncKey::AudioOnly => GroupPreferences::AudioOnly {
            audio_only: raw.audio_only == Some(true),
        },
    }
}

/// `normalizePlaylistPreferences` without a sync key: every group.
pub fn normalize_all_preferences(playlist: Option<&RawPreferences>) -> [GroupPreferences; 4] {
    SyncKey::ALL.map(|group| normalize_group_preferences(playlist, group))
}

/// Whether a number is a JavaScript safe integer.
pub fn is_safe_integer(value: f64) -> bool {
    value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_991.0
}

/// `getNextPlaylistPreferencesTimestamp`, with `Date.now()` passed in:
/// orders a local edit after the last one this playlist saw, even
/// with clock skew. A previous value that is not a safe integer is
/// ignored.
pub fn next_timestamp(previous: Option<f64>, now: i64) -> i64 {
    match previous {
        Some(previous) if is_safe_integer(previous) => now.max(previous as i64 + 1),
        _ => now,
    }
}

/// A playlist update, edited in place by the JavaScript. The outer
/// `Option` is whether the change set has the field at all; the inner
/// value is its raw value, mapped by type like [`RawPreferences`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PreferenceChanges {
    pub add_videos_to_top: Option<Option<bool>>,
    pub shuffle_by_default: Option<Option<bool>>,
    pub remove_watched_videos: Option<Option<bool>>,
    pub remove_watched_videos_threshold: Option<Option<f64>>,
    pub remove_watched_videos_elsewhere: Option<Option<bool>>,
    pub audio_only: Option<Option<bool>>,
}

fn boolean_edited(change: Option<Option<bool>>, current: Option<bool>, has_current: bool) -> bool {
    match change {
        Some(value) => !has_current || (value == Some(true)) != (current == Some(true)),
        None => false,
    }
}

/// `stampPlaylistPreferenceEdits`: the edit time to stamp on each
/// group `changes` actually edits, in group order. A group is edited
/// when the change set has one of its fields and either there is no
/// current playlist or the normalized value changes; restating the
/// current value does not stamp.
pub fn stamp_preference_edits(
    changes: &PreferenceChanges,
    current: Option<&RawPreferences>,
    now: i64,
    current_timestamps: [Option<f64>; 4],
) -> Vec<(SyncKey, i64)> {
    let raw = current.copied().unwrap_or_default();
    let has_current = current.is_some();
    let edited = [
        boolean_edited(
            changes.add_videos_to_top,
            raw.add_videos_to_top,
            has_current,
        ) || boolean_edited(
            changes.shuffle_by_default,
            raw.shuffle_by_default,
            has_current,
        ) || boolean_edited(
            changes.remove_watched_videos,
            raw.remove_watched_videos,
            has_current,
        ),
        match changes.remove_watched_videos_threshold {
            Some(value) => {
                !has_current
                    || normalize_remove_watched_videos_threshold(value)
                        != normalize_remove_watched_videos_threshold(
                            raw.remove_watched_videos_threshold,
                        )
            }
            None => false,
        },
        boolean_edited(
            changes.remove_watched_videos_elsewhere,
            raw.remove_watched_videos_elsewhere,
            has_current,
        ),
        boolean_edited(changes.audio_only, raw.audio_only, has_current),
    ];
    SyncKey::ALL
        .into_iter()
        .zip(edited)
        .zip(current_timestamps)
        .filter(|((_, edited), _)| *edited)
        .map(|((group, _), previous)| (group, next_timestamp(previous, now)))
        .collect()
}

/// One sync entry: the normalized value and the group's edit time as
/// stored, which may be absent or not a number (`None` inside).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreferencesEntry {
    pub value: GroupPreferences,
    pub updated_at: Option<f64>,
}

/// `getPlaylistPreferencesEntry`. `timestamp` is `None` when the
/// playlist has no such field at all, and `Some(None)` when the field
/// is present but not a number. Untouched playlists use the defaults
/// without needing a sync record; explicit resets are kept so they
/// can overwrite older choices elsewhere.
pub fn preferences_entry(
    playlist: &RawPreferences,
    timestamp: Option<Option<f64>>,
    sync_key: SyncKey,
) -> Option<PreferencesEntry> {
    let value = normalize_group_preferences(Some(playlist), sync_key);
    if timestamp.is_none() && value == normalize_group_preferences(None, sync_key) {
        return None;
    }
    Some(PreferencesEntry {
        value,
        updated_at: timestamp.flatten(),
    })
}

/// One playlist considered for sync, with its group's stored edit time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaylistForSync<'a> {
    pub id: &'a str,
    pub preferences: RawPreferences,
    pub timestamp: Option<Option<f64>>,
}

/// `getPlaylistPreferencesForSync`: entries keyed by the server's
/// playlist ID, for playlists already on the server. Playlists that
/// are not on the server yet sync their preferences once they are.
/// `snapshot` pairs a local ID with its remote ID (`None` when the
/// baseline has none, which falls back to the local ID). As with
/// `Object.fromEntries`, a repeated key keeps its first position and
/// takes the last entry.
pub fn preferences_for_sync(
    playlists: &[PlaylistForSync<'_>],
    snapshot: &[(&str, Option<&str>)],
    sync_key: SyncKey,
) -> Vec<(String, PreferencesEntry)> {
    let mut entries: Vec<(String, PreferencesEntry)> = Vec::new();
    for playlist in playlists {
        let Some((_, remote_id)) = snapshot.iter().find(|(id, _)| *id == playlist.id) else {
            continue;
        };
        let Some(entry) = preferences_entry(&playlist.preferences, playlist.timestamp, sync_key)
        else {
            continue;
        };
        let key = remote_id.unwrap_or(playlist.id).to_string();
        match entries.iter_mut().find(|(existing, _)| *existing == key) {
            Some((_, existing)) => *existing = entry,
            None => entries.push((key, entry)),
        }
    }
    entries
}

/// The kind of the value handed to `applyPlaylistPreferencesSync`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteValueKind {
    Null,
    Array,
    Object,
    Other,
}

/// Whether applying proceeds at all: only a plain object does.
pub fn should_apply_remote_value(kind: RemoteValueKind) -> bool {
    kind == RemoteValueKind::Object
}

/// What applying one remote entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyDecision {
    /// Already applied: same edit time and same normalized value.
    SkipUnchanged,
    /// Dispatch the update, keeping the playlist's own last-updated time.
    Apply,
}

/// Why applying one remote entry fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyError {
    /// `Invalid playlist preferences timestamp`.
    InvalidTimestamp,
    /// The playlist changed after the merge read it, or saving failed;
    /// the caller reports the sync playlist-changed message.
    PlaylistChanged,
}

/// The per-playlist decision inside `applyPlaylistPreferencesSync`,
/// once the remote entry exists and the local playlist was found. An
/// edit made after the merge read the preferences would be
/// overwritten, so a local entry that no longer matches the merged
/// one is a conflict. A failed save is the same conflict; the caller
/// maps it through [`save_outcome`].
pub fn apply_decision(
    remote_updated_at: Option<f64>,
    remote_value: GroupPreferences,
    local_timestamp: Option<f64>,
    local_value: GroupPreferences,
    local_entry: Option<PreferencesEntry>,
    merged_entry: Option<PreferencesEntry>,
) -> Result<ApplyDecision, ApplyError> {
    let updated_at = match remote_updated_at {
        Some(value) if is_safe_integer(value) && value >= 0.0 => value,
        _ => return Err(ApplyError::InvalidTimestamp),
    };
    if local_timestamp == Some(updated_at) && local_value == remote_value {
        return Ok(ApplyDecision::SkipUnchanged);
    }
    if local_entry != merged_entry {
        return Err(ApplyError::PlaylistChanged);
    }
    Ok(ApplyDecision::Apply)
}

/// The result of the caller's `updatePlaylistFromSync` dispatch.
pub fn save_outcome(saved: bool) -> Result<(), ApplyError> {
    if saved {
        Ok(())
    } else {
        Err(ApplyError::PlaylistChanged)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw() -> RawPreferences {
        RawPreferences {
            add_videos_to_top: Some(true),
            shuffle_by_default: Some(false),
            remove_watched_videos: None,
            remove_watched_videos_threshold: Some(50.0),
            remove_watched_videos_elsewhere: Some(true),
            audio_only: Some(true),
        }
    }

    #[test]
    fn keys_and_timestamp_keys_stay_in_source_order() {
        assert_eq!(
            PLAYLIST_PREFERENCES_SYNC_KEYS,
            [
                "playlistPreferences",
                "playlistWatchedThresholds",
                "playlistRemoveWatchedElsewhere",
                "playlistAudioOnly"
            ]
        );
        assert_eq!(
            PLAYLIST_PREFERENCE_TIMESTAMP_KEYS,
            [
                "preferencesUpdatedAt",
                "watchedThresholdUpdatedAt",
                "watchedElsewhereUpdatedAt",
                "audioOnlyUpdatedAt"
            ]
        );
        for group in SyncKey::ALL {
            assert_eq!(SyncKey::from_key(group.key()), Some(group));
        }
        assert_eq!(SyncKey::from_key("playlistPreference"), None);
        assert_eq!(SyncKey::from_key(""), None);
    }

    #[test]
    fn threshold_must_be_an_integer_percentage() {
        assert_eq!(
            normalize_remove_watched_videos_threshold(Some(0.0)),
            Some(0)
        );
        assert_eq!(
            normalize_remove_watched_videos_threshold(Some(100.0)),
            Some(100)
        );
        for invalid in [None, Some(-1.0), Some(101.0), Some(50.5), Some(f64::NAN)] {
            assert_eq!(normalize_remove_watched_videos_threshold(invalid), None);
        }
    }

    #[test]
    fn only_exactly_true_turns_a_boolean_on() {
        let preferences = normalize_group_preferences(Some(&raw()), SyncKey::Preferences);
        assert_eq!(
            preferences,
            GroupPreferences::Preferences {
                add_videos_to_top: true,
                shuffle_by_default: false,
                remove_watched_videos: false,
            }
        );
        assert_eq!(
            normalize_all_preferences(None),
            [
                GroupPreferences::Preferences {
                    add_videos_to_top: false,
                    shuffle_by_default: false,
                    remove_watched_videos: false,
                },
                GroupPreferences::WatchedThreshold {
                    remove_watched_videos_threshold: None,
                },
                GroupPreferences::WatchedElsewhere {
                    remove_watched_videos_elsewhere: false,
                },
                GroupPreferences::AudioOnly { audio_only: false },
            ]
        );
    }

    #[test]
    fn next_timestamp_orders_after_a_skewed_clock() {
        assert_eq!(next_timestamp(None, 1_000), 1_000);
        assert_eq!(next_timestamp(Some(500.0), 1_000), 1_000);
        assert_eq!(next_timestamp(Some(1_500.0), 1_000), 1_501);
        assert_eq!(next_timestamp(Some(1_500.5), 1_000), 1_000);
        assert_eq!(next_timestamp(Some(f64::NAN), 1_000), 1_000);
        assert_eq!(next_timestamp(Some(9_007_199_254_740_992.0), 1_000), 1_000);
    }

    #[test]
    fn stamps_only_groups_whose_normalized_value_changes() {
        let changes = PreferenceChanges {
            add_videos_to_top: Some(Some(true)),
            shuffle_by_default: Some(Some(true)),
            remove_watched_videos_threshold: Some(Some(101.0)),
            ..PreferenceChanges::default()
        };
        // addVideosToTop restates true; the threshold normalizes to
        // null on both sides; only shuffle changed.
        let mut current = raw();
        current.remove_watched_videos_threshold = Some(101.0);
        assert_eq!(
            stamp_preference_edits(
                &changes,
                Some(&current),
                2_000,
                [Some(10.0), None, None, None]
            ),
            vec![(SyncKey::Preferences, 2_000)]
        );
        // Without a current playlist, having the field at all edits.
        assert_eq!(
            stamp_preference_edits(&changes, None, 2_000, [None, Some(3_000.0), None, None]),
            vec![
                (SyncKey::Preferences, 2_000),
                (SyncKey::WatchedThreshold, 3_001),
            ]
        );
        assert!(
            stamp_preference_edits(&PreferenceChanges::default(), None, 2_000, [None; 4])
                .is_empty()
        );
    }

    #[test]
    fn untouched_defaults_need_no_entry_but_resets_do() {
        let defaults = RawPreferences::default();
        assert_eq!(
            preferences_entry(&defaults, None, SyncKey::Preferences),
            None
        );
        // A stored edit time keeps even the defaults, as an explicit reset.
        let reset = preferences_entry(&defaults, Some(Some(42.0)), SyncKey::Preferences);
        assert_eq!(reset.map(|entry| entry.updated_at), Some(Some(42.0)));
        // Present but not a number also keeps the entry.
        assert!(preferences_entry(&defaults, Some(None), SyncKey::AudioOnly).is_some());
        assert!(preferences_entry(&raw(), None, SyncKey::AudioOnly).is_some());
    }

    #[test]
    fn for_sync_skips_unsynced_and_untouched_playlists() {
        let playlists = [
            PlaylistForSync {
                id: "a",
                preferences: raw(),
                timestamp: None,
            },
            PlaylistForSync {
                id: "b",
                preferences: raw(),
                timestamp: None,
            },
            PlaylistForSync {
                id: "c",
                preferences: RawPreferences::default(),
                timestamp: None,
            },
            PlaylistForSync {
                id: "d",
                preferences: raw(),
                timestamp: Some(Some(7.0)),
            },
        ];
        let snapshot = [("a", Some("remote-a")), ("c", None), ("d", None)];
        let entries = preferences_for_sync(&playlists, &snapshot, SyncKey::AudioOnly);
        let keys: Vec<&str> = entries.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["remote-a", "d"]);
    }

    #[test]
    fn apply_decision_validates_skips_and_detects_conflicts() {
        let value = GroupPreferences::AudioOnly { audio_only: true };
        let entry = PreferencesEntry {
            value,
            updated_at: Some(5.0),
        };
        for invalid in [None, Some(-1.0), Some(1.5), Some(f64::NAN)] {
            assert_eq!(
                apply_decision(invalid, value, None, value, None, None),
                Err(ApplyError::InvalidTimestamp)
            );
        }
        assert_eq!(
            apply_decision(Some(5.0), value, Some(5.0), value, Some(entry), None),
            Ok(ApplyDecision::SkipUnchanged)
        );
        assert_eq!(
            apply_decision(Some(6.0), value, Some(5.0), value, Some(entry), None),
            Err(ApplyError::PlaylistChanged)
        );
        assert_eq!(
            apply_decision(Some(6.0), value, Some(5.0), value, Some(entry), Some(entry)),
            Ok(ApplyDecision::Apply)
        );
        assert_eq!(save_outcome(true), Ok(()));
        assert_eq!(save_outcome(false), Err(ApplyError::PlaylistChanged));
        assert!(should_apply_remote_value(RemoteValueKind::Object));
        for kind in [
            RemoteValueKind::Null,
            RemoteValueKind::Array,
            RemoteValueKind::Other,
        ] {
            assert!(!should_apply_remote_value(kind));
        }
    }
}
