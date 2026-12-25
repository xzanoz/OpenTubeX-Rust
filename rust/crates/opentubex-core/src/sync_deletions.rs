//! Pure core of `src/renderer/helpers/sync-deletions.js`: deletion keys,
//! confirm/keep decisions, shared deletion marks, and mark ID translation.
//!
//! Caller boundary: storage persistence and cross-window reloads, the
//! store walk that lists synced IDs, Vue reactivity, and which collections
//! use server IDs stay with the caller. No JS unit test was mirrored;
//! tests follow the source rules.

use std::collections::{BTreeMap, BTreeSet};

pub const STORAGE_KEY: &str = "opentubex.sync-deletion-decisions";
pub const UNSENT_MARKS_STORAGE_KEY: &str = "opentubex.sync-deletion-marks-unsent";
/// The encrypted collection sharing confirmed deletions between devices.
pub const MARKS_COLLECTION: &str = "syncDeletions";
/// Every device that syncs within this time sees a deletion without asking.
pub const MARK_MAX_AGE_MS: f64 = 30.0 * 24.0 * 60.0 * 60.0 * 1000.0;

/// The key of a synced ID list, as used by the ID merge.
pub fn sync_deletion_key(collection: &str, scope: Option<&str>) -> String {
    match scope {
        None => collection.to_string(),
        Some(scope) => format!("{collection}:{scope}"),
    }
}

/// The key deletions are recorded under: the deletion key, and for a
/// separate profile's data also the profile, as a JSON pair.
pub fn sync_deletion_list_key(key: &str, data_scope: Option<&str>) -> String {
    match data_scope {
        None => key.to_string(),
        Some(scope) => format!("[{},{}]", json_string(scope), json_string(key)),
    }
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// Parse a list key into (data scope, deletion key); `None` when invalid.
/// Deletion keys start with their collection's name, never a bracket.
pub fn parse_sync_deletion_list_key(list_key: &str) -> Option<(Option<String>, String)> {
    if !list_key.starts_with('[') {
        return Some((None, list_key.to_string()));
    }
    let (scope, rest) = parse_json_string(list_key[1..].trim_start())?;
    let rest = rest.trim_start().strip_prefix(',')?.trim_start();
    let (key, rest) = parse_json_string(rest)?;
    if rest.trim() == "]" {
        Some((Some(scope), key))
    } else {
        None
    }
}

fn parse_json_string(input: &str) -> Option<(String, &str)> {
    let mut chars = input.char_indices();
    if chars.next()?.1 != '"' {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    let mut chars = chars.peekable();
    while let Some((index, ch)) = chars.next() {
        if escaped {
            match ch {
                'u' => {
                    let read_hex = |chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>| {
                        let mut value = 0u32;
                        for _ in 0..4 {
                            value = value * 16 + chars.next()?.1.to_digit(16)?;
                        }
                        Some(value)
                    };
                    let first = read_hex(&mut chars)?;
                    let code = if (0xD800..0xDC00).contains(&first) {
                        // High surrogate: require a following \uXXXX low surrogate.
                        if chars.next()?.1 != '\\' || chars.next()?.1 != 'u' {
                            return None;
                        }
                        let second = read_hex(&mut chars)?;
                        if !(0xDC00..0xE000).contains(&second) {
                            return None;
                        }
                        0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                    } else {
                        first
                    };
                    out.push(char::from_u32(code)?);
                }
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                _ => return None,
            }
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some((out, &input[index + 1..]));
        } else {
            out.push(ch);
        }
    }
    None
}

/// Deletions sync applies or undoes without asking, for one list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Decision {
    pub confirmed: BTreeSet<String>,
    pub kept: BTreeSet<String>,
    /// Deletions other devices confirmed, for items missing on the server.
    pub remote: BTreeSet<String>,
}

/// All recorded decisions, by list key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Decisions {
    pub by_list_key: BTreeMap<String, Decision>,
}

impl Decisions {
    pub fn confirm<'a>(&mut self, key: &str, ids: impl IntoIterator<Item = &'a str>) {
        let entry = self.by_list_key.entry(key.to_string()).or_default();
        for id in ids {
            entry.kept.remove(id);
            entry.confirmed.insert(id.to_string());
        }
    }

    pub fn keep<'a>(&mut self, key: &str, ids: impl IntoIterator<Item = &'a str>) {
        let entry = self.by_list_key.entry(key.to_string()).or_default();
        for id in ids {
            entry.confirmed.remove(id);
            entry.kept.insert(id.to_string());
        }
    }

    /// A copy for one sync: one data scope's decisions, by deletion key.
    pub fn snapshot(&self, data_scope: Option<&str>) -> BTreeMap<String, Decision> {
        self.by_list_key
            .iter()
            .filter_map(|(list_key, decision)| {
                let (scope, key) = parse_sync_deletion_list_key(list_key)?;
                (scope.as_deref() == data_scope).then(|| (key, decision.clone()))
            })
            .collect()
    }

    /// Forget the decisions a successful sync applied; decisions made
    /// while it ran stay for the next sync.
    pub fn release(&mut self, applied: &BTreeMap<String, Decision>, data_scope: Option<&str>) {
        for (key, decision) in applied {
            let list_key = sync_deletion_list_key(key, data_scope);
            let empty = match self.by_list_key.get_mut(&list_key) {
                None => continue,
                Some(value) => {
                    for id in &decision.confirmed {
                        value.confirmed.remove(id);
                    }
                    for id in &decision.kept {
                        value.kept.remove(id);
                    }
                    value.confirmed.is_empty() && value.kept.is_empty()
                }
            };
            if empty {
                self.by_list_key.remove(&list_key);
            }
        }
    }

    pub fn clear(&mut self) {
        self.by_list_key.clear();
    }
}

