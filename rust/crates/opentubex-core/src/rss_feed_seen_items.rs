//! Port of `src/renderer/helpers/rssFeedSeenItems.js`: seen and
//! unseen marks of RSS feed items, saved in the `rssFeedSeenItems`
//! setting and synced through the `seenRssItems` collection.
//!
//! Caller boundary: storage, JSON, the store, the sync client, and
//! the synced listeners stay with the caller. It turns each saved
//! value into raw entries the way `entriesOf` in `src/seenMarks.js`
//! does (a JSON string parsed to its array, a map or store state to
//! its values, anything malformed to no entries) and maps each
//! entry's fields by type: a non-string `key` or a non-number
//! `seenAt`/`unseenAt` arrives as `None`. This module owns the mark
//! kind itself and the merge the JavaScript delegates to
//! `mergeSeenMarks`: newest [`MAX_RSS_FEED_SEEN_ITEMS`] kept, ties
//! broken by key so devices retain the same set regardless of merge
//! order, result sorted by key. Key ordering follows the JavaScript
//! string `<`, which compares UTF-16 code units. The pure cases in
//! `tests/unit/rss-feed-seen-items.test.mjs` are mirrored below; its
//! database and sync cases stay with the caller, which sequences
//! them through [`sync_rss_feed_seen_items_plan`].

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

pub const MAX_RSS_FEED_SEEN_ITEMS: usize = 10000;

/// The field that identifies a marked item (`RSS_FEED_SEEN_ITEM_MARKS.idKey`).
pub const RSS_FEED_SEEN_ITEM_ID_KEY: &str = "key";

/// One raw saved entry, fields already mapped by type by the caller.
/// `key` is the feed URL and the item ID, separated by a line feed.
#[derive(Debug, Clone, PartialEq)]
pub struct RawRssFeedSeenItem {
    pub key: Option<String>,
    pub seen_at: Option<f64>,
    pub unseen_at: Option<f64>,
}

/// A valid mark. The later of `seen_at` and `unseen_at` decides
/// whether the item is seen.
#[derive(Debug, Clone, PartialEq)]
pub struct RssFeedSeenItem {
    pub key: String,
    pub seen_at: Option<f64>,
    pub unseen_at: Option<f64>,
}

fn is_timestamp(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite() && *value > 0.0)
}

/// `RSS_FEED_SEEN_ITEM_MARKS.parse`: keep entries with a non-empty
/// string key and a valid seen or unseen time, dropping extra
/// fields and invalid times.
pub fn parse_rss_feed_seen_items(entries: &[RawRssFeedSeenItem]) -> Vec<RssFeedSeenItem> {
    entries
        .iter()
        .filter_map(|entry| {
            let key = entry.key.as_ref().filter(|key| !key.is_empty())?;
            let seen_at = is_timestamp(entry.seen_at);
            let unseen_at = is_timestamp(entry.unseen_at);
            if seen_at.is_none() && unseen_at.is_none() {
                return None;
            }
            Some(RssFeedSeenItem {
                key: key.clone(),
                seen_at,
                unseen_at,
            })
        })
        .collect()
}

/// `RSS_FEED_SEEN_ITEM_MARKS.merge`: the latest seen and unseen
/// times of the two marks.
pub fn merge_rss_feed_seen_item(
    previous: Option<&RssFeedSeenItem>,
    entry: &RssFeedSeenItem,
) -> RssFeedSeenItem {
    let latest = |pick: fn(&RssFeedSeenItem) -> Option<f64>| {
        let value = previous
            .and_then(pick)
            .unwrap_or(0.0)
            .max(pick(entry).unwrap_or(0.0));
        (value > 0.0).then_some(value)
    };
    RssFeedSeenItem {
        key: entry.key.clone(),
        seen_at: latest(|entry| entry.seen_at),
        unseen_at: latest(|entry| entry.unseen_at),
    }
}

/// `RSS_FEED_SEEN_ITEM_MARKS.latest`.
pub fn rss_feed_seen_item_latest(entry: &RssFeedSeenItem) -> f64 {
    entry
        .seen_at
        .unwrap_or(0.0)
        .max(entry.unseen_at.unwrap_or(0.0))
}

/// `isRssFeedItemSeen`.
pub fn is_rss_feed_item_seen(entry: &RssFeedSeenItem) -> bool {
    entry.seen_at.unwrap_or(0.0) > entry.unseen_at.unwrap_or(0.0)
}

