//! Sync data scopes, ported from
//! `src/renderer/helpers/sync-data-scope.js`.
//!
//! Caller boundary: the caller owns the sync itself, the snapshot
//! storage, and the profile-switch load promise. It passes capabilities,
//! profile IDs, deletion-mark keys, and snapshot maps in, and applies
//! what this module returns. The small pieces of
//! `profileDatastoreNames.js`, `sync-collections.js`, and
//! `sync-deletions.js` this file depends on are reproduced here so the
//! module stands alone; JSON values inside a snapshot stay opaque.

use std::collections::BTreeMap;

/// Collections a separate profile keeps for itself (`scoped: true` in
/// `sync-collections.js`), in merge order.
pub const SCOPED_SYNC_COLLECTIONS: [&str; 9] = [
    "subscriptions",
    "playlists",
    "playlistBookmarks",
    "history",
    "seenPosts",
    "seenVideos",
    "watchStats",
    "searchHistory",
    "commentPins",
];

/// Deletion lists and whether their collection is scoped, from the
/// `deletionLists` of `sync-collections.js`. Nested lists belong to
/// their parent collection.
const DELETION_LISTS: [(&str, bool); 8] = [
    ("subscriptions", true),
    ("playlists", true),
    ("playlistVideos", true),
    ("playlistBookmarks", true),
    ("history", true),
    ("profiles", false),
    ("profileChannels", false),
    ("separateProfiles", false),
];

/// `supportsSeparateProfiles`: servers that report 1 lack a separate
/// profile's saved playlists and seen videos and posts. The caller
/// passes `Number(capabilities?.separate_profiles)`; a missing or
/// non-numeric value arrives as `None` or NaN, both of which fail.
pub fn supports_separate_profiles(separate_profiles: Option<f64>) -> bool {
    separate_profiles.is_some_and(|value| value >= 2.0)
}

/// A profile ID that cannot name a separate profile's datastores: the
/// JavaScript throws a `TypeError('Invalid profile ID')`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidProfileId;

/// `profileDatastorePrefix` without the `profile-` part: the ID's UTF-8
/// bytes as hex. IDs are 1 to 64 UTF-16 code units and at most 64 UTF-8
/// bytes, which the sync server and file systems limit.
fn scope_hex(profile_id: &str) -> Result<String, InvalidProfileId> {
    let utf16_len = profile_id.encode_utf16().count();
    if utf16_len == 0 || utf16_len > 64 || profile_id.len() > 64 {
        return Err(InvalidProfileId);
    }
    Ok(profile_id.bytes().fold(String::new(), |mut hex, byte| {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
        hex
    }))
}

/// `syncScopeKey`: the scope part of a separate profile's server
/// collection names, or `None` for the shared data.
pub fn sync_scope_key(profile_id: Option<&str>) -> Option<Result<String, InvalidProfileId>> {
    profile_id.map(scope_hex)
}

/// `scopedSyncCollection`: the server name of a collection in a data
/// scope.
pub fn scoped_sync_collection(collection: &str, scope_key: Option<&str>) -> String {
    match scope_key {
        Some(scope) if SCOPED_SYNC_COLLECTIONS.contains(&collection) => {
            format!("{collection}.{scope}")
        }
        _ => collection.to_string(),
    }
}

/// `isScopedSyncDeletionKey`: whether a deletion list belongs to a data
/// scope rather than to the data every profile shares. The list is the
/// part of the key before the first `:`.
pub fn is_scoped_sync_deletion_key(key: &str) -> bool {
    let list = key.split(':').next().unwrap_or(key);
    DELETION_LISTS
        .iter()
        .any(|(name, scoped)| *name == list && *scoped)
}

fn json_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out
}

/// `syncDeletionListKey` from `sync-deletions.js`: the deletion key,
/// and for a separate profile's data also the profile, as the JSON
/// array `JSON.stringify([dataScope, key])` produces.
pub fn sync_deletion_list_key(key: &str, data_scope: Option<&str>) -> String {
    match data_scope {
        None => key.to_string(),
        Some(scope) => format!("[\"{}\",\"{}\"]", json_escape(scope), json_escape(key)),
    }
}