/// The ID-list family a user action can shrink, if any.
pub fn deletion_action_family(action: &str) -> Option<&'static str> {
    Some(match action {
        "removeFromHistory" | "removeHistoryOlderThan" | "removeAllHistory" => "history",
        "removeVideo" | "removeVideos" | "removeAllVideos" | "removePlaylist"
        | "removePlaylists" | "removeAllPlaylists" | "updatePlaylist" => "playlists",
        "removePlaylistBookmark" => "playlistBookmarks",
        "removeChannelFromProfiles" | "updateProfile" | "removeProfile" => "profiles",
        _ => return None,
    })
}

/// Lists of the active data scope, unlike profiles and bookmarks, which
/// hold every profile's.
pub fn is_scoped_family(family: &str) -> bool {
    matches!(family, "history" | "playlists")
}

/// A shared deletion mark: the list, when uploaded, and the deleted IDs.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub key: String,
    pub at: f64,
    pub ids: Vec<String>,
}

/// The valid marks that have not expired.
pub fn read_marks(marks: &[Mark], now: f64) -> Vec<Mark> {
    marks
        .iter()
        .filter(|mark| {
            mark.at.is_finite()
                && mark.at - now <= MARK_MAX_AGE_MS
                && now - mark.at < MARK_MAX_AGE_MS
        })
        .cloned()
        .collect()
}

/// Add the deletions other devices confirmed to one sync's decisions.
pub fn with_remote_deletions(
    decisions: &BTreeMap<String, Decision>,
    marks: &[Mark],
) -> BTreeMap<String, Decision> {
    let mut result = decisions.clone();
    for mark in marks {
        result
            .entry(mark.key.clone())
            .or_default()
            .remote
            .extend(mark.ids.iter().cloned());
    }
    result
}

/// Add this device's confirmed deletions to the shared marks; `None`
/// when there is nothing to add. A new mark replaces older ones of the
/// same items, so they expire later.
pub fn add_marks(
    marks: &[Mark],
    decisions: &BTreeMap<String, Decision>,
    include_key: impl Fn(&str) -> bool,
    now: f64,
) -> Option<Vec<Mark>> {
    let added: Vec<Mark> = decisions
        .iter()
        .filter(|(key, decision)| include_key(key) && !decision.confirmed.is_empty())
        .map(|(key, decision)| Mark {
            key: key.clone(),
            at: now,
            ids: decision.confirmed.iter().cloned().collect(),
        })
        .collect();
    if added.is_empty() {
        return None;
    }
    let added_ids: BTreeMap<&str, &BTreeSet<String>> = decisions
        .iter()
        .filter(|(key, decision)| include_key(key) && !decision.confirmed.is_empty())
        .map(|(key, decision)| (key.as_str(), &decision.confirmed))
        .collect();
    let mut kept: Vec<Mark> = marks
        .iter()
        .map(|mark| Mark {
            key: mark.key.clone(),
            at: mark.at,
            ids: mark
                .ids
                .iter()
                .filter(|id| {
                    !added_ids
                        .get(mark.key.as_str())
                        .is_some_and(|ids| ids.contains(*id))
                })
                .cloned()
                .collect(),
        })
        .filter(|mark| !mark.ids.is_empty())
        .collect();
    kept.extend(added);
    Some(kept)
}

