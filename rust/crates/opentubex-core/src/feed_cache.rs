//! Feed cache document diffing, ported from `src/feedCache.js`.
//!
//! The feed cache keeps one document per followed RSS feed and per followed
//! channel on another platform. The prefix of a document's ID tells which.
//!
//! JavaScript documents are loosely typed objects in a `Map`. Here a
//! document is an ordered list of fields and the stored/current maps are
//! ordered slices of `(id, document)` pairs with unique IDs, so document and
//! removal order match the JavaScript `Map` iteration order.
//!
//! Identity matters, as in the JavaScript original: unchanged items keep
//! their objects, so a document is only written when one of its items
//! changed. An object value is therefore an `Rc`, and two object values are
//! the same only when they share that `Rc` (the JavaScript `===`), however
//! equal their contents. Arrays compare element by element with the same
//! identity rule, so a rebuilt array holding the same items is unchanged.
//! A nested array has no identity here and always counts as changed, where
//! JavaScript would keep a reused nested array; that can only cause an
//! extra write, never a missed one. Function, symbol, and bigint values
//! have no representation.

use std::rc::Rc;

pub const RSS_FEED_CACHE_PREFIX: &str = "rss:";
pub const PLATFORM_FEED_CACHE_PREFIX: &str = "platform:";

/// A document field value. The derived `PartialEq` is structural; the diff
/// itself uses JavaScript identity for objects, as described above.
#[derive(Debug, Clone, PartialEq)]
pub enum FeedCacheValue {
    Null,
    Undefined,
    Bool(bool),
    /// Compared with `===`: `NaN` is never equal, `-0.0` equals `0.0`.
    Number(f64),
    String(String),
    Array(Vec<FeedCacheValue>),
    /// An object, identified by its `Rc` rather than its contents.
    Object(Rc<Vec<(String, FeedCacheValue)>>),
}

impl FeedCacheValue {
    pub fn object(fields: Vec<(String, FeedCacheValue)>) -> Self {
        Self::Object(Rc::new(fields))
    }
}

/// One feed cache document: its fields in order, without the `_id` the diff
/// adds to documents it writes.
pub type FeedCacheDocument = Vec<(String, FeedCacheValue)>;

/// The documents to write so that the stored ones match the current ones.
/// Each written document carries its `_id` field, as in JavaScript.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FeedCacheDiff {
    pub docs: Vec<FeedCacheDocument>,
    pub removed: Vec<String>,
}

pub fn is_feed_cache_id(id: &str) -> bool {
    id.starts_with(RSS_FEED_CACHE_PREFIX) || id.starts_with(PLATFORM_FEED_CACHE_PREFIX)
}

/// Whether a window's write names only feed cache documents.
///
/// The JavaScript original takes an untyped change object. Here `docs` and
/// `removed` are `None` when absent or not arrays; a `docs` entry is `None`
/// when it is not a plain object with a string `_id`, and a `removed` entry
/// is `None` when it is not a string. A change that is not an object at all
/// arrives as both `None`.
pub fn is_feed_cache_change(
    docs: Option<&[Option<&str>]>,
    removed: Option<&[Option<&str>]>,
) -> bool {
    let (Some(docs), Some(removed)) = (docs, removed) else {
        return false;
    };
    docs.iter().all(|doc| doc.is_some_and(is_feed_cache_id))
        && removed.iter().all(|id| id.is_some_and(is_feed_cache_id))
}

/// Arrays are equal when they hold the same elements; everything else must
/// be the identical value.
fn same_value(a: &FeedCacheValue, b: &FeedCacheValue) -> bool {
    use FeedCacheValue::*;
    match (a, b) {
        (Array(a), Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_element(a, b))
        }
        _ => same_element(a, b),
    }
}

/// The JavaScript `===` for one value: objects by identity, scalars by
/// value, and arrays (which only reach here nested) never.
fn same_element(a: &FeedCacheValue, b: &FeedCacheValue) -> bool {
    use FeedCacheValue::*;
    match (a, b) {
        (Object(a), Object(b)) => Rc::ptr_eq(a, b),
        (Array(_), _) | (_, Array(_)) => false,
        _ => a == b,
    }
}

fn same_document(a: &FeedCacheDocument, b: &FeedCacheDocument) -> bool {
    a.len() == b.len()
        && a.iter().all(|(key, value)| {
            b.iter()
                .find(|(other_key, _)| other_key == key)
                .is_some_and(|(_, other_value)| same_value(value, other_value))
        })
}