/// Parses one JSON string starting at the opening quote, returning the
/// value and the rest. Only what `JSON.parse` accepts for a string.
fn parse_json_string(input: &str) -> Option<(String, &str)> {
    let mut chars = input.strip_prefix('"')?.char_indices();
    let mut out = String::new();
    while let Some((index, ch)) = chars.next() {
        match ch {
            '"' => return Some((out, &input[index + 2..])),
            '\\' => {
                let (_, esc) = chars.next()?;
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{08}'),
                    'f' => out.push('\u{0c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let hex = |chars: &mut std::str::CharIndices<'_>| -> Option<u32> {
                            let mut value = 0u32;
                            for _ in 0..4 {
                                value = value * 16 + chars.next()?.1.to_digit(16)?;
                            }
                            Some(value)
                        };
                        let first = hex(&mut chars)?;
                        if (0xd800..0xdc00).contains(&first) {
                            // A high surrogate must pair with a low one;
                            // JSON.parse keeps unpaired ones, which a
                            // Rust string cannot hold, so they fail.
                            let (_, slash) = chars.next()?;
                            let (_, u) = chars.next()?;
                            if slash != '\\' || u != 'u' {
                                return None;
                            }
                            let second = hex(&mut chars)?;
                            if !(0xdc00..0xe000).contains(&second) {
                                return None;
                            }
                            let code = 0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00);
                            out.push(char::from_u32(code)?);
                        } else {
                            out.push(char::from_u32(first)?);
                        }
                    }
                    _ => return None,
                }
            }
            ch if (ch as u32) < 0x20 => return None,
            ch => out.push(ch),
        }
    }
    None
}

/// `parseSyncDeletionListKey` from `sync-deletions.js`: the data scope
/// and the deletion key, or `None` for an invalid key. Deletion keys
/// start with their collection's name, never with a bracket.
pub fn parse_sync_deletion_list_key(list_key: &str) -> Option<(Option<String>, String)> {
    if !list_key.starts_with('[') {
        return Some((None, list_key.to_string()));
    }
    let rest = list_key[1..].trim_start_matches([' ', '\t', '\n', '\r']);
    let (scope, rest) = parse_json_string(rest)?;
    let rest = rest
        .trim_start_matches([' ', '\t', '\n', '\r'])
        .strip_prefix(',')?
        .trim_start_matches([' ', '\t', '\n', '\r']);
    let (key, rest) = parse_json_string(rest)?;
    let rest = rest.trim_start_matches([' ', '\t', '\n', '\r']);
    if rest != "]" {
        return None;
    }
    Some((Some(scope), key))
}

/// `toSharedSyncDeletionMarks`, on the marks' keys: adds the separate
/// profile to the keys of its lists' deletion marks. Devices share the
/// marks of every profile in one collection, so they apply each mark
/// only to the lists of the profile that made it. The caller keeps the
/// marks' other fields beside these keys.
pub fn to_shared_sync_deletion_keys(keys: &[String], data_scope: Option<&str>) -> Vec<String> {
    match data_scope {
        None => keys.to_vec(),
        Some(scope) => keys
            .iter()
            .map(|key| {
                if is_scoped_sync_deletion_key(key) {
                    sync_deletion_list_key(key, Some(scope))
                } else {
                    key.clone()
                }
            })
            .collect(),
    }
}

/// `fromSharedSyncDeletionMarks`, on the marks' keys: the shared
/// deletion marks of the lists a sync merges. Aligned with the input;
/// `None` drops that mark. A list the profiles share takes no marks of
/// a separate profile's lists.
pub fn from_shared_sync_deletion_keys(
    keys: &[String],
    data_scope: Option<&str>,
) -> Vec<Option<String>> {
    keys.iter()
        .map(|key| {
            let (scope, key) = parse_sync_deletion_list_key(key)?;
            let expected = if is_scoped_sync_deletion_key(&key) {
                data_scope
            } else {
                None
            };
            (scope.as_deref() == expected).then_some(key)
        })
        .collect()
}

/// A sync snapshot: baselines by collection, with separate profiles'
/// scoped baselines under `scopes`. Values stay opaque to this module.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncSnapshot<V> {
    pub entries: BTreeMap<String, V>,
    pub scopes: BTreeMap<String, BTreeMap<String, V>>,
}

/// `readScopedSnapshot`: the sync baselines a sync in a data scope
/// merges against: the shared ones, with the scoped collections of
/// that scope.
pub fn read_scoped_snapshot<V: Clone>(
    snapshot: &SyncSnapshot<V>,
    scope_key: Option<&str>,
) -> BTreeMap<String, V> {
    let mut view = snapshot.entries.clone();
    if let Some(scope_key) = scope_key {
        let scoped = snapshot.scopes.get(scope_key);
        for collection in SCOPED_SYNC_COLLECTIONS {
            match scoped.and_then(|scoped| scoped.get(collection)) {
                Some(value) => {
                    view.insert(collection.to_string(), value.clone());
                }
                None => {
                    view.remove(collection);
                }
            }
        }
    }
    view
}

