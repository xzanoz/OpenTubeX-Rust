//! Pure rules of
//! `src/renderer/components/PlatformFilters/PlatformFilters.vue`,
//! the sort, video type, language, and stream tag filters above a
//! platform's listings.
//!
//! Caller boundary: Vue rendering and reactivity, i18n names,
//! `Intl.DisplayNames` language naming and locale sorting, the
//! tag search request, its timer and abort controller stay with
//! the caller. This module holds the option tables and the
//! change-value rules the component emits.

/// The first option of the type and language lists, which none of
/// the others are checked with. Choosing it clears them.
pub const ALL: &str = "";
/// Debounce before a tag search request runs, in milliseconds.
pub const TAG_SEARCH_DELAY_MS: u32 = 300;
/// Maximum length of the tag search field.
pub const TAG_QUERY_MAX_LENGTH: u32 = 25;
/// The type select's icon.
pub const TYPE_ICON: [&str; 2] = ["fas", "video"];
/// The language select's icon.
pub const LANGUAGE_ICON: [&str; 2] = ["fas", "language"];
/// The tag search field's icon.
pub const TAG_ICON: [&str; 2] = ["fas", "hashtag"];
/// The add-tag action button's forced icon.
pub const ADD_TAG_ICON: [&str; 2] = ["fas", "plus"];
/// The remove-tag chip button's icon.
pub const REMOVE_TAG_ICON: [&str; 2] = ["fas", "xmark"];
/// The language code ICU does not name in every locale, labeled
/// with the app's own "American Sign Language" string.
pub const SIGN_LANGUAGE_CODE: &str = "ase";
/// The catch-all language code, always listed last.
pub const OTHER_LANGUAGE_CODE: &str = "other";

/// Every sort the filters know, with its select icon and the i18n
/// key of its name.
pub const SORTS: [(&str, &str, &str); 10] = [
    ("viewers", "arrow-down-wide-short", "Platforms.Sort.Viewers"),
    (
        "viewers_ascending",
        "arrow-down-short-wide",
        "Platforms.Sort.Viewers Ascending",
    ),
    ("started", "clock", "Platforms.Sort.Started"),
    ("relevance", "thumbs-up", "Platforms.Sort.Relevance"),
    ("published", "clock", "Platforms.Sort.Published"),
    ("views", "arrow-down-wide-short", "Platforms.Sort.Views"),
    ("top_day", "fire", "Platforms.Sort.Top Day"),
    ("top_week", "fire", "Platforms.Sort.Top Week"),
    ("top_month", "fire", "Platforms.Sort.Top Month"),
    ("top_all", "fire", "Platforms.Sort.Top All"),
];

/// Every video type, with the i18n key of its name.
pub const VIDEO_TYPES: [(&str, &str); 3] = [
    ("archive", "Platforms.Video Type.Archive"),
    ("highlight", "Platforms.Video Type.Highlight"),
    ("upload", "Platforms.Video Type.Upload"),
];

/// The icon glyph for a sort, if it is a known one.
pub fn sort_icon(sort: &str) -> Option<&'static str> {
    SORTS
        .iter()
        .find(|(name, _, _)| *name == sort)
        .map(|(_, icon, _)| *icon)
}

/// The sort value to emit: choosing the default sort clears it
/// from the query (`undefined`).
pub fn sort_change<'a>(chosen: &'a str, default_sort: &str) -> Option<&'a str> {
    if chosen == default_sort {
        None
    } else {
        Some(chosen)
    }
}

/// The type value to emit: the empty "All" choice clears it.
pub fn type_change(chosen: &str) -> Option<&str> {
    if chosen.is_empty() {
        None
    } else {
        Some(chosen)
    }
}

/// The type select's value: the filter, or "All" when unset.
pub fn type_value(filter_type: Option<&str>) -> &str {
    filter_type.unwrap_or(ALL)
}

/// The language select's values: the chosen languages, or just
/// "All" when none are chosen.
pub fn language_values<'a>(languages: &[&'a str]) -> Vec<&'a str> {
    if languages.is_empty() {
        vec![ALL]
    } else {
        languages.to_vec()
    }
}

/// The languages to emit for a multi-select change: checking
/// "All" while some language was chosen clears the rest, and
/// checking another language unchecks "All".
pub fn languages_change<'a>(values: &[&'a str], current_count: usize) -> Vec<&'a str> {
    let all_checked = values.contains(&ALL) && current_count > 0;
    if all_checked {
        Vec::new()
    } else {
        values
            .iter()
            .copied()
            .filter(|value| *value != ALL)
            .collect()
    }
}

