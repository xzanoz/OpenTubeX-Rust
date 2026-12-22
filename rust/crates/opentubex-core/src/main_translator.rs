//! Main-process translator decisions, ported from
//! `src/main/mainTranslator.js`.
//!
//! Caller boundary: Electron, the file system, YAML and brotli decoding,
//! settings, locale composition, and plural selection stay with the
//! caller. This module holds the choices around them: which locale is
//! current, which locale files to load and from where, which failures
//! make a translator incomplete and worth retrying, how a message is
//! looked up and its parameters filled in, and when a cached translator
//! is reused, replaced, or dropped. No JavaScript unit test covers this
//! file, so the tests below follow the branches of the source.

pub const FALLBACK_LOCALE: &str = "en-US";

/// Which set of locale messages to load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocaleSource {
    Human,
    Ai,
}

/// The directory a locale's messages load from, under `static/`.
pub fn locale_directory(source: LocaleSource) -> &'static str {
    match source {
        LocaleSource::Human => "locales",
        LocaleSource::Ai => "locales/ai",
    }
}

/// The file a locale's messages load from, relative to the app root the
/// caller resolves against: YAML in development, brotli-compressed JSON
/// otherwise. The caller joins it under `static/` in development and
/// under the bundled `static/` beside the main process otherwise.
pub fn locale_file_name(locale: &str, source: LocaleSource, development: bool) -> String {
    let extension = if development { "yaml" } else { "json.br" };
    format!("{}/{locale}.{extension}", locale_directory(source))
}

/// The current locale: the stored one, unless it is missing, not a
/// string, or `"system"`, in which case the system locale is resolved
/// the same way the renderer resolves it, falling back to `en-US`.
/// `stored` is `None` for a stored value that is not a string, and
/// `resolved_system` is what resolving the system locale gave.
pub fn current_locale<'a>(stored: Option<&'a str>, resolved_system: Option<&'a str>) -> &'a str {
    match stored {
        Some(locale) if locale != "system" => locale,
        _ => resolved_system.unwrap_or(FALLBACK_LOCALE),
    }
}

/// The base language of a locale, before the first `-`.
pub fn base_locale(locale: &str) -> &str {
    locale.split('-').next().unwrap_or(locale)
}

/// The locales whose human messages are loaded, in order, without
/// repeats: the current locale, its base, and the fallback.
pub fn candidate_locales(current: &str) -> Vec<&str> {
    let mut candidates = Vec::new();
    for locale in [current, base_locale(current), FALLBACK_LOCALE] {
        if !locale.is_empty() && !candidates.contains(&locale) {
            candidates.push(locale);
        }
    }
    candidates
}

/// The locales whose AI completions are loaded when they are enabled:
/// the current locale and its base, without repeats. Complete locales do
/// not have an AI overlay, so failures here are ignored.
pub fn ai_candidate_locales(current: &str) -> Vec<&str> {
    let mut candidates = Vec::new();
    for locale in [current, base_locale(current)] {
        if !locale.is_empty() && !candidates.contains(&locale) {
            candidates.push(locale);
        }
    }
    candidates
}

/// Whether failing to load a locale's human messages makes the translator
/// incomplete, to be tried again when next needed. Missing base locales
/// are expected, but the current and fallback files should load.
pub fn load_failure_is_required(locale: &str, current: &str) -> bool {
    locale == current || locale == FALLBACK_LOCALE
}

/// Whether the fallback messages join the lookup after the current
/// locale's: only for another locale, and only when they loaded.
pub fn fallback_joins_lookup(current: &str, fallback_loaded: bool) -> bool {
    current != FALLBACK_LOCALE && fallback_loaded
}

/// A node of a locale's nested messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocaleMessage<'a> {
    Text(&'a str),
    Group(&'a [(&'a str, LocaleMessage<'a>)]),
    /// A value that is neither a string nor an object, or a missing key.
    Other,
}

/// The message for a dotted key, walking nested groups segment by
/// segment; anything that is not a string at the end is no message.
pub fn get_locale_message<'a>(key: &str, messages: &LocaleMessage<'a>) -> Option<&'a str> {
    let mut current = messages;
    for segment in key.split('.') {
        match current {
            LocaleMessage::Group(entries) => {
                current = entries
                    .iter()
                    .find(|(name, _)| *name == segment)
                    .map_or(&LocaleMessage::Other, |(_, value)| value);
            }
            _ => return None,
        }
    }
    match current {
        LocaleMessage::Text(message) => Some(message),
        _ => None,
    }
}

/// Fills `{name}` parameters into a message, replacing every occurrence.
/// The caller stringifies number parameters first, as the source does.
pub fn fill_parameters(message: &str, parameters: &[(&str, &str)]) -> String {
    parameters
        .iter()
        .fold(message.to_string(), |text, (name, value)| {
            text.replace(&format!("{{{name}}}"), value)
        })
}

/// One locale's messages in lookup order, with the plural selection the
/// caller performs for that locale. A plural choice that selects no form
/// skips the locale, as in the source.
pub struct LocaleMessages<'a> {
    pub locale: &'a str,
    pub messages: LocaleMessage<'a>,
}

