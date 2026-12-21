//! Search history entry resolution, ported from `src/search-history.js`:
//! `resolveSearchHistoryEntry` and the pure helpers it uses. Behavior
//! matches the JavaScript original, including the JSON-encoded entry key
//! behind generated IDs, so IDs stay interchangeable with the renderer.
//! The unit tests below mirror `tests/unit/search-history-resolve.test.mjs`
//! plus the resolution rules documented in the JavaScript source.
//!
//! The JavaScript helpers accept loosely typed objects (imports can contain
//! anything) and drop non-string fields. Here the raw input structs carry
//! `Option`s for fields that may be absent; values of the wrong type cannot
//! be represented, so that filtering is left to whoever builds the raw
//! structs from untrusted data.

/// Link entries open a video or channel instead of searching for their
/// query, the pasted link.
pub const SEARCH_HISTORY_LINK_TYPES: [&str; 2] = ["video", "channel"];

/// A validated link type, one of [`SEARCH_HISTORY_LINK_TYPES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkType {
    Video,
    Channel,
}

impl LinkType {
    pub fn as_str(self) -> &'static str {
        match self {
            LinkType::Video => "video",
            LinkType::Channel => "channel",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "video" => Some(LinkType::Video),
            "channel" => Some(LinkType::Channel),
            _ => None,
        }
    }
}

/// Search filters as they may arrive: any field can be absent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawSearchSettings {
    pub prioritize: Option<String>,
    pub time: Option<String>,
    pub type_: Option<String>,
    pub duration: Option<String>,
    pub features: Option<Vec<String>>,
}

/// Search filters with every field present, as stored on an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchSettings {
    pub prioritize: String,
    pub time: String,
    pub type_: String,
    pub duration: String,
    /// Deduplicated and sorted, as in the JavaScript original.
    pub features: Vec<String>,
}

/// The JavaScript `DEFAULT_SEARCH_SETTINGS`.
impl Default for SearchSettings {
    fn default() -> Self {
        SearchSettings {
            prioritize: "relevance".to_string(),
            time: String::new(),
            type_: "all".to_string(),
            duration: String::new(),
            features: Vec::new(),
        }
    }
}

/// A search history entry as it may arrive: a new save has a query and
/// maybe no ID yet, a saved entry has an ID and maybe no query (older
/// entries used the ID as the query). `link_type` is still unvalidated.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawSearchHistoryEntry {
    pub id: Option<String>,
    pub query: Option<String>,
    /// Milliseconds since the epoch, as in the JavaScript original.
    pub last_updated_at: i64,
    pub search_settings: Option<RawSearchSettings>,
    pub link_type: Option<String>,
    pub title: Option<String>,
}

/// A search history entry after normalization. `id` is absent only before
/// resolution assigns or reuses one; [`resolve_search_history_entry`]
/// always returns an entry with an ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHistoryEntry {
    pub id: Option<String>,
    pub query: String,
    pub last_updated_at: i64,
    pub search_settings: SearchSettings,
    pub link_type: Option<LinkType>,
    pub title: Option<String>,
}

pub fn normalize_search_settings(search_settings: Option<&RawSearchSettings>) -> SearchSettings {
    let defaults = SearchSettings::default();
    let Some(settings) = search_settings else {
        return defaults;
    };
    let mut features: Vec<String> = Vec::new();
    if let Some(raw_features) = &settings.features {
        for feature in raw_features {
            if !features.contains(feature) {
                features.push(feature.clone());
            }
        }
        // JavaScript's default sort compares UTF-16 code units.
        features.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    }
    SearchSettings {
        prioritize: settings.prioritize.clone().unwrap_or(defaults.prioritize),
        time: settings.time.clone().unwrap_or(defaults.time),
        type_: settings.type_.clone().unwrap_or(defaults.type_),
        duration: settings.duration.clone().unwrap_or(defaults.duration),
        features,
    }
}