/// Whether the tag search field shows: the platform must opt in
/// and actually provide a tag search.
pub fn searches_tags(options_tags: bool, has_tag_search: bool) -> bool {
    options_tags && has_tag_search
}

/// Whether typing schedules a tag search: blank text clears the
/// suggestions instead.
pub fn schedules_tag_search(text: &str) -> bool {
    !text.trim().is_empty()
}

/// Tag suggestions with the already-selected tags removed.
pub fn fresh_suggestions<'a>(suggestions: &[&'a str], selected: &[&str]) -> Vec<&'a str> {
    suggestions
        .iter()
        .copied()
        .filter(|tag| !selected.contains(tag))
        .collect()
}

/// The tag list to emit when adding typed text: trimmed, ignored
/// when blank or already selected in any letter case. `None`
/// means emit nothing (the field still clears either way).
pub fn add_tag<'a>(selected: &[&'a str], text: &'a str) -> Option<Vec<&'a str>> {
    let tag = text.trim();
    if tag.is_empty() || selected.iter().any(|value| value.eq_ignore_ascii_case(tag)) {
        None
    } else {
        let mut next = selected.to_vec();
        next.push(tag);
        Some(next)
    }
}

/// The tag list to emit when a chip's remove button is clicked.
pub fn remove_tag<'a>(selected: &[&'a str], tag: &str) -> Vec<&'a str> {
    selected
        .iter()
        .copied()
        .filter(|value| *value != tag)
        .collect()
}

/// Whether a language code is the catch-all that sorts last,
/// after the named languages.
pub fn is_other_language(code: &str) -> bool {
    code == OTHER_LANGUAGE_CODE
}

/// Whether a language code takes the app's own name instead of
/// the locale display name.
pub fn uses_own_language_name(code: &str) -> bool {
    code == SIGN_LANGUAGE_CODE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_icons() {
        assert_eq!(sort_icon("viewers"), Some("arrow-down-wide-short"));
        assert_eq!(
            sort_icon("viewers_ascending"),
            Some("arrow-down-short-wide")
        );
        assert_eq!(sort_icon("top_all"), Some("fire"));
        assert_eq!(sort_icon("started"), Some("clock"));
        assert_eq!(sort_icon("bogus"), None);
        assert_eq!(std::hint::black_box(SORTS.len()), 10);
    }

    #[test]
    fn sort_and_type_changes_clear_to_none() {
        assert_eq!(sort_change("viewers", "viewers"), None);
        assert_eq!(sort_change("started", "viewers"), Some("started"));
        assert_eq!(type_change(""), None);
        assert_eq!(type_change("archive"), Some("archive"));
        assert_eq!(type_value(None), "");
        assert_eq!(type_value(Some("upload")), "upload");
    }

    #[test]
    fn language_values_and_changes() {
        assert_eq!(language_values(&[]), vec![""]);
        assert_eq!(language_values(&["en", "de"]), vec!["en", "de"]);
        // Checking All with languages chosen clears them.
        assert_eq!(languages_change(&["en", ""], 1), Vec::<&str>::new());
        // Checking a language unchecks All.
        assert_eq!(languages_change(&["", "en"], 0), vec!["en"]);
        assert_eq!(languages_change(&["en", "de"], 1), vec!["en", "de"]);
        assert_eq!(languages_change(&[], 2), Vec::<&str>::new());
    }

    #[test]
    fn tag_search_gating() {
        assert!(searches_tags(true, true));
        assert!(!searches_tags(true, false));
        assert!(!searches_tags(false, true));
        assert!(schedules_tag_search("speedrun"));
        assert!(!schedules_tag_search("  "));
    }

    #[test]
    fn tag_suggestions_add_and_remove() {
        assert_eq!(fresh_suggestions(&["a", "b", "c"], &["b"]), vec!["a", "c"]);
        assert_eq!(add_tag(&["a"], " b "), Some(vec!["a", "b"]));
        assert_eq!(add_tag(&["a"], "   "), None);
        // Duplicate in another letter case is ignored.
        assert_eq!(add_tag(&["Speedrun"], "speedrun"), None);
        assert_eq!(remove_tag(&["a", "b", "c"], "b"), vec!["a", "c"]);
        assert_eq!(remove_tag(&["a"], "zzz"), vec!["a"]);
    }

    #[test]
    fn special_language_codes() {
        assert!(is_other_language("other"));
        assert!(!is_other_language("en"));
        assert!(uses_own_language_name("ase"));
        assert!(!uses_own_language_name("en"));
    }
}
