//! Pure rules from `src/renderer/store/modules/utils.js`: cache limits
//! and eviction, session search history, per-tab cache pruning, and
//! the small validation helpers around the store state.
//!
//! Caller boundary: Vuex state, reactivity, i18n, storage loading,
//! and settings-window morphing stay with the caller; this module
//! only decides validity, eviction counts, and key retention.

pub const CHANNEL_THUMBNAIL_CACHE_LIMIT: usize = 200;
pub const VIDEO_AVATAR_CACHE_LIMIT: usize = 200;
/// Every rendered video card adds an entry; far more than any feed
/// keeps mounted, so evicting the oldest never blanks a visible card.
pub const DE_ARROW_CACHE_LIMIT: usize = 5000;
/// Each search keeps every loaded page, so a session keeps only the
/// most recently loaded ones.
pub const MAX_SESSION_SEARCHES: usize = 30;
pub const TRENDING_PAGES: [&str; 4] = ["gaming", "music", "sports", "podcasts"];
pub const PLAYLIST_PROMPT_REQUIRED_KEYS: [&str; 3] = ["videoId", "title", "lengthSeconds"];
pub const PLAYLIST_PROMPT_ERROR: &str = "Incorrect videos data passed when opening playlist prompt";
/// The tab key shared by every cache that is not per-tab.
pub const DEFAULT_TAB_ID: &str = "web";

/// A YouTube channel ID: `UC` plus 22 word or dash characters.
pub fn is_youtube_channel_id(id: &str) -> bool {
    id.len() == 24
        && id.starts_with("UC")
        && id[2..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The comment a post link highlights, from its `lc` query value:
/// kept only when it is word characters, dots, and dashes.
pub fn linked_comment_id(lc: Option<&str>) -> Option<&str> {
    lc.filter(|id| {
        !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
    })
}

/// The keys a playlist-prompt video is missing, in required order.
pub fn missing_playlist_prompt_keys<'a>(present_keys: &[&str]) -> Vec<&'a str> {
    PLAYLIST_PROMPT_REQUIRED_KEYS
        .iter()
        .copied()
        .filter(|key| !present_keys.contains(key))
        .collect()
}

/// Default search settings for a tab that has none yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchSettings {
    pub prioritize: &'static str,
    pub time: &'static str,
    pub kind: &'static str,
    pub duration: &'static str,
    pub features: Vec<String>,
}

pub fn default_search_settings() -> SearchSettings {
    SearchSettings {
        prioritize: "relevance",
        time: "",
        kind: "all",
        duration: "",
        features: Vec::new(),
    }
}

/// A TV's remote also comes with the TV layout on other devices.
pub fn is_television(television: bool, tv_layout: bool) -> bool {
    television || tv_layout
}

/// Trending data is served only for the region it was fetched for;
/// another region sees the empty cache.
pub fn trending_for_region<'a, T>(
    cached_region: Option<&str>,
    region: &str,
    cache: &'a T,
    empty: &'a T,
) -> &'a T {
    if cached_region == Some(region) {
        cache
    } else {
        empty
    }
}

/// The playlist autoplay choice counts only for its own session key.
pub fn playlist_autoplay(choice: Option<(&str, bool)>, key: Option<&str>) -> Option<bool> {
    match (choice, key) {
        (Some((choice_key, autoplay)), Some(key)) if choice_key == key => Some(autoplay),
        _ => None,
    }
}

/// Setting the autoplay choice is ignored without a key or a value.
pub fn should_store_playlist_autoplay(key: Option<&str>, autoplay: Option<bool>) -> bool {
    key.is_some() && autoplay.is_some()
}

/// How many oldest entries a bounded cache evicts before inserting a
/// new key: one at the limit, none below it or for an existing key.
/// The DeArrow cache evicts the same way, in bulk after overshoot.
pub fn evictions_before_insert(size: usize, limit: usize, is_new: bool) -> usize {
    if !is_new {
        return 0;
    }
    (size + 1).saturating_sub(limit)
}