/// Translate playlist/profile IDs in marks between this device's and the
/// server's. `id_maps` holds, per owner collection, local-to-remote ID
/// pairs that differ; only scoped keys translate their scope, unscoped
/// keys translate their IDs, as in JS.
pub fn translate_marks(
    marks: &[Mark],
    owner_of: impl Fn(&str) -> Option<String>,
    id_maps: &BTreeMap<String, BTreeMap<String, String>>,
    to_server: bool,
) -> Vec<Mark> {
    marks
        .iter()
        .map(|mark| {
            let (collection, scope) = match mark.key.split_once(':') {
                Some((collection, scope)) => (collection, Some(scope)),
                None => (mark.key.as_str(), None),
            };
            let Some(owner) = owner_of(collection) else {
                return mark.clone();
            };
            let Some(pairs) = id_maps.get(&owner) else {
                return mark.clone();
            };
            let translate = |id: &str| -> String {
                if to_server {
                    pairs.get(id).cloned().unwrap_or_else(|| id.to_string())
                } else {
                    pairs
                        .iter()
                        .find(|(_, remote)| remote.as_str() == id)
                        .map_or_else(|| id.to_string(), |(local, _)| local.clone())
                }
            };
            match scope {
                None => Mark {
                    ids: mark.ids.iter().map(|id| translate(id)).collect(),
                    ..mark.clone()
                },
                Some(scope) => Mark {
                    key: sync_deletion_key(collection, Some(&translate(scope))),
                    ..mark.clone()
                },
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip() {
        assert_eq!(sync_deletion_key("history", None), "history");
        assert_eq!(
            sync_deletion_key("playlistVideos", Some("p1")),
            "playlistVideos:p1"
        );
        let list_key = sync_deletion_list_key("history", Some("profile\"1"));
        assert_eq!(
            parse_sync_deletion_list_key(&list_key),
            Some((Some("profile\"1".to_string()), "history".to_string()))
        );
        assert_eq!(
            parse_sync_deletion_list_key("history"),
            Some((None, "history".to_string()))
        );
        assert_eq!(parse_sync_deletion_list_key("[1,2]"), None);
        assert_eq!(parse_sync_deletion_list_key("[\"a\""), None);
    }

    #[test]
    fn confirm_keep_snapshot_release() {
        let mut decisions = Decisions::default();
        decisions.confirm("history", ["a", "b"]);
        decisions.keep("history", ["b"]);
        let scoped = sync_deletion_list_key("history", Some("p1"));
        decisions.confirm(&scoped, ["c"]);
        let snapshot = decisions.snapshot(None);
        assert_eq!(snapshot.len(), 1);
        assert!(snapshot["history"].confirmed.contains("a"));
        assert!(snapshot["history"].kept.contains("b"));
        decisions.release(&snapshot, None);
        assert!(decisions.snapshot(None).is_empty());
        assert_eq!(decisions.snapshot(Some("p1")).len(), 1);
    }

    #[test]
    fn action_families() {
        assert_eq!(deletion_action_family("removeAllHistory"), Some("history"));
        assert_eq!(deletion_action_family("updatePlaylist"), Some("playlists"));
        assert_eq!(deletion_action_family("removeProfile"), Some("profiles"));
        assert_eq!(deletion_action_family("playVideo"), None);
        assert!(is_scoped_family("playlists"));
        assert!(!is_scoped_family("profiles"));
    }

    #[test]
    fn marks_expire_and_merge() {
        let now = MARK_MAX_AGE_MS + 1000.0;
        let marks = vec![
            Mark {
                key: "history".to_string(),
                at: 0.0,
                ids: vec!["old".to_string()],
            },
            Mark {
                key: "history".to_string(),
                at: now - 10.0,
                ids: vec!["a".to_string(), "b".to_string()],
            },
        ];
        assert_eq!(read_marks(&marks, now).len(), 1);
        let mut decisions = BTreeMap::new();
        decisions.insert(
            "history".to_string(),
            Decision {
                confirmed: ["a".to_string()].into_iter().collect(),
                ..Decision::default()
            },
        );
        let added = add_marks(&marks[1..], &decisions, |_| true, now).unwrap();
        // The older mark keeps only b; the new mark carries a at `now`.
        assert_eq!(added.len(), 2);
        assert_eq!(added[0].ids, ["b"]);
        assert_eq!(added[1].at, now);
        assert!(add_marks(&[], &BTreeMap::new(), |_| true, now).is_none());
        let with_remote = with_remote_deletions(&BTreeMap::new(), &marks[1..]);
        assert_eq!(with_remote["history"].remote.len(), 2);
    }

    #[test]
    fn translate_scoped_and_unscoped() {
        let mut pairs = BTreeMap::new();
        pairs.insert("local1".to_string(), "remote1".to_string());
        let mut maps = BTreeMap::new();
        maps.insert("playlists".to_string(), pairs);
        let marks = vec![
            Mark {
                key: "playlistVideos:local1".to_string(),
                at: 1.0,
                ids: vec!["v".to_string()],
            },
            Mark {
                key: "playlists".to_string(),
                at: 1.0,
                ids: vec!["local1".to_string()],
            },
            Mark {
                key: "history".to_string(),
                at: 1.0,
                ids: vec!["local1".to_string()],
            },
        ];
        let owner = |collection: &str| match collection {
            "playlistVideos" | "playlists" => Some("playlists".to_string()),
            _ => None,
        };
        let translated = translate_marks(&marks, owner, &maps, true);
        assert_eq!(translated[0].key, "playlistVideos:remote1");
        assert_eq!(translated[1].ids, ["remote1"]);
        assert_eq!(translated[2].ids, ["local1"]);
        let back = translate_marks(&translated, owner, &maps, false);
        assert_eq!(back[0].key, "playlistVideos:local1");
    }
}
