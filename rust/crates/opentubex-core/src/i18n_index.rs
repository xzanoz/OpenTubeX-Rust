//! Port of the pure logic in `src/renderer/i18n/index.js`: the fallback
//! locale map, base-locale lookup, locale message URLs, the human/AI
//! message load decisions, startup preload selection, and the
//! AI-completion toggle with its composition revision.
//!
//! Caller boundary: fetching, `localStorage`, the vue-i18n instance, and
//! message composition stay with the caller. It supplies the active
//! locale list (`static/locales/activeLocales.json`), the AI locale set
//! and build flags (`process.env`), and turns a message path into a URL
//! with `createStaticDataURL`. There is no JS unit test for this module;
//! the tests below come from the source branches.

pub const DEFAULT_LOCALE: &str = "en-US";
pub const STARTUP_LOCALE_KEY: &str = "opentubex-startup-locale";

/// The `fallbackLocale` map given to vue-i18n, as configured: regional
/// Spanish and Portuguese fall back to their base language, everything
/// else to en-US.
pub fn fallback_locales(locale: &str) -> &'static [&'static str] {
    match locale {
        // es-AR -> es -> en-US
        "es-AR" => &["es"],
        // es-MX -> es -> en-US
        "es-MX" => &["es"],
        // pt-BR -> pt -> en-US
        "pt-BR" => &["pt"],
        // pt-PT -> pt -> en-US
        "pt-PT" => &["pt"],
        // any -> en-US
        _ => &[DEFAULT_LOCALE],
    }
}

/// `getBaseLocale`: the part before the first `-`, when it differs from
/// the locale and is itself an active locale.
pub fn base_locale(locale: &str, active_locales: &[&str]) -> Option<String> {
    let base = locale.split('-').next().unwrap_or(locale);
    if base != locale && active_locales.contains(&base) {
        Some(base.to_string())
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocaleSource {
    Human,
    Ai,
}

/// The path `fetchLocaleMessages` hands to `createStaticDataURL`:
/// brotli-compressed JSON in packaged Electron builds, plain JSON
/// elsewhere.
pub fn locale_messages_path(
    locale: &str,
    source: LocaleSource,
    is_electron: bool,
    is_development: bool,
) -> String {
    let directory = match source {
        LocaleSource::Ai => "locales/ai",
        LocaleSource::Human => "locales",
    };
    let extension = if is_electron && !is_development {
        "json.br"
    } else {
        "json"
    };
    format!("/static/{directory}/{locale}.{extension}")
}

/// The error `fetchLocaleMessages` throws for a non-OK response.
pub fn locale_load_error(locale: &str, source: LocaleSource, status: u16) -> String {
    let source = match source {
        LocaleSource::Ai => "ai",
        LocaleSource::Human => "human",
    };
    format!("Unable to load {source} locale \"{locale}\": {status}")
}

/// What a message load does before any fetch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocaleLoad {
    /// Already loaded; resolves with the cached messages.
    Cached,
    /// A request is in flight; resolves with that same request.
    InFlight,
    /// Start the fetch.
    Fetch,
    /// AI completions do not exist for this locale; resolves with null.
    Unavailable,
}

/// `loadHumanMessages`'s decision.
pub fn human_locale_load(cached: bool, in_flight: bool) -> LocaleLoad {
    if cached {
        LocaleLoad::Cached
    } else if in_flight {
        LocaleLoad::InFlight
    } else {
        LocaleLoad::Fetch
    }
}

/// `loadAIMessages`'s decision.
pub fn ai_locale_load(has_ai_locale: bool, cached: bool, in_flight: bool) -> LocaleLoad {
    if !has_ai_locale {
        LocaleLoad::Unavailable
    } else {
        human_locale_load(cached, in_flight)
    }
}

/// How a settled locale request updates the caches, mirroring the
/// identity check against the in-flight request: a request that was
/// replaced while it ran (hot reload) must not overwrite newer messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocaleSettle {
    /// Still the current request: cache the messages (human) or the
    /// failure result, and drop the in-flight entry.
    Apply,
    /// Replaced meanwhile: keep whatever is cached now, falling back to
    /// this request's own result only when nothing is cached.
    KeepNewer,
}