/// `writeScopedSnapshot`: stores the baselines of a sync in a data
/// scope, keeping the scoped baselines of `saved` that the sync did
/// not merge.
pub fn write_scoped_snapshot<V: Clone>(
    saved: &SyncSnapshot<V>,
    view: &BTreeMap<String, V>,
    scope_key: Option<&str>,
) -> SyncSnapshot<V> {
    let Some(scope_key) = scope_key else {
        return SyncSnapshot {
            entries: view.clone(),
            scopes: BTreeMap::new(),
        };
    };
    let mut stored = view.clone();
    let mut scoped = BTreeMap::new();
    for collection in SCOPED_SYNC_COLLECTIONS {
        if let Some(value) = view.get(collection) {
            scoped.insert(collection.to_string(), value.clone());
        }
        match saved.entries.get(collection) {
            Some(value) => {
                stored.insert(collection.to_string(), value.clone());
            }
            None => {
                stored.remove(collection);
            }
        }
    }
    let mut scopes = saved.scopes.clone();
    if scoped.is_empty() {
        scopes.remove(scope_key);
    } else {
        scopes.insert(scope_key.to_string(), scoped);
    }
    SyncSnapshot {
        entries: stored,
        scopes,
    }
}

/// `trackDataScopeLoad` / `dataScopeLoading`: records the load of the
/// data a profile switch shows, during which the store still holds the
/// previous profile's data. The caller owns the load itself and reports
/// its finish with the token `begin` returned; only the latest load
/// clears the record, as only the tracked promise clears `loading`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DataScopeLoadTracker {
    loading: Option<u64>,
    next_token: u64,
}

impl DataScopeLoadTracker {
    pub fn begin(&mut self) -> u64 {
        self.next_token += 1;
        self.loading = Some(self.next_token);
        self.next_token
    }

    pub fn finish(&mut self, token: u64) {
        if self.loading == Some(token) {
            self.loading = None;
        }
    }