/// JavaScript string `<`: UTF-16 code unit order.
fn compare_keys(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `mergeRssFeedSeenItems`: both lists' marks merged by key,
/// keeping the most recently marked items, sorted by key.
pub fn merge_rss_feed_seen_items(
    local: &[RawRssFeedSeenItem],
    remote: &[RawRssFeedSeenItem],
) -> Vec<RssFeedSeenItem> {
    let mut by_key: HashMap<String, RssFeedSeenItem> = HashMap::new();
    for entry in parse_rss_feed_seen_items(local)
        .into_iter()
        .chain(parse_rss_feed_seen_items(remote))
    {
        let merged = merge_rss_feed_seen_item(by_key.get(&entry.key), &entry);
        by_key.insert(entry.key.clone(), merged);
    }
    let mut kept: Vec<RssFeedSeenItem> = by_key.into_values().collect();
    if kept.len() > MAX_RSS_FEED_SEEN_ITEMS {
        // Only a full list, which evicts the oldest marks, needs
        // them by age; ties break by key so merge order cannot matter.
        kept.sort_by(|a, b| {
            rss_feed_seen_item_latest(b)
                .partial_cmp(&rss_feed_seen_item_latest(a))
                .unwrap_or(Ordering::Equal)
                .then_with(|| compare_keys(&a.key, &b.key))
        });
        kept.truncate(MAX_RSS_FEED_SEEN_ITEMS);
    }
    kept.sort_by(|a, b| compare_keys(&a.key, &b.key));
    kept
}

/// `createRssFeedSeenMarks`: marks for items marked now. They stay
/// ahead of the saved marks, which can come from a device whose
/// clock is ahead. `keys` is `None` when the JavaScript value is
/// not an array; non-string keys arrive as `None` inside it.
pub fn create_rss_feed_seen_marks(
    saved: &[RssFeedSeenItem],
    keys: Option<&[Option<String>]>,
    seen: bool,
    timestamp: f64,
) -> Vec<RssFeedSeenItem> {
    let Some(keys) = keys else {
        return Vec::new();
    };
    let latest_by_key: HashMap<&str, f64> = saved
        .iter()
        .map(|entry| (entry.key.as_str(), rss_feed_seen_item_latest(entry)))
        .collect();
    keys.iter()
        .filter_map(|key| key.as_ref().filter(|key| !key.is_empty()))
        .map(|key| {
            let marked_at =
                timestamp.max(latest_by_key.get(key.as_str()).copied().unwrap_or(0.0) + 1.0);
            RssFeedSeenItem {
                key: key.clone(),
                seen_at: seen.then_some(marked_at),
                unseen_at: (!seen).then_some(marked_at),
            }
        })
        .collect()
}

/// Whether each marked item is seen (`toRssFeedSeenMarks`).
#[derive(Debug, Clone, PartialEq)]
pub struct RssFeedSeenMarks {
    seen_by_key: Vec<(String, bool)>,
}

impl RssFeedSeenMarks {
    /// From a saved value's raw entries: parsed, with a repeated
    /// key keeping its last mark, as the source's `Map` does.
    pub fn from_raw(entries: &[RawRssFeedSeenItem]) -> Self {
        let mut marks = Self {
            seen_by_key: Vec::new(),
        };
        for entry in parse_rss_feed_seen_items(entries) {
            let seen = is_rss_feed_item_seen(&entry);
            marks.insert(entry.key, seen);
        }
        marks
    }

    /// From the store's marks, looked up without copying them in
    /// the source; here the caller hands over its indexed entries.
    pub fn from_state(entries: &[RssFeedSeenItem]) -> Self {
        Self {
            seen_by_key: entries
                .iter()
                .map(|entry| (entry.key.clone(), is_rss_feed_item_seen(entry)))
                .collect(),
        }
    }

    fn insert(&mut self, key: String, seen: bool) {
        match self.seen_by_key.iter_mut().find(|(known, _)| *known == key) {
            Some((_, value)) => *value = seen,
            None => self.seen_by_key.push((key, seen)),
        }
    }

    pub fn size(&self) -> usize {
        self.seen_by_key.len()
    }

    pub fn get(&self, key: &str) -> Option<bool> {
        self.seen_by_key
            .iter()
            .find(|(known, _)| known == key)
            .map(|(_, seen)| *seen)
    }
}

/// What `withNew` decides for one item: leave it as it is, mark it
/// new, or clear the mark. The caller rebuilds the item, so an
/// unchanged item keeps its identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewMark {
    Unchanged,
    SetNew,
    ClearNew,
}

/// `withNew`: `is_new` is the item's current mark, where anything
/// but `true` counts as not new.
pub fn with_new(is_new: bool, want_new: bool) -> NewMark {
    if want_new == is_new {
        NewMark::Unchanged
    } else if want_new {
        NewMark::SetNew
    } else {
        NewMark::ClearNew
    }
}