/// Translates a key: the first locale with a message for it wins, its
/// plural form is selected when a choice is given, parameters are filled
/// in, and a key no locale has translates to itself. An empty message
/// counts as missing, as in the source. `select_plural` stands in for
/// the caller's plural selection for a locale.
pub fn translate(
    key: &str,
    parameters: &[(&str, &str)],
    plural_choice: Option<i64>,
    locales: &[LocaleMessages<'_>],
    select_plural: impl Fn(&str, &str, i64) -> Option<String>,
) -> String {
    for entry in locales {
        let Some(message) = get_locale_message(key, &entry.messages).filter(|m| !m.is_empty())
        else {
            continue;
        };
        let selected = match plural_choice {
            None => message.to_string(),
            Some(choice) => match select_plural(entry.locale, message, choice) {
                Some(selected) => selected,
                None => continue,
            },
        };
        return fill_parameters(&selected, parameters);
    }
    key.to_string()
}

/// What asking for the main translator does with the cached one. The
/// translator loads once instead of for every dialog; a language change
/// while it loads replaces it, so callers wait for the newest one, and an
/// incomplete translator is tried again the next time one is needed. A
/// load that fails outright gives the untranslated translator, which is
/// itself incomplete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TranslatorCacheStep {
    /// Start loading, then wait for it.
    Load,
    /// The cached translator was replaced while waiting; wait again.
    WaitForNewest,
    /// Hand back the translator and keep it cached.
    Reuse,
    /// Hand back the translator but drop the cache, so loading is tried
    /// again next time.
    ReuseAndRetryNextTime,
}

/// `cached` is whether a load is cached or in flight, `replaced` whether
/// the cached load changed while waiting for it, and `incomplete`
/// whether the loaded translator missed a required locale.
pub fn translator_cache_step(
    cached: bool,
    replaced: bool,
    incomplete: bool,
) -> TranslatorCacheStep {
    if !cached {
        TranslatorCacheStep::Load
    } else if replaced {
        TranslatorCacheStep::WaitForNewest
    } else if incomplete {
        TranslatorCacheStep::ReuseAndRetryNextTime
    } else {
        TranslatorCacheStep::Reuse
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_locale_prefers_stored_then_system_then_fallback() {
        assert_eq!(current_locale(Some("id"), Some("ms")), "id");
        assert_eq!(current_locale(Some("system"), Some("ms-MY")), "ms-MY");
        assert_eq!(current_locale(None, Some("ms-MY")), "ms-MY");
        assert_eq!(current_locale(Some("system"), None), "en-US");
        assert_eq!(current_locale(None, None), "en-US");
    }

    #[test]
    fn candidate_locales_deduplicate_in_order() {
        assert_eq!(candidate_locales("id-ID"), ["id-ID", "id", "en-US"]);
        assert_eq!(candidate_locales("en-US"), ["en-US", "en"]);
        assert_eq!(candidate_locales("id"), ["id", "en-US"]);
        assert_eq!(ai_candidate_locales("id-ID"), ["id-ID", "id"]);
        assert_eq!(ai_candidate_locales("id"), ["id"]);
    }

    #[test]
    fn locale_files_follow_source_and_build() {
        assert_eq!(
            locale_file_name("id", LocaleSource::Human, true),
            "locales/id.yaml"
        );
        assert_eq!(
            locale_file_name("id", LocaleSource::Ai, false),
            "locales/ai/id.json.br"
        );
    }

    #[test]
    fn only_current_and_fallback_failures_are_required() {
        assert!(load_failure_is_required("id-ID", "id-ID"));
        assert!(load_failure_is_required("en-US", "id-ID"));
        assert!(!load_failure_is_required("id", "id-ID"));
        assert!(fallback_joins_lookup("id-ID", true));
        assert!(!fallback_joins_lookup("id-ID", false));
        assert!(!fallback_joins_lookup("en-US", true));
    }

    #[test]
    fn translates_with_fallback_parameters_and_plurals() {
        let current = LocaleMessages {
            locale: "id-ID",
            messages: LocaleMessage::Group(&[
                (
                    "dialog",
                    LocaleMessage::Group(&[("close", LocaleMessage::Text("Tutup {name}"))]),
                ),
                ("items", LocaleMessage::Text("plural forms")),
                ("empty", LocaleMessage::Text("")),
            ]),
        };
        let fallback = LocaleMessages {
            locale: "en-US",
            messages: LocaleMessage::Group(&[
                (
                    "dialog",
                    LocaleMessage::Group(&[("close", LocaleMessage::Text("Close {name}"))]),
                ),
                ("empty", LocaleMessage::Text("Empty")),
            ]),
        };
        let locales = [current, fallback];
        let no_plural = |_: &str, _: &str, _: i64| None;
        assert_eq!(
            translate("dialog.close", &[("name", "x")], None, &locales, no_plural),
            "Tutup x"
        );
        // An empty message counts as missing and falls through.
        assert_eq!(translate("empty", &[], None, &locales, no_plural), "Empty");
        // A key no locale has translates to itself.
        assert_eq!(
            translate("missing.key", &[], None, &locales, no_plural),
            "missing.key"
        );
        // A plural choice selecting no form skips the locale.
        assert_eq!(
            translate("items", &[], Some(2), &locales, |locale, _, choice| {
                (locale == "en-US").then(|| format!("{choice} items"))
            }),
            "items"
        );
        assert_eq!(
            translate("items", &[], Some(2), &locales, |_, _, choice| {
                Some(format!("{choice} item"))
            }),
            "2 item"
        );
    }

    #[test]
    fn cache_loads_waits_and_retries_incomplete_translators() {
        assert_eq!(
            translator_cache_step(false, false, false),
            TranslatorCacheStep::Load
        );
        assert_eq!(
            translator_cache_step(true, true, false),
            TranslatorCacheStep::WaitForNewest
        );
        assert_eq!(
            translator_cache_step(true, false, true),
            TranslatorCacheStep::ReuseAndRetryNextTime
        );
        assert_eq!(
            translator_cache_step(true, false, false),
            TranslatorCacheStep::Reuse
        );
    }
}