pub fn locale_settle(still_current_request: bool) -> LocaleSettle {
    if still_current_request {
        LocaleSettle::Apply
    } else {
        LocaleSettle::KeepNewer
    }
}

/// The locales one composition loads: the locale and its base language
/// when it has one (`recomposeLocale`).
pub fn locales_to_load(locale: &str, active_locales: &[&str]) -> Vec<String> {
    match base_locale(locale, active_locales) {
        Some(base) => vec![locale.to_string(), base],
        None => vec![locale.to_string()],
    }
}

/// `preloadStartupLocales`'s selection, in load order: the English
/// fallback and the locale of the last launch (plus its base language),
/// so they arrive while the settings that name the locale are still being
/// read. `stored_locale` is the caller's `localStorage` read, `None`
/// when storage was unavailable or empty.
pub fn startup_locales(stored_locale: Option<&str>, active_locales: &[&str]) -> Vec<String> {
    let mut locales = vec![DEFAULT_LOCALE.to_string()];
    if let Some(locale) = stored_locale {
        if active_locales.contains(&locale) {
            if !locales.iter().any(|known| known == locale) {
                locales.push(locale.to_string());
            }
            if let Some(base) = base_locale(locale, active_locales) {
                if !locales.contains(&base) {
                    locales.push(base);
                }
            }
        }
    }
    locales
}

/// `loadLocale`'s guard: the error it logs for an unknown locale, or
/// `None` when the locale may load.
pub fn unknown_locale_error(locale: &str, active_locales: &[&str]) -> Option<String> {
    if active_locales.contains(&locale) {
        None
    } else {
        Some(format!("Unable to load unknown locale: \"{locale}\""))
    }
}

/// The AI-completion state: whether completions are enabled, the
/// composition revision, and every locale requested so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AiCompletions {
    enabled: bool,
    revision: u64,
    requested_locales: Vec<String>,
}

impl AiCompletions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// `loadLocale` records the locale before composing it.
    pub fn request_locale(&mut self, locale: &str) {
        if !self.requested_locales.iter().any(|known| known == locale) {
            self.requested_locales.push(locale.to_string());
        }
    }

    /// `setAITranslationCompletionsEnabled`: apply the persisted
    /// preference to every catalog used by the current renderer. Returns
    /// the locales to recompose, or `None` when nothing changed. The
    /// revision bump prevents a slower, older request from winning when
    /// the setting is toggled quickly; a composition that started under
    /// an older revision restarts instead of applying.
    pub fn set_enabled(&mut self, enabled: bool) -> Option<Vec<String>> {
        if enabled == self.enabled {
            return None;
        }
        self.enabled = enabled;
        self.revision += 1;
        Some(self.requested_locales.clone())
    }

    /// A hot-reload locale update also bumps the revision and recomposes
    /// every requested locale.
    pub fn hot_reload(&mut self) -> Vec<String> {
        self.revision += 1;
        self.requested_locales.clone()
    }

    /// Whether a composition that started at `revision` may still apply.
    pub fn composition_is_current(&self, revision: u64) -> bool {
        revision == self.revision
    }
}

/// A hot-reload message's routing (`freetube-locale-update`): which cache
/// the updated locales land in, and whether the translation percentages
/// update with them (human updates only, when present).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotReloadPlan {
    pub source: LocaleSource,
    pub update_percentages: bool,
}

