//! Creating a local Innertube session, ported from `createInnertube`,
//! `getLocalContentLanguage` and its watcher, `getLocalSignatureTimestamp`,
//! and `getLocalSearchSuggestions` in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: youtubei.js, the store, i18n, the player cache, and
//! the fetch itself stay with the caller, which passes the options and
//! flags these decisions read and builds the session they describe. The
//! content-language resolution itself is ported in `content_language`;
//! this module owns what a change of it does. No JavaScript unit test
//! covers session creation directly, so the tests follow the source
//! branches.

/// The suggestions endpoint rejects queries longer than this, in
/// UTF-16 code units as JavaScript counts string length.
pub const SEARCH_CHAR_LIMIT: usize = 100;

/// What creating a session was asked for, with the source's defaults
/// already applied by [`SessionOptions::default`]: a lightweight
/// session, no location, safety mode off, the default client, the
/// session generated locally, the plain local fetch, no signal, and the
/// content language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionOptions {
    /// Decode streaming URLs too, at the cost of more requests.
    pub with_player: bool,
    pub location: Option<String>,
    pub safety_mode: bool,
    pub client_type: Option<String>,
    pub generate_session_locally: bool,
    /// A custom fetch replaces the local API fetch.
    pub has_custom_fetch: bool,
    /// A signal cancels the session's requests.
    pub has_signal: bool,
    /// The YouTube `hl` code; `None` reads the content language.
    pub language: Option<String>,
}

impl Default for SessionOptions {
    fn default() -> Self {
        Self {
            with_player: false,
            location: None,
            safety_mode: false,
            client_type: None,
            generate_session_locally: true,
            has_custom_fetch: false,
            has_signal: false,
            language: None,
        }
    }
}

/// Which player cache a session gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerCacheKind {
    /// No player, so no cache.
    None,
    /// Electron's on-disk player cache.
    Electron,
    /// The in-memory universal cache, unpersisted.
    Universal,
}

/// The `Innertube.create` configuration the options produce.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionConfig {
    pub player_cache: PlayerCacheKind,
    /// Always off: a reused session would link requests together, so
    /// every session is new.
    pub enable_session_cache: bool,
    /// Retrieving the config is the remote session's cost; generating
    /// locally skips it.
    pub retrieve_innertube_config: bool,
    pub retrieve_player: bool,
    pub language: String,
    pub location: Option<String>,
    pub enable_safety_mode: bool,
    pub client_type: Option<String>,
    /// The fetch is wrapped so the signal joins each request's own.
    pub wrap_fetch_with_signal: bool,
    pub generate_session_locally: bool,
}

/// The session configuration for `options` on this platform.
/// `content_language` is the resolved content language, used when the
/// options name none.
pub fn session_config(
    options: &SessionOptions,
    is_electron: bool,
    content_language: &str,
) -> SessionConfig {
    SessionConfig {
        player_cache: if !options.with_player {
            PlayerCacheKind::None
        } else if is_electron {
            PlayerCacheKind::Electron
        } else {
            PlayerCacheKind::Universal
        },
        enable_session_cache: false,
        retrieve_innertube_config: !options.generate_session_locally,
        retrieve_player: options.with_player,
        language: options
            .language
            .clone()
            .unwrap_or_else(|| content_language.to_string()),
        location: options.location.clone(),
        enable_safety_mode: options.safety_mode,
        client_type: options.client_type.clone(),
        wrap_fetch_with_signal: options.has_signal,
        generate_session_locally: options.generate_session_locally,
    }
}

/// Which signal a wrapped session fetch sends: the request's own joined
/// with the session's when it has one, else the session's alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionFetchSignal {
    SessionOnly,
    JoinedWithRequest,
}

pub fn session_fetch_signal(request_has_signal: bool) -> SessionFetchSignal {
    if request_has_signal {
        SessionFetchSignal::JoinedWithRequest
    } else {
        SessionFetchSignal::SessionOnly
    }
}

/// Whether the content-language watcher is installed at all: only
/// where the local API is supported.
pub fn content_language_watcher_installed(supports_local_api: bool) -> bool {
    supports_local_api
}

/// What a content-language change does: cached searches are in the
/// previous language, so a real change clears the session search
/// history; the new language is remembered either way.
pub fn language_change_clears_search_history(previous: &str, current: &str) -> bool {
    previous != current
}

