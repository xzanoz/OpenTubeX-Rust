//! Port of `src/renderer/store/modules/player.js` (pure logic).
//!
//! Caller boundary: fetching the locale JSON, freezing it
//! (`Object.freeze`), wrapping the path with `createStaticDataURL`,
//! and committing the mutation stay with the caller; this module
//! owns the locale path and the cache shape. The source keeps the
//! cache in a plain object (a `Map` is planned after the Vue 3 and
//! Pinia migrations), so entries keep first-insertion order and
//! re-caching a locale replaces its data in place. There is no
//! JavaScript unit test for this module; the tests below follow the
//! source.

/// The action that loads and caches one player locale.
pub const CACHE_PLAYER_LOCALE_ACTION: &str = "cachePlayerLocale";

/// The mutation that stores the fetched locale data.
pub const ADD_PLAYER_LOCALE_TO_CACHE_MUTATION: &str = "addPlayerLocaleToCache";

/// The path `cachePlayerLocale` hands to `createStaticDataURL`:
/// `/static/shaka-player-locales/${locale}.json`.
pub fn player_locale_path(locale: &str) -> String {
    format!("/static/shaka-player-locales/{locale}.json")
}

/// The module state: `cachedPlayerLocales`, keyed by locale.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayerState<T> {
    cached_player_locales: Vec<(String, T)>,
}

impl<T> PlayerState<T> {
    pub fn new() -> Self {
        Self {
            cached_player_locales: Vec::new(),
        }
    }

    /// The cached data for a locale, or `None` while it was never
    /// cached.
    pub fn cached_player_locale(&self, locale: &str) -> Option<&T> {
        self.cached_player_locales
            .iter()
            .find(|(cached, _)| cached == locale)
            .map(|(_, data)| data)
    }

    /// The cached locales in first-insertion order.
    pub fn cached_locales(&self) -> Vec<&str> {
        self.cached_player_locales
            .iter()
            .map(|(locale, _)| locale.as_str())
            .collect()
    }

    /// `addPlayerLocaleToCache`: `state.cachedPlayerLocales[locale] =
    /// data`, replacing any earlier data for the locale.
    pub fn add_player_locale_to_cache(&mut self, locale: &str, data: T) {
        if let Some((_, cached)) = self
            .cached_player_locales
            .iter_mut()
            .find(|(cached, _)| cached == locale)
        {
            *cached = data;
        } else {
            self.cached_player_locales.push((locale.to_string(), data));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_path_names_the_shaka_locale_file() {
        assert_eq!(
            player_locale_path("en"),
            "/static/shaka-player-locales/en.json"
        );
        assert_eq!(
            player_locale_path("pt-BR"),
            "/static/shaka-player-locales/pt-BR.json"
        );
    }

    #[test]
    fn cache_starts_empty() {
        let state: PlayerState<&str> = PlayerState::new();
        assert_eq!(state.cached_player_locale("en"), None);
        assert!(state.cached_locales().is_empty());
    }

    #[test]
    fn caching_a_locale_again_replaces_it_in_place() {
        let mut state = PlayerState::new();
        state.add_player_locale_to_cache("en", "first");
        state.add_player_locale_to_cache("id", "indonesian");
        state.add_player_locale_to_cache("en", "second");
        assert_eq!(state.cached_player_locale("en"), Some(&"second"));
        assert_eq!(state.cached_locales(), ["en", "id"]);
    }
}