/// `applySeenMarks`: items marked as seen are no longer new, items
/// marked as unseen are new again. `None` is the items themselves
/// when no item changed, so the feed is not saved again.
pub fn apply_seen_marks<T: Clone>(
    items: &[T],
    marks: &RssFeedSeenMarks,
    key_of: impl Fn(&T) -> String,
    is_new: impl Fn(&T) -> bool,
    with_is_new: impl Fn(&T, bool) -> T,
) -> Option<Vec<T>> {
    if marks.size() == 0 {
        return None;
    }
    let mut changed = false;
    let marked: Vec<T> = items
        .iter()
        .map(|item| match marks.get(&key_of(item)) {
            None => item.clone(),
            Some(seen) => match with_new(is_new(item), !seen) {
                NewMark::Unchanged => item.clone(),
                NewMark::SetNew => {
                    changed = true;
                    with_is_new(item, true)
                }
                NewMark::ClearNew => {
                    changed = true;
                    with_is_new(item, false)
                }
            },
        })
        .collect();
    changed.then_some(marked)
}

/// `getChangedSeenKeys`: the keys of the `shown` items among
/// `items` whose mark changes. A fresh unseen mark also outlasts
/// an older seen mark from another device, even for a new item
/// that is only out of the New feed because it was watched.
pub fn get_changed_seen_keys<T>(
    items: &[T],
    shown: &[T],
    seen: bool,
    key_of: impl Fn(&T) -> String,
    is_new: impl Fn(&T) -> bool,
) -> Vec<String> {
    let keys: HashSet<String> = items.iter().map(&key_of).collect();
    shown
        .iter()
        .filter(|item| (!seen || is_new(item)) && keys.contains(&key_of(item)))
        .map(&key_of)
        .collect()
}

/// `unwatchMarkedUnseen`: an unseen mark later than an item's last
/// watched time unmarks it as watched. The caller owns history;
/// `unwatch` receives each item's URL and the unseen time.
pub fn unwatch_marked_unseen<T>(
    items: &[T],
    entries: &[RssFeedSeenItem],
    key_of: impl Fn(&T) -> String,
    url_of: impl Fn(&T) -> &str,
    mut unwatch: impl FnMut(&str, f64),
) {
    let unseen_at: HashMap<&str, f64> = entries
        .iter()
        .filter(|entry| !is_rss_feed_item_seen(entry))
        .map(|entry| (entry.key.as_str(), entry.unseen_at.unwrap_or(0.0)))
        .collect();
    if unseen_at.is_empty() {
        return;
    }
    for item in items {
        if let Some(timestamp) = unseen_at.get(key_of(item).as_str()) {
            unwatch(url_of(item), *timestamp);
        }
    }
}

/// What `syncRssFeedSeenItems` does once the caller has downloaded
/// the remote marks and dispatched their merge into the store: the
/// merged marks to report to listeners and upload, and their count,
/// which the source returns.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncRssFeedSeenItemsPlan {
    pub merged: Vec<RssFeedSeenItem>,
    pub count: usize,
}

