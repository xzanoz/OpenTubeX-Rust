//! The field-history logic of `WatchVideoMetadataHistory.vue`
//! (`src/renderer/components/WatchVideoMetadataHistory/WatchVideoMetadataHistory.vue`),
//! the prompt listing a video's previous titles, thumbnails, and
//! descriptions from its cached metadata revisions.
//!
//! Caller boundary: Vue rendering, the prompt shell, i18n labels,
//! date formatting, extracting plain text from a rendered
//! description, overlay scrollbar clamping and its resize
//! observer, and the history data itself stay with the caller.
//! Preserved quirks: only consecutive changes count, so a value
//! that returns later is listed again; the latest value is
//! dropped unless the caller asks to include it, because the
//! watch page already shows it; feed titles merge into the title
//! history at the latest time each was seen and the merged list
//! sorts newest first; and a description counts as rendered HTML
//! only when no plain description was saved beside it.

/// One field version: when it was cached and its value.
#[derive(Clone, Debug, PartialEq)]
pub struct Version<T> {
    pub cached_at: i64,
    pub value: T,
}

/// Whether a history section renders: only with versions to show.
pub fn section_visible(version_count: usize) -> bool {
    version_count > 0
}

/// Materializes each revision's thumbnail: a revision without a
/// thumbnail change inherits the last changed one, starting from
/// none.
pub fn materialize_thumbnails<'a>(revisions: &[(bool, Option<&'a str>)]) -> Vec<Option<&'a str>> {
    let mut thumbnail = None;
    revisions
        .iter()
        .map(|(has_change, value)| {
            if *has_change {
                thumbnail = *value;
            }
            thumbnail
        })
        .collect()
}

/// One field's history from its revisions, oldest first: a
/// version is kept when its value differs from the previous
/// revision's, the latest kept version is dropped unless
/// `include_latest`, and the rest come back newest first.
pub fn field_history<T: Clone + PartialEq>(
    revisions: &[Version<T>],
    include_latest: bool,
) -> Vec<Version<T>> {
    let mut versions: Vec<Version<T>> = Vec::new();
    let mut previous: Option<&T> = None;
    for revision in revisions {
        if previous != Some(&revision.value) {
            versions.push(revision.clone());
            previous = Some(&revision.value);
        }
    }
    if !include_latest {
        versions.pop();
    }
    versions.reverse();
    versions
}

/// Merges feed titles into the title history: feed titles arrive
/// oldest first, a title already shown is skipped, and each new
/// one keeps the latest time it was seen. The merged list sorts
/// newest first, stably.
pub fn merge_feed_titles(
    mut versions: Vec<Version<String>>,
    feed_titles: &[Version<String>],
) -> Vec<Version<String>> {
    for feed in feed_titles.iter().rev() {
        if versions.iter().any(|version| version.value == feed.value) {
            continue;
        }
        versions.push(feed.clone());
    }
    versions.sort_by_key(|version| std::cmp::Reverse(version.cached_at));
    versions
}

/// Whether a saved description is rendered HTML rather than plain
/// text: no plain description beside it, and it carries a link,
/// an image, or an escaped character.
pub fn is_rendered_description(description: &str, plain_description: Option<&str>) -> bool {
    if plain_description.is_some_and(|plain| !plain.is_empty()) {
        return false;
    }
    description.contains("<a href=\"")
        || description.contains("<img src=\"")
        || ["&amp;", "&lt;", "&gt;", "&quot;", "&apos;"]
            .iter()
            .any(|entity| description.contains(entity))
}

/// The description value a revision contributes: the extracted
/// plain text when the saved description is rendered HTML, the
/// saved text otherwise. Extraction stays with the caller.
pub fn description_value<'a>(
    description: &'a str,
    plain_description: Option<&str>,
    extracted_text: &'a str,
) -> &'a str {
    if is_rendered_description(description, plain_description) {
        extracted_text
    } else {
        description
    }
}

/// The number in a version's "Previous Version" label: its
/// position in the newest-first list, counting from one. It is
/// also the thumbnail's alt text.
pub fn version_number(index: usize) -> usize {
    index + 1
}

/// A version's list key: its id, or its cached time when it has
/// no id, then its index.
pub fn version_key(id: Option<&str>, cached_at: i64, index: usize) -> String {
    match id {
        Some(id) => format!("{id}-{index}"),
        None => format!("{cached_at}-{index}"),
    }
}