/// The signature timestamp of the current player script, which the
/// signed-in TV player needs: the player's, or `None` without a player.
pub fn signature_timestamp(player_timestamp: Option<i64>) -> Option<i64> {
    player_timestamp
}

/// Whether search suggestions are requested at all: an over-long query
/// answers empty without a session. Length counts UTF-16 code units,
/// as the source's `query.length` does.
pub fn search_suggestions_requested(query: &str) -> bool {
    query.encode_utf16().count() <= SEARCH_CHAR_LIMIT
}

/// Whether original channel names are preferred: only when translation
/// avoidance covers the whole app.
pub fn prefer_original_channel_names(avoid_translation: &str) -> bool {
    avoid_translation == "entire_app"
}

/// Whether the player-script evaluator shim is installed: only where
/// the local API is supported.
pub fn player_script_shim_installed(supports_local_api: bool) -> bool {
    supports_local_api
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lightweight_session_is_the_default() {
        let config = session_config(&SessionOptions::default(), true, "en");
        assert_eq!(config.player_cache, PlayerCacheKind::None);
        assert!(!config.enable_session_cache);
        assert!(!config.retrieve_innertube_config);
        assert!(!config.retrieve_player);
        assert_eq!(config.language, "en");
        assert_eq!(config.location, None);
        assert!(!config.enable_safety_mode);
        assert_eq!(config.client_type, None);
        assert!(!config.wrap_fetch_with_signal);
        assert!(config.generate_session_locally);
    }

    #[test]
    fn a_player_session_caches_by_platform() {
        let options = SessionOptions {
            with_player: true,
            ..SessionOptions::default()
        };
        assert_eq!(
            session_config(&options, true, "en").player_cache,
            PlayerCacheKind::Electron
        );
        assert_eq!(
            session_config(&options, false, "en").player_cache,
            PlayerCacheKind::Universal
        );
        assert!(session_config(&options, false, "en").retrieve_player);
    }

    #[test]
    fn a_remote_session_retrieves_the_config() {
        let options = SessionOptions {
            generate_session_locally: false,
            language: Some("de".to_string()),
            location: Some("DE".to_string()),
            safety_mode: true,
            client_type: Some("ANDROID".to_string()),
            has_signal: true,
            has_custom_fetch: true,
            ..SessionOptions::default()
        };
        let config = session_config(&options, false, "en");
        assert!(config.retrieve_innertube_config);
        assert!(!config.generate_session_locally);
        // An explicit language wins over the content language.
        assert_eq!(config.language, "de");
        assert_eq!(config.location.as_deref(), Some("DE"));
        assert!(config.enable_safety_mode);
        assert_eq!(config.client_type.as_deref(), Some("ANDROID"));
        assert!(config.wrap_fetch_with_signal);
    }

    #[test]
    fn a_session_signal_joins_the_requests_own() {
        assert_eq!(
            session_fetch_signal(true),
            SessionFetchSignal::JoinedWithRequest
        );
        assert_eq!(session_fetch_signal(false), SessionFetchSignal::SessionOnly);
    }

    #[test]
    fn a_language_change_clears_cached_searches() {
        assert!(language_change_clears_search_history("en", "de"));
        assert!(!language_change_clears_search_history("en", "en"));
        assert!(content_language_watcher_installed(true));
        assert!(!content_language_watcher_installed(false));
        assert!(player_script_shim_installed(true));
        assert!(!player_script_shim_installed(false));
    }

    #[test]
    fn the_signature_timestamp_needs_a_player() {
        assert_eq!(signature_timestamp(Some(19_900)), Some(19_900));
        assert_eq!(signature_timestamp(None), None);
    }

    #[test]
    fn over_long_queries_get_no_suggestions() {
        assert!(search_suggestions_requested(""));
        assert!(search_suggestions_requested(&"a".repeat(100)));
        assert!(!search_suggestions_requested(&"a".repeat(101)));
        // An astral character counts as two UTF-16 units.
        assert!(search_suggestions_requested(&"🎵".repeat(50)));
        assert!(!search_suggestions_requested(&"🎵".repeat(51)));
    }

    #[test]
    fn original_names_only_for_whole_app_avoidance() {
        assert!(prefer_original_channel_names("entire_app"));
        assert!(!prefer_original_channel_names("titles"));
        assert!(!prefer_original_channel_names(""));
    }
}