pub fn get_search_history_entry_query(entry: &RawSearchHistoryEntry) -> &str {
    entry
        .query
        .as_deref()
        .or(entry.id.as_deref())
        .unwrap_or_default()
}

/// The identity of one use of a query: the query plus its filter preset,
/// JSON-encoded exactly as `JSON.stringify` encodes the array in the
/// JavaScript original.
pub fn get_search_history_entry_key(
    query: &str,
    search_settings: Option<&RawSearchSettings>,
) -> String {
    key_from_normalized(query, &normalize_search_settings(search_settings))
}

fn key_from_normalized(query: &str, settings: &SearchSettings) -> String {
    let mut key = String::from("[");
    push_json_string(&mut key, query);
    for field in [
        &settings.prioritize,
        &settings.time,
        &settings.type_,
        &settings.duration,
    ] {
        key.push(',');
        push_json_string(&mut key, field);
    }
    key.push_str(",[");
    for (index, feature) in settings.features.iter().enumerate() {
        if index > 0 {
            key.push(',');
        }
        push_json_string(&mut key, feature);
    }
    key.push_str("]]");
    key
}

pub fn get_search_history_entry_key_from_entry(entry: &RawSearchHistoryEntry) -> String {
    get_search_history_entry_key(
        get_search_history_entry_query(entry),
        entry.search_settings.as_ref(),
    )
}

pub fn get_search_history_entry_id(
    query: &str,
    search_settings: Option<&RawSearchSettings>,
) -> String {
    format!(
        "search-history:{}",
        get_search_history_entry_key(query, search_settings)
    )
}

/// Keeps `link_type` and `title` only when they are valid, as imports can
/// contain anything. Clients that predate them ignore both and show the link.
pub fn normalize_search_history_entry(entry: &RawSearchHistoryEntry) -> SearchHistoryEntry {
    let link_type = entry.link_type.as_deref().and_then(LinkType::parse);
    let title = match (link_type, &entry.title) {
        (Some(_), Some(title)) if !title.trim().is_empty() => Some(title.clone()),
        _ => None,
    };
    SearchHistoryEntry {
        id: entry.id.clone(),
        query: get_search_history_entry_query(entry).to_string(),
        last_updated_at: entry.last_updated_at,
        search_settings: normalize_search_settings(entry.search_settings.as_ref()),
        link_type,
        title,
    }
}

/// Preserve an existing ID for a matching query and filter preset. A matching
/// entry saved later keeps its newer date and title.
pub fn resolve_search_history_entry(
    entry: &RawSearchHistoryEntry,
    existing_entries: &[RawSearchHistoryEntry],
) -> SearchHistoryEntry {
    let mut resolved = normalize_search_history_entry(entry);
    let entry_key = key_from_normalized(&resolved.query, &resolved.search_settings);
    // Only entries with the same query need their full key built.
    let existing = existing_entries.iter().find(|candidate| {
        get_search_history_entry_query(candidate) == resolved.query
            && get_search_history_entry_key_from_entry(candidate) == entry_key
    });

    resolved.id = existing
        .and_then(|existing| existing.id.clone())
        .or_else(|| resolved.id.take())
        .or_else(|| Some(format!("search-history:{entry_key}")));
    let Some(existing) = existing else {
        return resolved;
    };

    // A link save that waited for its title can finish after a newer save of the same link.
    let is_newer = existing.last_updated_at > resolved.last_updated_at;
    if is_newer {
        resolved.last_updated_at = existing.last_updated_at;
    }
    let existing_title = match resolved.link_type {
        Some(link_type) if existing.link_type.as_deref() == Some(link_type.as_str()) => {
            normalize_search_history_entry(existing).title
        }
        _ => None,
    };
    if existing_title.is_some() && (is_newer || resolved.title.is_none()) {
        resolved.title = existing_title;
    }
    resolved
}