/// A thumbnail or avatar cache write is skipped for empty input or an
/// unchanged value.
pub fn cache_write_needed(id: &str, value: &str, current: Option<&str>) -> bool {
    !id.is_empty() && !value.is_empty() && current != Some(value)
}

/// DeArrow video entries are added only when absent; thumbnail
/// entries replace an existing entry in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeArrowWrite {
    Skip,
    Replace,
    Insert,
}

pub fn de_arrow_video_write(already_cached: bool) -> DeArrowWrite {
    if already_cached {
        DeArrowWrite::Skip
    } else {
        DeArrowWrite::Insert
    }
}

pub fn de_arrow_thumbnail_write(already_cached: bool) -> DeArrowWrite {
    if already_cached {
        DeArrowWrite::Replace
    } else {
        DeArrowWrite::Insert
    }
}

/// Two session searches are the same when the query and filters match
/// and the spell-correction flag matches, defaulting to true.
pub fn same_session_search(
    query_a: &str,
    query_b: &str,
    filters_match: bool,
    spell_correction_a: Option<bool>,
    spell_correction_b: Option<bool>,
) -> bool {
    query_a == query_b
        && filters_match
        && spell_correction_a.unwrap_or(true) == spell_correction_b.unwrap_or(true)
}

/// A repeated search moves to the end; a new one appends and the
/// oldest fall off past the session limit. Returns the index the
/// entry ends at and how many oldest entries to drop.
pub fn session_search_placement(
    history_len: usize,
    existing_index: Option<usize>,
) -> (usize, usize) {
    match existing_index {
        Some(_) => (history_len.saturating_sub(1), 0),
        None => {
            let new_len = history_len + 1;
            let dropped = new_len.saturating_sub(MAX_SESSION_SEARCHES);
            (new_len - 1 - dropped, dropped)
        }
    }
}

/// Removing a session search drops only the matching query and
/// filters; everything else stays.
pub fn keep_session_search(query_matches: bool, filters_match: bool) -> bool {
    !query_matches || !filters_match
}

/// A settings-window section payload normalizes to a request object:
/// a bare string names the section, `None` clears the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsSectionRequest<'a> {
    pub section: &'a str,
    pub tab: Option<&'a str>,
    pub subpage: Option<&'a str>,
}

pub fn settings_section_request<'a>(
    section: Option<&'a str>,
    tab: Option<&'a str>,
    subpage: Option<&'a str>,
) -> Option<SettingsSectionRequest<'a>> {
    section.map(|section| SettingsSectionRequest {
        section,
        tab,
        subpage,
    })
}

/// Changing region resets the trending cache before storing the page.
pub fn trending_region_changed(cached_region: Option<&str>, region: &str) -> bool {
    cached_region != Some(region)
}

/// Per-tab caches keep the shared `web` tab and tabs that still exist.
pub fn keep_tab_cache_entry(tab_id: &str, live_tab_ids: &[&str]) -> bool {
    tab_id == DEFAULT_TAB_ID || live_tab_ids.contains(&tab_id)
}

/// A null cache value deletes the entry instead of storing it.
pub fn cache_value_stored<T>(value: Option<&T>) -> bool {
    value.is_some()
}