/// The documents to write so that the stored ones match `current`.
pub fn diff_feed_cache_documents(
    stored: &[(String, FeedCacheDocument)],
    current: &[(String, FeedCacheDocument)],
) -> FeedCacheDiff {
    let mut diff = FeedCacheDiff::default();
    for (id, document) in current {
        let previous = stored
            .iter()
            .find(|(stored_id, _)| stored_id == id)
            .map(|(_, document)| document);
        if previous.is_none_or(|previous| !same_document(previous, document)) {
            // The JavaScript `{ ...document, _id: id }`: an existing `_id`
            // keeps its position, a new one goes last.
            let mut written = document.clone();
            match written.iter_mut().find(|(key, _)| key == "_id") {
                Some((_, value)) => *value = FeedCacheValue::String(id.clone()),
                None => written.push(("_id".to_string(), FeedCacheValue::String(id.clone()))),
            }
            diff.docs.push(written);
        }
    }
    diff.removed = stored
        .iter()
        .map(|(id, _)| id)
        .filter(|id| !current.iter().any(|(current_id, _)| current_id == *id))
        .cloned()
        .collect();
    diff
}

#[cfg(test)]
mod tests {
    use super::FeedCacheValue::*;
    use super::*;

    fn item(id: &str) -> FeedCacheValue {
        FeedCacheValue::object(vec![("id".into(), String(id.into()))])
    }

    fn field<'a>(document: &'a FeedCacheDocument, key: &str) -> Option<&'a FeedCacheValue> {
        document
            .iter()
            .find(|(field, _)| field == key)
            .map(|(_, value)| value)
    }

    // Mirrors tests/unit/feed-cache.test.mjs.
    #[test]
    fn writes_only_the_documents_whose_items_or_history_changed() {
        let kept = item("kept");
        let replaced = item("replaced");
        let changed = FeedCacheValue::object(vec![
            ("id".into(), String("replaced".into())),
            ("isNew".into(), Bool(true)),
        ]);
        let stored = vec![
            (
                "rss:https://a.example.test/feed".into(),
                vec![
                    ("items".into(), Array(vec![kept.clone()])),
                    ("seen".into(), Array(vec![String("kept".into())])),
                ],
            ),
            (
                "rss:https://b.example.test/feed".into(),
                vec![("items".into(), Array(vec![replaced]))],
            ),
            (
                "rss:https://removed.example.test/feed".into(),
                vec![("items".into(), Array(vec![]))],
            ),
        ];
        let current = vec![
            // Rebuilt arrays with the same items and IDs are unchanged.
            (
                "rss:https://a.example.test/feed".into(),
                vec![
                    ("items".into(), Array(vec![kept])),
                    ("seen".into(), Array(vec![String("kept".into())])),
                ],
            ),
            (
                "rss:https://b.example.test/feed".into(),
                vec![("items".into(), Array(vec![changed.clone()]))],
            ),
            (
                "rss:https://added.example.test/feed".into(),
                vec![
                    ("items".into(), Array(vec![])),
                    ("seen".into(), Array(vec![])),
                ],
            ),
        ];

        let diff = diff_feed_cache_documents(&stored, &current);
        assert_eq!(diff.docs.len(), 2);
        assert_eq!(
            field(&diff.docs[0], "_id"),
            Some(&String("rss:https://b.example.test/feed".into()))
        );
        assert_eq!(field(&diff.docs[0], "items"), Some(&Array(vec![changed])));
        assert_eq!(
            field(&diff.docs[1], "_id"),
            Some(&String("rss:https://added.example.test/feed".into()))
        );
        assert_eq!(field(&diff.docs[1], "items"), Some(&Array(vec![])));
        assert_eq!(field(&diff.docs[1], "seen"), Some(&Array(vec![])));
        assert_eq!(
            diff.removed,
            vec!["rss:https://removed.example.test/feed".to_string()]
        );
    }

    #[test]
    fn accepts_only_writes_of_feed_cache_documents_from_windows() {
        assert!(is_feed_cache_change(
            Some(&[Some("platform:twitch:1")]),
            Some(&[Some("rss:https://a.example.test/feed")]),
        ));
        assert!(!is_feed_cache_change(Some(&[Some("settings")]), Some(&[]),));
        // A removed entry that is not a string, such as `{ $ne: '' }`.
        assert!(!is_feed_cache_change(Some(&[]), Some(&[None])));
        // A missing `removed` array.
        assert!(!is_feed_cache_change(Some(&[]), None));
        assert!(!is_feed_cache_change(None, None));
        assert!(is_feed_cache_change(Some(&[]), Some(&[])));
    }

    #[test]
    fn an_equal_but_rebuilt_item_counts_as_changed() {
        let stored = vec![(
            "rss:a".into(),
            vec![("items".into(), Array(vec![item("kept")]))],
        )];
        let current = vec![(
            "rss:a".into(),
            vec![("items".into(), Array(vec![item("kept")]))],
        )];
        assert_eq!(diff_feed_cache_documents(&stored, &current).docs.len(), 1);
        assert_eq!(
            diff_feed_cache_documents(&stored, &stored),
            FeedCacheDiff::default()
        );
    }
}
