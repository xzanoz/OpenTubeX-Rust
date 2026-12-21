//! Family-friendly search cache invalidation, ported from the
//! `showFamilyFriendlyOnly` side-effect handler in
//! `src/renderer/store/modules/settings.js` and its watcher in
//! `src/renderer/views/SearchPage/SearchPage.vue`.
//!
//! Cached search results were requested with the previous restriction, so
//! changing the setting drops the session search history, and enabling it
//! searches again instead of keeping unrestricted results. The caller owns
//! the store commit and the actual search; this module only decides both.

/// The commit the settings side effect makes whenever the setting changes:
/// the mutation name and the (now empty) session search history.
pub fn on_show_family_friendly_only_changed() -> (&'static str, Vec<String>) {
    ("setSessionSearchHistory", Vec::new())
}

/// A search to run again after the setting was enabled, mirroring the
/// `checkSearchCache` payload (route search settings stay with the caller).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchAgain {
    pub query: String,
    pub spell_correction: bool,
}

/// Whether enabling family-friendly results searches `processed_query`
/// again. Disabling it keeps the results on screen. `spell_correction_query`
/// is the route's `spellCorrection` query value, if any.
pub fn search_again(
    enabled: bool,
    processed_query: &str,
    spell_correction_query: Option<&str>,
) -> Option<SearchAgain> {
    enabled.then(|| SearchAgain {
        query: processed_query.to_string(),
        spell_correction: spell_correction_query != Some("false"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enabling_family_friendly_results_drops_searches_cached_under_the_other_setting() {
        assert_eq!(
            on_show_family_friendly_only_changed(),
            ("setSessionSearchHistory", Vec::<String>::new())
        );
    }

    #[test]
    fn enabling_family_friendly_results_searches_again_instead_of_keeping_unrestricted_results() {
        // The watcher behaves the same for every backend.
        for _api_used in ["local", "invidious", "yt-dlp"] {
            assert_eq!(search_again(false, "query", None), None);
            assert_eq!(
                search_again(true, "query", None).map(|search| search.query),
                Some("query".to_string())
            );
        }
        assert!(
            search_again(true, "query", Some("true"))
                .unwrap()
                .spell_correction
        );
        assert!(
            !search_again(true, "query", Some("false"))
                .unwrap()
                .spell_correction
        );
    }
}
