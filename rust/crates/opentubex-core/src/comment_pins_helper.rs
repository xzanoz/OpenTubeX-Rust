//! Port of the pure logic of `src/renderer/helpers/commentPins.js`.
//!
//! Caller boundary: loading, saving, change events, profile removal, and the
//! legacy-storage migration itself are datastore/async work and stay with the
//! caller, as does snapshot sanitizing (`createCommentPinSnapshot` delegates
//! to `commentPins.js`, ported as `comment_pins`). What is ported here is
//! the storage-key and reply-marker formats, the merge of persisted snapshots
//! into the live comment list, the pins view of a normalized record, and the
//! grouping of legacy records by data scope that the migration performs
//! before handing each group to the datastore. `isValidSeparateProfileId`
//! from `src/datastores/profileDatastoreNames.js` is inlined.

use std::collections::HashSet;

/// Where versions before the datastore kept every profile's pins.
pub const LEGACY_STORAGE_KEY: &str = "opentubex-comment-pins";

const REPLY_PIN_MARKER_PREFIX: &str = "opentubex-reply-pin:";

/// JS `encodeURIComponent`, as used by the reply-pin marker.
fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub fn get_comment_pin_storage_key(profile_id: &str, content_id: &str, is_post: bool) -> String {
    format!(
        "{profile_id}:{}:{content_id}",
        if is_post { "post" } else { "video" }
    )
}

pub fn get_comment_reply_pin_marker(root_comment_id: &str, reply_id: &str) -> String {
    format!(
        "{REPLY_PIN_MARKER_PREFIX}{}:{}",
        encode_uri_component(root_comment_id),
        encode_uri_component(reply_id)
    )
}

/// The pins of one video or post, as the renderer holds them: a set of IDs
/// plus the persisted snapshots. Built by the caller from a normalized pin
/// record (`None` for a record that is no pin record).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pins<S> {
    pub comment_ids: HashSet<String>,
    pub comment_snapshots: Vec<S>,
}

pub fn to_pins<S>(record: Option<(Vec<String>, Vec<S>)>) -> Pins<S> {
    match record {
        Some((comment_ids, comment_snapshots)) => Pins {
            comment_ids: comment_ids.into_iter().collect(),
            comment_snapshots,
        },
        None => Pins {
            comment_ids: HashSet::new(),
            comment_snapshots: Vec::new(),
        },
    }
}

/// One entry of the merged comment list: persisted snapshots that YouTube no
/// longer returns come first (no live index), then the live comments in
/// order.
#[derive(Clone, Debug, PartialEq)]
pub struct MergedComment<C> {
    pub comment: C,
    pub index: Option<usize>,
    pub persisted: bool,
}

pub fn merge_pinned_comment_snapshots<C: Clone>(
    live_comments: &[C],
    comment_snapshots: &[C],
    id_of: impl Fn(&C) -> &str,
) -> Vec<MergedComment<C>> {
    let live_ids: HashSet<&str> = live_comments.iter().map(&id_of).collect();
    let persisted = comment_snapshots
        .iter()
        .filter(|comment| !live_ids.contains(id_of(comment)))
        .map(|comment| MergedComment {
            comment: comment.clone(),
            index: None,
            persisted: true,
        });
    let live = live_comments
        .iter()
        .enumerate()
        .map(|(index, comment)| MergedComment {
            comment: comment.clone(),
            index: Some(index),
            persisted: false,
        });
    persisted.chain(live).collect()
}

fn is_profile_comment_pin_key(key: &str, profile_id: &str) -> bool {
    key.starts_with(&format!("{profile_id}:video:"))
        || key.starts_with(&format!("{profile_id}:post:"))
}

/// Profile IDs can contain colons, so the longest one that fits owns the key.
fn comment_pin_key_owner<'a>(key: &str, profile_ids: &[&'a str]) -> Option<&'a str> {
    let mut owner: Option<&str> = None;
    for profile_id in profile_ids {
        if is_profile_comment_pin_key(key, profile_id)
            && owner.is_none_or(|current| profile_id.len() > current.len())
        {
            owner = Some(profile_id);
        }
    }
    owner
}

/// Inlined from `src/datastores/profileDatastoreNames.js`. A Rust `&str` is
/// always well-formed, which covers the original's `isWellFormed` check.
pub fn is_valid_separate_profile_id(profile_id: &str) -> bool {
    !profile_id.is_empty() && profile_id.encode_utf16().count() <= 64 && profile_id.len() <= 64
}

#[derive(Clone, Debug, PartialEq)]
pub struct LegacyProfile {
    pub id: String,
    pub separate: bool,
}