/// A feed title's id, from when it was observed.
pub fn feed_title_id(observed_at: i64) -> String {
    format!("feed-{observed_at}")
}

/// A thumbnail version's image source: its thumbnail, falling
/// back to its thumbnail URL; empty strings count as missing.
pub fn thumbnail_source<'a>(
    thumbnail: Option<&'a str>,
    thumbnail_url: Option<&'a str>,
) -> Option<&'a str> {
    thumbnail
        .filter(|value| !value.is_empty())
        .or_else(|| thumbnail_url.filter(|value| !value.is_empty()))
}

/// The description text shown for a version: its value, or the
/// caller's empty label when it has none.
pub fn description_text<'a>(value: &'a str, empty_label: &'a str) -> &'a str {
    if value.is_empty() {
        empty_label
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn versions(values: &[&str]) -> Vec<Version<String>> {
        values
            .iter()
            .enumerate()
            .map(|(index, value)| Version {
                cached_at: index as i64,
                value: (*value).to_string(),
            })
            .collect()
    }

    #[test]
    fn sections_show_only_with_versions() {
        assert!(!section_visible(0));
        assert!(section_visible(1));
    }

    #[test]
    fn thumbnails_carry_forward_until_they_change() {
        let revisions = [
            (false, Some("ignored")),
            (true, Some("a")),
            (false, Some("ignored")),
            (true, None),
            (false, Some("ignored")),
        ];
        assert_eq!(
            materialize_thumbnails(&revisions),
            vec![None, Some("a"), Some("a"), None, None]
        );
    }

    #[test]
    fn field_history_keeps_consecutive_changes_newest_first() {
        let history = field_history(&versions(&["a", "a", "b", "b", "a"]), false);
        assert_eq!(
            history
                .iter()
                .map(|v| (v.cached_at, v.value.as_str()))
                .collect::<Vec<_>>(),
            vec![(2, "b"), (0, "a")]
        );
        let with_latest = field_history(&versions(&["a", "b"]), true);
        assert_eq!(with_latest.len(), 2);
        assert_eq!(with_latest[0].value, "b");
        assert!(field_history(&versions(&["only"]), false).is_empty());
        assert!(field_history::<String>(&[], false).is_empty());
    }

    #[test]
    fn feed_titles_merge_at_their_latest_sighting() {
        let shown = versions(&["old"]);
        let feed = vec![
            Version {
                cached_at: 5,
                value: "feed".to_string(),
            },
            Version {
                cached_at: 9,
                value: "old".to_string(),
            },
            Version {
                cached_at: 7,
                value: "feed".to_string(),
            },
        ];
        let merged = merge_feed_titles(shown, &feed);
        assert_eq!(
            merged
                .iter()
                .map(|v| (v.cached_at, v.value.as_str()))
                .collect::<Vec<_>>(),
            vec![(7, "feed"), (0, "old")]
        );
    }

    #[test]
    fn rendered_descriptions_need_no_plain_text_beside_them() {
        assert!(is_rendered_description("<a href=\"x\">y</a>", None));
        assert!(is_rendered_description("<img src=\"x\">", Some("")));
        assert!(is_rendered_description("fish &amp; chips", None));
        assert!(!is_rendered_description("<a href=\"x\">", Some("plain")));
        assert!(!is_rendered_description("plain text", None));
        assert_eq!(description_value("<a href=\"x\">y</a>", None, "y"), "y");
        assert_eq!(description_value("plain", None, "unused"), "plain");
    }

    #[test]
    fn labels_keys_and_sources() {
        assert_eq!(version_number(0), 1);
        assert_eq!(version_key(Some("abc"), 42, 1), "abc-1");
        assert_eq!(version_key(None, 42, 1), "42-1");
        assert_eq!(feed_title_id(42), "feed-42");
        assert_eq!(thumbnail_source(Some("a"), Some("b")), Some("a"));
        assert_eq!(thumbnail_source(Some(""), Some("b")), Some("b"));
        assert_eq!(thumbnail_source(None, None), None);
        assert_eq!(description_text("", "Empty"), "Empty");
        assert_eq!(description_text("text", "Empty"), "text");
    }
}