pub fn hot_reload_plan(source: Option<&str>, has_translation_percentages: bool) -> HotReloadPlan {
    let source = if source == Some("ai") {
        LocaleSource::Ai
    } else {
        LocaleSource::Human
    };
    HotReloadPlan {
        source,
        update_percentages: source == LocaleSource::Human && has_translation_percentages,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTIVE: &[&str] = &["en-US", "es", "es-AR", "pt", "pt-BR", "de", "zh-Hans"];

    #[test]
    fn fallback_map() {
        assert_eq!(fallback_locales("es-AR"), ["es"]);
        assert_eq!(fallback_locales("es-MX"), ["es"]);
        assert_eq!(fallback_locales("pt-BR"), ["pt"]);
        assert_eq!(fallback_locales("pt-PT"), ["pt"]);
        assert_eq!(fallback_locales("de"), ["en-US"]);
        assert_eq!(fallback_locales("en-US"), ["en-US"]);
    }

    #[test]
    fn base_locale_lookup() {
        assert_eq!(base_locale("es-AR", ACTIVE).as_deref(), Some("es"));
        assert_eq!(base_locale("es", ACTIVE), None);
        // The base must itself be active.
        assert_eq!(base_locale("fr-FR", ACTIVE), None);
        assert_eq!(base_locale("zh-Hans", ACTIVE), None);
    }

    #[test]
    fn message_paths_and_errors() {
        assert_eq!(
            locale_messages_path("de", LocaleSource::Human, false, false),
            "/static/locales/de.json"
        );
        assert_eq!(
            locale_messages_path("de", LocaleSource::Ai, false, true),
            "/static/locales/ai/de.json"
        );
        assert_eq!(
            locale_messages_path("de", LocaleSource::Human, true, false),
            "/static/locales/de.json.br"
        );
        assert_eq!(
            locale_messages_path("de", LocaleSource::Human, true, true),
            "/static/locales/de.json"
        );
        assert_eq!(
            locale_load_error("de", LocaleSource::Ai, 404),
            "Unable to load ai locale \"de\": 404"
        );
        assert_eq!(
            locale_load_error("de", LocaleSource::Human, 500),
            "Unable to load human locale \"de\": 500"
        );
    }

    #[test]
    fn load_decisions() {
        assert_eq!(human_locale_load(true, true), LocaleLoad::Cached);
        assert_eq!(human_locale_load(false, true), LocaleLoad::InFlight);
        assert_eq!(human_locale_load(false, false), LocaleLoad::Fetch);
        assert_eq!(ai_locale_load(false, true, true), LocaleLoad::Unavailable);
        assert_eq!(ai_locale_load(true, false, false), LocaleLoad::Fetch);
        assert_eq!(locale_settle(true), LocaleSettle::Apply);
        assert_eq!(locale_settle(false), LocaleSettle::KeepNewer);
    }

    #[test]
    fn composition_and_startup_selection() {
        assert_eq!(locales_to_load("es-AR", ACTIVE), ["es-AR", "es"]);
        assert_eq!(locales_to_load("de", ACTIVE), ["de"]);
        assert_eq!(startup_locales(None, ACTIVE), ["en-US"]);
        assert_eq!(startup_locales(Some("xx"), ACTIVE), ["en-US"]);
        assert_eq!(startup_locales(Some("en-US"), ACTIVE), ["en-US"]);
        assert_eq!(startup_locales(Some("de"), ACTIVE), ["en-US", "de"]);
        assert_eq!(
            startup_locales(Some("pt-BR"), ACTIVE),
            ["en-US", "pt-BR", "pt"]
        );
        assert_eq!(unknown_locale_error("de", ACTIVE), None);
        assert_eq!(
            unknown_locale_error("xx", ACTIVE).as_deref(),
            Some("Unable to load unknown locale: \"xx\"")
        );
    }

    #[test]
    fn ai_completion_toggle_and_revision() {
        let mut completions = AiCompletions::new();
        assert!(!completions.enabled());
        assert_eq!(completions.set_enabled(false), None);
        completions.request_locale("de");
        completions.request_locale("de");
        completions.request_locale("es-AR");
        let revision = completions.revision();
        assert_eq!(
            completions.set_enabled(true),
            Some(vec!["de".to_string(), "es-AR".to_string()])
        );
        assert!(completions.enabled());
        assert!(!completions.composition_is_current(revision));
        assert!(completions.composition_is_current(completions.revision()));
        assert_eq!(completions.set_enabled(true), None);
        assert_eq!(completions.hot_reload(), ["de", "es-AR"]);
        assert_eq!(
            completions.set_enabled(false),
            Some(vec!["de".to_string(), "es-AR".to_string()])
        );
    }

    #[test]
    fn hot_reload_routing() {
        assert_eq!(
            hot_reload_plan(None, true),
            HotReloadPlan {
                source: LocaleSource::Human,
                update_percentages: true
            }
        );
        assert_eq!(
            hot_reload_plan(Some("ai"), true),
            HotReloadPlan {
                source: LocaleSource::Ai,
                update_percentages: false
            }
        );
        assert!(!hot_reload_plan(Some("human"), false).update_percentages);
    }
}