/// Groups legacy stored pins by data scope, as `moveLegacyCommentPins` does
/// before merging each group into its datastore: a separate profile's pins
/// go to its own data, the other profiles' (and pins of profiles that no
/// longer exist) to the shared data (`None` scope). Groups keep first-seen
/// scope order and records keep stored order; each record is the stored pin
/// state (or `None` when it was not an object) with its storage key, which
/// the caller writes back as the record's `_id`.
#[allow(clippy::type_complexity)]
pub fn group_legacy_comment_pins<T: Clone>(
    profiles: &[LegacyProfile],
    stored: &[(String, Option<T>)],
) -> Vec<(Option<String>, Vec<(String, Option<T>)>)> {
    let profile_ids: Vec<&str> = profiles.iter().map(|p| p.id.as_str()).collect();
    let mut groups: Vec<(Option<String>, Vec<(String, Option<T>)>)> = Vec::new();
    for (key, pin_state) in stored {
        let owner = comment_pin_key_owner(key, &profile_ids)
            .and_then(|id| profiles.iter().find(|p| p.id == id));
        let scope = match owner {
            Some(profile) if profile.separate && is_valid_separate_profile_id(&profile.id) => {
                Some(profile.id.clone())
            }
            _ => None,
        };
        match groups.iter_mut().find(|(s, _)| *s == scope) {
            Some((_, records)) => records.push((key.clone(), pin_state.clone())),
            None => groups.push((scope, vec![(key.clone(), pin_state.clone())])),
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_keys_for_video_and_post() {
        assert_eq!(get_comment_pin_storage_key("p", "v1", false), "p:video:v1");
        assert_eq!(get_comment_pin_storage_key("p", "v1", true), "p:post:v1");
        assert_eq!(
            get_comment_reply_pin_marker("root/1", "reply:2"),
            "opentubex-reply-pin:root%2F1:reply%3A2"
        );
    }

    #[test]
    fn to_pins_dedupes_ids_and_defaults_empty() {
        let pins = to_pins(Some((vec!["a".into(), "a".into(), "b".into()], vec![1])));
        assert_eq!(pins.comment_ids.len(), 2);
        assert_eq!(pins.comment_snapshots, vec![1]);
        let empty: Pins<i32> = to_pins(None);
        assert!(empty.comment_ids.is_empty() && empty.comment_snapshots.is_empty());
    }

    #[test]
    fn merge_puts_missing_persisted_first() {
        let live = vec!["a", "b"];
        let snapshots = vec!["gone", "b", "also-gone"];
        let merged = merge_pinned_comment_snapshots(&live, &snapshots, |id| id);
        let summary: Vec<(&str, Option<usize>, bool)> = merged
            .iter()
            .map(|entry| (entry.comment, entry.index, entry.persisted))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("gone", None, true),
                ("also-gone", None, true),
                ("a", Some(0), false),
                ("b", Some(1), false),
            ]
        );
        assert!(merge_pinned_comment_snapshots::<&str>(&[], &[], |id| id).is_empty());
    }

    #[test]
    fn separate_profile_id_limits() {
        assert!(is_valid_separate_profile_id("profile-1"));
        assert!(!is_valid_separate_profile_id(""));
        assert!(!is_valid_separate_profile_id(&"x".repeat(65)));
        // 33 two-byte characters fit the length cap but not the byte cap.
        assert!(!is_valid_separate_profile_id(&"é".repeat(33)));
        assert!(is_valid_separate_profile_id(&"é".repeat(32)));
    }

    #[test]
    fn legacy_groups_by_scope_in_first_seen_order() {
        let profiles = vec![
            LegacyProfile {
                id: "shared".into(),
                separate: false,
            },
            LegacyProfile {
                id: "own".into(),
                separate: true,
            },
        ];
        let stored = vec![
            ("shared:video:v1".to_string(), Some(1)),
            ("own:video:v2".to_string(), Some(2)),
            ("gone:post:p1".to_string(), None),
            ("own:post:p2".to_string(), Some(3)),
        ];
        let groups = group_legacy_comment_pins(&profiles, &stored);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, None);
        assert_eq!(groups[0].1.len(), 2);
        assert_eq!(groups[1].0.as_deref(), Some("own"));
        assert_eq!(groups[1].1.len(), 2);
    }

    #[test]
    fn legacy_separate_profile_with_invalid_id_uses_shared_scope() {
        let long_id = "x".repeat(65);
        let profiles = vec![LegacyProfile {
            id: long_id.clone(),
            separate: true,
        }];
        let stored = vec![(format!("{long_id}:video:v"), Some(1))];
        let groups = group_legacy_comment_pins(&profiles, &stored);
        assert_eq!(groups[0].0, None);
    }
}