pub fn sync_rss_feed_seen_items_plan(saved: &[RawRssFeedSeenItem]) -> SyncRssFeedSeenItemsPlan {
    let merged = merge_rss_feed_seen_items(saved, &[]);
    let count = merged.len();
    SyncRssFeedSeenItemsPlan { merged, count }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(key: Option<&str>, seen_at: Option<f64>, unseen_at: Option<f64>) -> RawRssFeedSeenItem {
        RawRssFeedSeenItem {
            key: key.map(str::to_string),
            seen_at,
            unseen_at,
        }
    }

    fn seen(key: &str, seen_at: f64) -> RawRssFeedSeenItem {
        raw(Some(key), Some(seen_at), None)
    }

    #[test]
    fn parsing_drops_malformed_marks_and_extra_fields() {
        // Extra fields have nowhere to go in the raw entry.
        assert_eq!(
            parse_rss_feed_seen_items(&[
                seen("feed\na", 1.0),
                raw(Some("feed\nb"), Some(0.0), Some(2.0)),
                seen("", 1.0),
                seen("feed\nc", 0.0),
                raw(Some("feed\nd"), None, None),
                raw(None, None, None),
            ]),
            [
                RssFeedSeenItem {
                    key: "feed\na".to_string(),
                    seen_at: Some(1.0),
                    unseen_at: None,
                },
                RssFeedSeenItem {
                    key: "feed\nb".to_string(),
                    seen_at: None,
                    unseen_at: Some(2.0),
                },
            ]
        );
        // A non-JSON string or a non-array value arrives as no entries.
        assert!(parse_rss_feed_seen_items(&[]).is_empty());
    }

    #[test]
    fn merging_keeps_latest_times_and_most_recent_marks() {
        let merged = merge_rss_feed_seen_items(
            &[seen("feed\nb", 3.0), seen("feed\na", 1.0)],
            &[raw(Some("feed\na"), Some(2.0), Some(4.0))],
        );
        assert_eq!(
            merged,
            [
                RssFeedSeenItem {
                    key: "feed\na".to_string(),
                    seen_at: Some(2.0),
                    unseen_at: Some(4.0),
                },
                RssFeedSeenItem {
                    key: "feed\nb".to_string(),
                    seen_at: Some(3.0),
                    unseen_at: None,
                },
            ]
        );

        let mut marks: Vec<RawRssFeedSeenItem> = (0..=MAX_RSS_FEED_SEEN_ITEMS)
            .map(|index| seen(&format!("feed\n{index}"), index as f64 + 1.0))
            .collect();
        // Marking an old item as unseen keeps its mark.
        marks[1] = raw(
            Some("feed\n1"),
            Some(2.0),
            Some(MAX_RSS_FEED_SEEN_ITEMS as f64 + 2.0),
        );
        let merged = merge_rss_feed_seen_items(&marks, &[]);
        assert_eq!(merged.len(), MAX_RSS_FEED_SEEN_ITEMS);
        assert!(!merged.iter().any(|entry| entry.key == "feed\n0"));
        assert!(merged.iter().any(|entry| entry.key == "feed\n1"));
    }

    fn as_raw(entries: &[RssFeedSeenItem]) -> Vec<RawRssFeedSeenItem> {
        entries
            .iter()
            .map(|entry| RawRssFeedSeenItem {
                key: Some(entry.key.clone()),
                seen_at: entry.seen_at,
                unseen_at: entry.unseen_at,
            })
            .collect()
    }

    #[test]
    fn later_mark_decides() {
        let keys = |values: &[&str]| {
            values
                .iter()
                .map(|value| Some(value.to_string()))
                .collect::<Vec<_>>()
        };
        let mut saved = merge_rss_feed_seen_items(
            &[],
            &as_raw(&create_rss_feed_seen_marks(
                &[],
                Some(&keys(&["feed\na", "feed\nb"])),
                true,
                1.0,
            )),
        );
        saved = merge_rss_feed_seen_items(
            &as_raw(&saved),
            &as_raw(&create_rss_feed_seen_marks(
                &saved,
                Some(&keys(&["feed\nb", "feed\nc"])),
                false,
                2.0,
            )),
        );
        assert!(create_rss_feed_seen_marks(&saved, Some(&[]), true, 3.0).is_empty());
        assert!(create_rss_feed_seen_marks(&saved, None, true, 3.0).is_empty());
        assert_eq!(
            saved,
            [
                RssFeedSeenItem {
                    key: "feed\na".to_string(),
                    seen_at: Some(1.0),
                    unseen_at: None,
                },
                RssFeedSeenItem {
                    key: "feed\nb".to_string(),
                    seen_at: Some(1.0),
                    unseen_at: Some(2.0),
                },
                RssFeedSeenItem {
                    key: "feed\nc".to_string(),
                    seen_at: None,
                    unseen_at: Some(2.0),
                },
            ]
        );
        let marks = RssFeedSeenMarks::from_raw(&as_raw(&saved));
        assert_eq!(marks.get("feed\na"), Some(true));
        assert_eq!(marks.get("feed\nb"), Some(false));
        assert_eq!(marks.get("feed\nc"), Some(false));
        assert_eq!(marks.get("feed\nmissing"), None);

        saved = merge_rss_feed_seen_items(
            &as_raw(&saved),
            &as_raw(&create_rss_feed_seen_marks(
                &saved,
                Some(&keys(&["feed\nb"])),
                true,
                3.0,
            )),
        );
        assert_eq!(
            RssFeedSeenMarks::from_raw(&as_raw(&saved)).get("feed\nb"),
            Some(true)
        );
    }

    #[test]
    fn new_mark_stays_ahead_of_a_fast_clock() {
        let saved = vec![RssFeedSeenItem {
            key: "feed\na".to_string(),
            seen_at: None,
            unseen_at: Some(5000.0),
        }];
        let keys = vec![Some("feed\na".to_string()), Some("feed\nb".to_string())];
        let merged = merge_rss_feed_seen_items(
            &as_raw(&saved),
            &as_raw(&create_rss_feed_seen_marks(
                &saved,
                Some(&keys),
                true,
                1000.0,
            )),
        );
        assert_eq!(merged[0].seen_at, Some(5001.0));
        assert_eq!(merged[0].unseen_at, Some(5000.0));
        assert_eq!(merged[1].seen_at, Some(1000.0));
        assert_eq!(
            RssFeedSeenMarks::from_raw(&as_raw(&merged)).get("feed\na"),
            Some(true)
        );

        // Marks in the same millisecond keep their order.
        let keys = vec![Some("feed\nb".to_string())];
        let merged = merge_rss_feed_seen_items(
            &as_raw(&merged),
            &as_raw(&create_rss_feed_seen_marks(
                &merged,
                Some(&keys),
                false,
                1000.0,
            )),
        );
        assert_eq!(
            RssFeedSeenMarks::from_raw(&as_raw(&merged)).get("feed\nb"),
            Some(false)
        );
    }

    #[derive(Debug, Clone, PartialEq)]
    struct Item {
        id: &'static str,
        is_new: Option<bool>,
    }

    #[test]
    fn marks_make_items_new_or_not_new() {
        let items = [
            Item {
                id: "seen",
                is_new: Some(true),
            },
            Item {
                id: "unseen",
                is_new: None,
            },
            Item {
                id: "unmarked",
                is_new: Some(true),
            },
            Item {
                id: "old",
                is_new: Some(false),
            },
        ];
        let marks = RssFeedSeenMarks::from_state(&[
            RssFeedSeenItem {
                key: "feed\nseen".to_string(),
                seen_at: Some(2.0),
                unseen_at: None,
            },
            RssFeedSeenItem {
                key: "feed\nunseen".to_string(),
                seen_at: Some(1.0),
                unseen_at: Some(2.0),
            },
            RssFeedSeenItem {
                key: "feed\nold".to_string(),
                seen_at: Some(2.0),
                unseen_at: None,
            },
        ]);
        let apply = |items: &[Item], marks: &RssFeedSeenMarks| {
            apply_seen_marks(
                items,
                marks,
                |item| format!("feed\n{}", item.id),
                |item| item.is_new == Some(true),
                |item, is_new| Item {
                    id: item.id,
                    is_new: is_new.then_some(true),
                },
            )
        };
        let marked = apply(&items, &marks).unwrap();
        assert_eq!(
            marked,
            [
                Item {
                    id: "seen",
                    is_new: None
                },
                Item {
                    id: "unseen",
                    is_new: Some(true)
                },
                Item {
                    id: "unmarked",
                    is_new: Some(true)
                },
                Item {
                    id: "old",
                    is_new: Some(false)
                },
            ]
        );
        // Marks that are applied already change nothing.
        assert_eq!(apply(&marked, &marks), None);
        assert_eq!(apply(&items, &RssFeedSeenMarks::from_raw(&[])), None);
    }

    #[test]
    fn marking_changes_only_shown_items_whose_state_differs() {
        let shown = [
            Item {
                id: "a",
                is_new: Some(true),
            },
            Item {
                id: "b",
                is_new: None,
            },
            Item {
                id: "c",
                is_new: Some(true),
            },
        ];
        let marked = [
            Item {
                id: "a",
                is_new: None,
            },
            Item {
                id: "b",
                is_new: None,
            },
            Item {
                id: "gone",
                is_new: None,
            },
        ];
        let changed = |seen: bool| {
            get_changed_seen_keys(
                &marked,
                &shown,
                seen,
                |item| item.id.to_string(),
                |item| item.is_new == Some(true),
            )
        };
        assert_eq!(changed(true), ["a"]);
        // An unseen mark also outlasts an older seen mark from another device.
        assert_eq!(changed(false), ["a", "b"]);
    }

    #[test]
    fn unseen_mark_unwatches_later_items() {
        let items = [
            ("a", "https://a.example.test/"),
            ("b", "https://b.example.test/"),
            ("c", "https://c.example.test/"),
        ];
        let entries = parse_rss_feed_seen_items(&[
            raw(Some("a"), Some(1.0), Some(5.0)),
            raw(Some("b"), Some(5.0), Some(1.0)),
        ]);
        let mut unwatched = Vec::new();
        unwatch_marked_unseen(
            &items,
            &entries,
            |item| item.0.to_string(),
            |item| item.1,
            |url, unseen_at| unwatched.push((url.to_string(), unseen_at)),
        );
        assert_eq!(unwatched, [("https://a.example.test/".to_string(), 5.0)]);
    }
}