    /// The load in flight, or `None` when the store shows the active
    /// profile's data.
    pub fn loading(&self) -> Option<u64> {
        self.loading
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn separate_profiles_needs_two() {
        assert!(!supports_separate_profiles(None));
        assert!(!supports_separate_profiles(Some(f64::NAN)));
        assert!(!supports_separate_profiles(Some(1.0)));
        assert!(supports_separate_profiles(Some(2.0)));
        assert!(supports_separate_profiles(Some(3.5)));
    }

    #[test]
    fn scope_key_hex_and_limits() {
        assert_eq!(sync_scope_key(None), None);
        assert_eq!(sync_scope_key(Some("ab")), Some(Ok("6162".to_string())));
        assert_eq!(sync_scope_key(Some("é")), Some(Ok("c3a9".to_string())));
        assert_eq!(sync_scope_key(Some("")), Some(Err(InvalidProfileId)));
        // 33 two-byte characters: 33 UTF-16 units but 66 UTF-8 bytes.
        assert_eq!(
            sync_scope_key(Some(&"é".repeat(33))),
            Some(Err(InvalidProfileId))
        );
        assert!(sync_scope_key(Some(&"a".repeat(64))).unwrap().is_ok());
        assert_eq!(
            sync_scope_key(Some(&"a".repeat(65))),
            Some(Err(InvalidProfileId))
        );
    }

    #[test]
    fn scoped_collection_names() {
        assert_eq!(
            scoped_sync_collection("history", Some("6162")),
            "history.6162"
        );
        assert_eq!(scoped_sync_collection("history", None), "history");
        assert_eq!(scoped_sync_collection("settings", Some("6162")), "settings");
        assert_eq!(scoped_sync_collection("", Some("6162")), "");
    }

    #[test]
    fn scoped_deletion_keys() {
        assert!(is_scoped_sync_deletion_key("history"));
        assert!(is_scoped_sync_deletion_key("playlistVideos:pl1"));
        assert!(!is_scoped_sync_deletion_key("profiles"));
        assert!(!is_scoped_sync_deletion_key("profileChannels:p1"));
        assert!(!is_scoped_sync_deletion_key("unknown:x"));
        assert!(!is_scoped_sync_deletion_key(""));
    }

    #[test]
    fn deletion_list_key_round_trip() {
        assert_eq!(sync_deletion_list_key("history", None), "history");
        let key = sync_deletion_list_key("playlistVideos:a\"b\\c\n", Some("6162"));
        assert_eq!(key, "[\"6162\",\"playlistVideos:a\\\"b\\\\c\\n\"]");
        assert_eq!(
            parse_sync_deletion_list_key(&key),
            Some((
                Some("6162".to_string()),
                "playlistVideos:a\"b\\c\n".to_string()
            ))
        );
        assert_eq!(
            parse_sync_deletion_list_key("history"),
            Some((None, "history".to_string()))
        );
        assert_eq!(
            parse_sync_deletion_list_key("[ \"6162\" , \"history\" ]"),
            Some((Some("6162".to_string()), "history".to_string()))
        );
        assert_eq!(
            parse_sync_deletion_list_key("[\"\\u0061\\ud83d\\ude00\",\"history\"]"),
            Some((Some("a\u{1f600}".to_string()), "history".to_string()))
        );
        for invalid in [
            "[",
            "[]",
            "[\"a\"]",
            "[\"a\",\"b\",\"c\"]",
            "[1,\"b\"]",
            "[\"a\",\"b\"]extra",
            "[\"a\" \"b\"]",
            "[\"\\ud83d\",\"b\"]",
        ] {
            assert_eq!(parse_sync_deletion_list_key(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn shared_deletion_marks_both_ways() {
        let keys = strings(&["history", "profiles", "playlistVideos:pl1"]);
        assert_eq!(to_shared_sync_deletion_keys(&keys, None), keys);
        let shared = to_shared_sync_deletion_keys(&keys, Some("6162"));
        assert_eq!(
            shared,
            strings(&[
                "[\"6162\",\"history\"]",
                "profiles",
                "[\"6162\",\"playlistVideos:pl1\"]"
            ])
        );
        assert_eq!(
            from_shared_sync_deletion_keys(&shared, Some("6162")),
            vec![
                Some("history".to_string()),
                Some("profiles".to_string()),
                Some("playlistVideos:pl1".to_string()),
            ]
        );
        // Another profile's scoped marks and scoped marks in the shared
        // sync are dropped; a shared list's scoped mark is dropped too.
        assert_eq!(
            from_shared_sync_deletion_keys(&shared, Some("6364")),
            vec![None, Some("profiles".to_string()), None]
        );
        assert_eq!(
            from_shared_sync_deletion_keys(&shared, None),
            vec![None, Some("profiles".to_string()), None]
        );
        assert_eq!(
            from_shared_sync_deletion_keys(
                &strings(&["[\"6162\",\"profiles\"]", "[bad"]),
                Some("6162")
            ),
            vec![None, None]
        );
    }

    fn snapshot() -> SyncSnapshot<i32> {
        SyncSnapshot {
            entries: BTreeMap::from([("history".to_string(), 1), ("settings".to_string(), 2)]),
            scopes: BTreeMap::from([(
                "6162".to_string(),
                BTreeMap::from([("playlists".to_string(), 3)]),
            )]),
        }
    }

    #[test]
    fn reading_scoped_snapshot() {
        let saved = snapshot();
        assert_eq!(read_scoped_snapshot(&saved, None), saved.entries);
        let view = read_scoped_snapshot(&saved, Some("6162"));
        // Shared history is hidden, the scope's playlists show.
        assert_eq!(
            view,
            BTreeMap::from([("settings".to_string(), 2), ("playlists".to_string(), 3)])
        );
        let view = read_scoped_snapshot(&saved, Some("unknown"));
        assert_eq!(view, BTreeMap::from([("settings".to_string(), 2)]));
    }

    #[test]
    fn writing_scoped_snapshot() {
        let saved = snapshot();
        let view = BTreeMap::from([("history".to_string(), 10), ("settings".to_string(), 20)]);
        let stored = write_scoped_snapshot(&saved, &view, Some("6162"));
        // The shared history baseline is restored, settings update, and
        // the scope keeps only what the sync merged.
        assert_eq!(
            stored.entries,
            BTreeMap::from([("history".to_string(), 1), ("settings".to_string(), 20)])
        );
        assert_eq!(
            stored.scopes["6162"],
            BTreeMap::from([("history".to_string(), 10)])
        );
        // An empty scoped view removes the scope entirely.
        let stored = write_scoped_snapshot(&saved, &BTreeMap::new(), Some("6162"));
        assert!(stored.scopes.is_empty());
        assert_eq!(stored.entries, BTreeMap::from([("history".to_string(), 1)]));
        // No scope: the view is stored as-is, without scopes.
        let stored = write_scoped_snapshot(&saved, &view, None);
        assert_eq!(stored.entries, view);
        assert!(stored.scopes.is_empty());
    }

    #[test]
    fn load_tracker_only_latest_clears() {
        let mut tracker = DataScopeLoadTracker::default();
        assert_eq!(tracker.loading(), None);
        let first = tracker.begin();
        let second = tracker.begin();
        tracker.finish(first);
        assert_eq!(tracker.loading(), Some(second));
        tracker.finish(second);
        assert_eq!(tracker.loading(), None);
        tracker.finish(second);
        assert_eq!(tracker.loading(), None);
    }
}