pub fn any_prompt_open(open_prompts: usize) -> bool {
    open_prompts > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_id_and_comment_id_shapes() {
        assert!(is_youtube_channel_id("UCabcdefghijklmnopqrstuv"));
        assert!(!is_youtube_channel_id("UCshort"));
        assert!(!is_youtube_channel_id("XXabcdefghijklmnopqrstuv"));
        assert!(!is_youtube_channel_id("UCabcdefghijklmnopqrstu!"));
        assert_eq!(
            linked_comment_id(Some("Ugkx.abc-1_2")),
            Some("Ugkx.abc-1_2")
        );
        assert_eq!(linked_comment_id(Some("a b")), None);
        assert_eq!(linked_comment_id(Some("")), None);
        assert_eq!(linked_comment_id(None), None);
    }

    #[test]
    fn playlist_prompt_keys() {
        assert!(missing_playlist_prompt_keys(&["videoId", "title", "lengthSeconds"]).is_empty());
        assert_eq!(
            missing_playlist_prompt_keys(&["videoId"]),
            ["title", "lengthSeconds"]
        );
    }

    #[test]
    fn defaults_and_getter_rules() {
        let settings = default_search_settings();
        assert_eq!(settings.prioritize, "relevance");
        assert_eq!(settings.kind, "all");
        assert!(settings.features.is_empty());
        assert!(is_television(false, true));
        assert!(!is_television(false, false));
        assert_eq!(trending_for_region(Some("US"), "US", &1, &0), &1);
        assert_eq!(trending_for_region(Some("US"), "DE", &1, &0), &0);
        assert_eq!(trending_for_region(None, "DE", &1, &0), &0);
        assert_eq!(playlist_autoplay(Some(("k", true)), Some("k")), Some(true));
        assert_eq!(playlist_autoplay(Some(("k", true)), Some("other")), None);
        assert_eq!(playlist_autoplay(Some(("k", true)), None), None);
        assert!(should_store_playlist_autoplay(Some("k"), Some(false)));
        assert!(!should_store_playlist_autoplay(None, Some(true)));
        assert!(!should_store_playlist_autoplay(Some("k"), None));
    }

    #[test]
    fn cache_eviction_counts() {
        assert_eq!(
            evictions_before_insert(
                CHANNEL_THUMBNAIL_CACHE_LIMIT,
                CHANNEL_THUMBNAIL_CACHE_LIMIT,
                true
            ),
            1
        );
        assert_eq!(
            evictions_before_insert(10, CHANNEL_THUMBNAIL_CACHE_LIMIT, true),
            0
        );
        assert_eq!(
            evictions_before_insert(
                CHANNEL_THUMBNAIL_CACHE_LIMIT,
                CHANNEL_THUMBNAIL_CACHE_LIMIT,
                false
            ),
            0
        );
        assert_eq!(
            evictions_before_insert(DE_ARROW_CACHE_LIMIT + 3, DE_ARROW_CACHE_LIMIT, true),
            4
        );
        assert!(cache_write_needed("id", "url", None));
        assert!(!cache_write_needed("id", "url", Some("url")));
        assert!(!cache_write_needed("", "url", None));
        assert!(!cache_write_needed("id", "", None));
        assert_eq!(de_arrow_video_write(true), DeArrowWrite::Skip);
        assert_eq!(de_arrow_video_write(false), DeArrowWrite::Insert);
        assert_eq!(de_arrow_thumbnail_write(true), DeArrowWrite::Replace);
    }

    #[test]
    fn session_search_history_rules() {
        assert!(same_session_search("cats", "cats", true, None, Some(true)));
        assert!(!same_session_search(
            "cats",
            "cats",
            true,
            Some(false),
            None
        ));
        assert!(!same_session_search("cats", "dogs", true, None, None));
        assert!(!same_session_search("cats", "cats", false, None, None));
        assert_eq!(session_search_placement(5, Some(1)), (4, 0));
        assert_eq!(session_search_placement(5, None), (5, 0));
        assert_eq!(
            session_search_placement(MAX_SESSION_SEARCHES, None),
            (MAX_SESSION_SEARCHES - 1, 1)
        );
        assert!(!keep_session_search(true, true));
        assert!(keep_session_search(true, false));
        assert!(keep_session_search(false, true));
    }

    #[test]
    fn section_region_and_tab_rules() {
        assert_eq!(
            settings_section_request(Some("player"), None, None),
            Some(SettingsSectionRequest {
                section: "player",
                tab: None,
                subpage: None
            })
        );
        assert_eq!(settings_section_request(None, Some("tab"), None), None);
        assert!(trending_region_changed(Some("US"), "DE"));
        assert!(!trending_region_changed(Some("US"), "US"));
        assert!(keep_tab_cache_entry("web", &[]));
        assert!(keep_tab_cache_entry("tab-1", &["tab-1"]));
        assert!(!keep_tab_cache_entry("tab-2", &["tab-1"]));
        assert!(cache_value_stored(Some(&1)));
        assert!(!cache_value_stored::<i32>(None));
        assert!(any_prompt_open(1));
        assert!(!any_prompt_open(0));
    }
}