/// Appends `value` as a JSON string, escaping exactly what
/// `JSON.stringify` escapes. Lone surrogates cannot occur in a Rust
/// `String`, so no `\udXXX` handling is needed.
fn push_json_string(out: &mut String, value: &str) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(id: Option<&str>, query: Option<&str>, last_updated_at: i64) -> RawSearchHistoryEntry {
        RawSearchHistoryEntry {
            id: id.map(str::to_string),
            query: query.map(str::to_string),
            last_updated_at,
            ..Default::default()
        }
    }

    fn with_time(entry: &mut RawSearchHistoryEntry, time: &str) {
        entry.search_settings = Some(RawSearchSettings {
            time: Some(time.to_string()),
            ..Default::default()
        });
    }

    // Mirrors tests/unit/search-history-resolve.test.mjs. The JavaScript
    // test counts filter reads through a getter to prove only same-query
    // entries get their key built; that short-circuit is structural here,
    // so this mirrors the observable outcome instead.
    #[test]
    fn new_search_reuses_id_of_same_query_and_filters_only() {
        let mut existing: Vec<RawSearchHistoryEntry> = (0..5_000)
            .map(|index| {
                let mut entry = raw(
                    Some(&format!("entry-{index}")),
                    Some(&format!("query {index}")),
                    index,
                );
                with_time(&mut entry, "today");
                entry
            })
            .collect();
        let mut same_query_week = raw(Some("same-query-week"), Some("query 1"), 1);
        with_time(&mut same_query_week, "week");
        existing.push(same_query_week);

        let mut entry = raw(None, Some("query 1"), 10);
        with_time(&mut entry, "week");
        let resolved = resolve_search_history_entry(&entry, &existing);
        assert_eq!(resolved.id.as_deref(), Some("same-query-week"));

        let mut entry = raw(None, Some("query 2"), 10);
        with_time(&mut entry, "year");
        let created = resolve_search_history_entry(&entry, &existing);
        assert!(created
            .id
            .as_deref()
            .unwrap()
            .starts_with("search-history:"));
    }

    #[test]
    fn generated_id_is_the_json_key_with_defaults_filled_in() {
        let entry = raw(None, Some("cats"), 10);
        let resolved = resolve_search_history_entry(&entry, &[]);
        assert_eq!(
            resolved.id.as_deref(),
            Some("search-history:[\"cats\",\"relevance\",\"\",\"all\",\"\",[]]")
        );
        assert_eq!(resolved.search_settings, SearchSettings::default());
    }

    #[test]
    fn key_escapes_like_json_stringify() {
        let key = get_search_history_entry_key("a\"b\\c\nd\u{0001}é", None);
        assert_eq!(
            key,
            "[\"a\\\"b\\\\c\\nd\\u0001é\",\"relevance\",\"\",\"all\",\"\",[]]"
        );
    }

    #[test]
    fn normalize_settings_fills_each_missing_field_and_sorts_features() {
        let settings = normalize_search_settings(Some(&RawSearchSettings {
            time: Some("week".to_string()),
            features: Some(vec![
                "live".to_string(),
                "hd".to_string(),
                "live".to_string(),
            ]),
            ..Default::default()
        }));
        assert_eq!(settings.prioritize, "relevance");
        assert_eq!(settings.time, "week");
        assert_eq!(settings.type_, "all");
        assert_eq!(settings.duration, "");
        assert_eq!(settings.features, ["hd", "live"]);
        assert_eq!(normalize_search_settings(None), SearchSettings::default());
    }

    #[test]
    fn feature_order_does_not_change_the_key() {
        let mut a = raw(None, Some("cats"), 10);
        a.search_settings = Some(RawSearchSettings {
            features: Some(vec!["live".to_string(), "hd".to_string()]),
            ..Default::default()
        });
        let mut b = raw(Some("existing"), Some("cats"), 1);
        b.search_settings = Some(RawSearchSettings {
            features: Some(vec!["hd".to_string(), "live".to_string(), "hd".to_string()]),
            ..Default::default()
        });
        let resolved = resolve_search_history_entry(&a, &[b]);
        assert_eq!(resolved.id.as_deref(), Some("existing"));
    }

    #[test]
    fn legacy_entry_without_query_matches_by_id() {
        let existing = raw(Some("cats"), None, 1);
        let entry = raw(None, Some("cats"), 10);
        let resolved = resolve_search_history_entry(&entry, &[existing]);
        assert_eq!(resolved.id.as_deref(), Some("cats"));
        assert_eq!(resolved.query, "cats");
    }

    #[test]
    fn own_id_is_kept_without_a_match_and_existing_id_wins_with_one() {
        let entry = raw(Some("own"), Some("cats"), 10);
        let resolved = resolve_search_history_entry(&entry, &[]);
        assert_eq!(resolved.id.as_deref(), Some("own"));

        let existing = raw(Some("existing"), Some("cats"), 1);
        let resolved = resolve_search_history_entry(&entry, &[existing]);
        assert_eq!(resolved.id.as_deref(), Some("existing"));
    }

    #[test]
    fn newer_existing_link_keeps_its_date_and_title() {
        let mut existing = raw(Some("link"), Some("https://youtu.be/x"), 20);
        existing.link_type = Some("video".to_string());
        existing.title = Some("Newer title".to_string());
        let mut entry = raw(None, Some("https://youtu.be/x"), 10);
        entry.link_type = Some("video".to_string());
        entry.title = Some("Older title".to_string());

        let resolved = resolve_search_history_entry(&entry, &[existing]);
        assert_eq!(resolved.id.as_deref(), Some("link"));
        assert_eq!(resolved.last_updated_at, 20);
        assert_eq!(resolved.title.as_deref(), Some("Newer title"));
    }

    #[test]
    fn older_existing_title_fills_in_only_when_the_new_save_has_none() {
        let mut existing = raw(Some("link"), Some("https://youtu.be/x"), 1);
        existing.link_type = Some("channel".to_string());
        existing.title = Some("Saved title".to_string());

        let mut untitled = raw(None, Some("https://youtu.be/x"), 10);
        untitled.link_type = Some("channel".to_string());
        let resolved = resolve_search_history_entry(&untitled, std::slice::from_ref(&existing));
        assert_eq!(resolved.last_updated_at, 10);
        assert_eq!(resolved.title.as_deref(), Some("Saved title"));

        let mut titled = untitled.clone();
        titled.title = Some("Fresh title".to_string());
        let resolved = resolve_search_history_entry(&titled, &[existing]);
        assert_eq!(resolved.title.as_deref(), Some("Fresh title"));
    }

    #[test]
    fn title_is_not_carried_across_link_types() {
        let mut existing = raw(Some("link"), Some("https://youtu.be/x"), 20);
        existing.link_type = Some("channel".to_string());
        existing.title = Some("Channel title".to_string());
        let mut entry = raw(None, Some("https://youtu.be/x"), 10);
        entry.link_type = Some("video".to_string());

        let resolved = resolve_search_history_entry(&entry, &[existing]);
        assert_eq!(resolved.last_updated_at, 20);
        assert_eq!(resolved.title, None);
    }

    #[test]
    fn invalid_link_type_and_blank_title_are_dropped() {
        let mut entry = raw(None, Some("cats"), 10);
        entry.link_type = Some("playlist".to_string());
        entry.title = Some("Title".to_string());
        let normalized = normalize_search_history_entry(&entry);
        assert_eq!(normalized.link_type, None);
        assert_eq!(normalized.title, None);

        entry.link_type = Some("video".to_string());
        entry.title = Some("   ".to_string());
        let normalized = normalize_search_history_entry(&entry);
        assert_eq!(normalized.link_type, Some(LinkType::Video));
        assert_eq!(normalized.title, None);
    }
}
