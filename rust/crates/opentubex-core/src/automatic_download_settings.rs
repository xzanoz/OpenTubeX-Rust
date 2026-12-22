//! Port of `src/renderer/components/Settings/Downloads/AutomaticDownloadSettings.vue`.
//! Vue reactivity, store dispatch, JSON parsing, and rule normalization stay
//! with the caller; this module holds the pure editor rules.

use std::collections::BTreeMap;

/// Rule editors mount in batches so large subscription lists open quickly.
pub const CHANNELS_PER_PAGE: usize = 24;
/// A rule with this template downloads no media (thumbnails only).
pub const NO_MEDIA_TEMPLATE: &str = "none";
pub const CHARGING_CONDITION: &str = "charging";

/// Rules can save thumbnails without downloading media, and vice versa.
pub fn media_downloads_enabled(supports_yt_dlp: bool, enable_downloads: bool) -> bool {
    supports_yt_dlp && enable_downloads
}

pub fn thumbnail_saving_enabled(supports_folder: bool, enable_saving: bool) -> bool {
    supports_folder && enable_saving
}

/// Toggling require-charging keeps other conditions, such as the unmetered
/// network condition synced settings can hold for Android; charging moves
/// to the end when turned on.
pub fn update_require_charging(conditions: &[&str], value: bool) -> Vec<String> {
    let mut next: Vec<String> = conditions
        .iter()
        .filter(|condition| **condition != CHARGING_CONDITION)
        .map(|condition| condition.to_string())
        .collect();
    if value {
        next.push(CHARGING_CONDITION.to_string());
    }
    next
}

/// Channels sort by name, falling back to id.
pub fn channel_sort_key<'a>(name: &'a str, id: &'a str) -> &'a str {
    if name.is_empty() {
        id
    } else {
        name
    }
}

pub fn enabled_rule_count(channel_ids: &[&str], rule_channel_ids: &[&str]) -> usize {
    channel_ids
        .iter()
        .filter(|id| rule_channel_ids.contains(id))
        .count()
}

/// A stored custom-template value that is not an array reads as empty; the
/// caller parses JSON and passes whether the result was an array.
pub fn custom_templates_or_empty<T>(parsed: Option<Vec<T>>) -> Vec<T> {
    parsed.unwrap_or_default()
}

/// Template values: built-ins, then customs, then No Media Download last.
pub fn template_values(builtin_values: &[&str], custom_names: &[&str]) -> Vec<String> {
    let mut values: Vec<String> = builtin_values.iter().map(|v| v.to_string()).collect();
    values.extend(custom_names.iter().map(|name| format!("template:{name}")));
    values.push(NO_MEDIA_TEMPLATE.to_string());
    values
}

pub fn downloads_media(media_enabled: bool, rule_template: &str) -> bool {
    media_enabled && rule_template != NO_MEDIA_TEMPLATE
}

/// Enabling a channel inserts a fresh rule stamped `enabled_at`; disabling
/// removes it. The caller fills in the default rule fields.
pub fn set_channel_enabled(
    rules: &mut BTreeMap<String, i64>,
    channel_id: &str,
    enabled: bool,
    enabled_at: i64,
) {
    if enabled {
        rules.insert(channel_id.to_string(), enabled_at);
    } else {
        rules.remove(channel_id);
    }
}

/// A field edit must not re-enable a rule removed by another writer:
/// returns `false` and changes nothing when the rule is absent.
pub fn update_rule_fields<T>(
    rules: &mut BTreeMap<String, T>,
    channel_id: &str,
    apply: impl FnOnce(&mut T),
) -> bool {
    match rules.get_mut(channel_id) {
        Some(rule) => {
            apply(rule);
            true
        }
        None => false,
    }
}

/// Thumbnails are saved for uploads published from now on, like media from
/// when the rule was enabled: turning it on stamps the time, turning it
/// off keeps the old stamp. Returns (save_thumbnail, new stamp if any).
pub fn update_save_thumbnail(value: bool, now: i64) -> (bool, Option<i64>) {
    if value {
        (true, Some(now))
    } else {
        (false, None)
    }
}

/// A number field stores `None` for empty, non-finite, or non-positive
/// input, mirroring `Number(value)` in the source.
pub fn parse_rule_number(value: &str) -> Option<f64> {
    if value.is_empty() {
        return None;
    }
    let number: f64 = value.trim().parse().ok()?;
    if number.is_finite() && number > 0.0 {
        Some(number)
    } else {
        None
    }
}

pub fn display_number(value: Option<f64>) -> String {
    value.map_or_else(String::new, |number| format!("{number}"))
}

/// Pending editor edits clear only when no newer save has started.
pub fn pending_clears(sequence: u64, latest_sequence: u64) -> bool {
    sequence == latest_sequence
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enablement_and_conditions() {
        assert!(media_downloads_enabled(true, true));
        assert!(!media_downloads_enabled(false, true));
        assert!(thumbnail_saving_enabled(true, true));
        assert!(!thumbnail_saving_enabled(true, false));
        assert_eq!(
            update_require_charging(&["unmetered", "charging"], true),
            vec!["unmetered", "charging"]
        );
        assert_eq!(
            update_require_charging(&["charging", "unmetered"], false),
            vec!["unmetered"]
        );
        assert_eq!(update_require_charging(&[], true), vec!["charging"]);
    }

    #[test]
    fn channels_and_templates() {
        assert_eq!(channel_sort_key("Zed", "UC1"), "Zed");
        assert_eq!(channel_sort_key("", "UC1"), "UC1");
        assert_eq!(enabled_rule_count(&["a", "b", "c"], &["b", "x"]), 1);
        assert_eq!(custom_templates_or_empty::<i32>(None), Vec::<i32>::new());
        assert_eq!(custom_templates_or_empty(Some(vec![1])), vec![1]);
        assert_eq!(
            template_values(&["video:best"], &["Mine"]),
            vec!["video:best", "template:Mine", "none"]
        );
        assert!(downloads_media(true, "video:best"));
        assert!(!downloads_media(true, "none"));
        assert!(!downloads_media(false, "video:best"));
    }

    #[test]
    fn rule_edits() {
        let mut rules = BTreeMap::new();
        set_channel_enabled(&mut rules, "UC1", true, 100);
        assert_eq!(rules.get("UC1"), Some(&100));
        // A field edit on a removed rule changes nothing.
        assert!(!update_rule_fields(&mut rules, "UC2", |stamp| *stamp = 5));
        assert!(update_rule_fields(&mut rules, "UC1", |stamp| *stamp = 200));
        assert_eq!(rules.get("UC1"), Some(&200));
        set_channel_enabled(&mut rules, "UC1", false, 300);
        assert!(rules.is_empty());
        assert_eq!(update_save_thumbnail(true, 42), (true, Some(42)));
        assert_eq!(update_save_thumbnail(false, 42), (false, None));
        assert!(pending_clears(3, 3));
        assert!(!pending_clears(2, 3));
    }

    #[test]
    fn number_fields() {
        assert_eq!(parse_rule_number(""), None);
        assert_eq!(parse_rule_number("abc"), None);
        assert_eq!(parse_rule_number("0"), None);
        assert_eq!(parse_rule_number("-5"), None);
        assert_eq!(parse_rule_number("inf"), None);
        assert_eq!(parse_rule_number(" 30 "), Some(30.0));
        assert_eq!(parse_rule_number("1.5"), Some(1.5));
        assert_eq!(display_number(None), "");
        assert_eq!(display_number(Some(30.0)), "30");
        assert_eq!(display_number(Some(1.5)), "1.5");
    }
}
