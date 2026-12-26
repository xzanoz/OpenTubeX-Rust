//! Pure loading of a chosen locale from `static/locales/*.yaml` text.
//!
//! The shell owns transport: it lists the locale files, resolves the
//! settings code with [`resolve_locale_code`], fetches that code's YAML
//! plus `en-US.yaml`, and hands both texts to [`load_locale`]. Nothing
//! here fetches, reads files, or knows where the YAML came from.

use super::{fallback_code, normalize_locale_code, Locale, DEFAULT_LOCALE};

/// A code safe to turn into a file name / URL segment: ASCII
/// letters, digits, and interior hyphens only (`en-US`, `zh-Hant`).
/// Anything else (path separators, `..`, query markers, spaces)
/// must never reach a fetch URL built from it.
fn is_safe_locale_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 35
        && !code.starts_with('-')
        && !code.ends_with('-')
        && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Locale codes available from `static/locales` file names: the stem
/// of each `*.yaml`/`*.yml` name (paths allowed), sorted and deduped.
/// Other entries (`activeLocales.json`, the `ai` directory) are ignored.
pub fn available_locale_codes<'a>(file_names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut codes: Vec<String> = file_names
        .into_iter()
        .filter_map(|name| {
            let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
            let lower = base.to_ascii_lowercase();
            let stem_len = lower
                .strip_suffix(".yaml")
                .or_else(|| lower.strip_suffix(".yml"))?
                .len();
            let stem = &base[..stem_len];
            is_safe_locale_code(stem).then(|| stem.to_owned())
        })
        .collect();
    codes.sort();
    codes.dedup();
    codes
}

/// File name under `static/locales` for a resolved code. An unsafe
/// code (path traversal, URL markers) yields the default catalog
/// instead of escaping the locales directory.
pub fn locale_file_name(code: &str) -> String {
    if is_safe_locale_code(code) {
        format!("{code}.yaml")
    } else {
        format!("{DEFAULT_LOCALE}.yaml")
    }
}

/// Resolves a settings/OS locale code against the available codes:
/// `system`, empty, and unknown codes become `en-US`; `id-ID` falls
/// back to `id` and `en` to `en-US` (see [`fallback_code`]); `_` and
/// case differences from OS locale strings (`id_ID`, `EN-us`) match
/// the available spelling. A language whose only catalog is regional
/// takes that catalog (`de-AT` and `de` become `de-DE`, `fr` becomes
/// `fr-FR`, `nb`/`no` become `nb-NO`), and a Chinese script/region
/// picks its catalog (`zh-Hant` becomes `zh-TW`) instead of dropping
/// to English, mirroring `resolveSystemLocale` in
/// `src/systemLocale.js`. `en-US` is returned even when it is not in
/// `available`, since it is the built-in default.
pub fn resolve_locale_code(code: &str, available: &[String]) -> String {
    let normalized = code.trim().replace('_', "-");
    if normalized.is_empty() || normalized.eq_ignore_ascii_case("system") {
        return DEFAULT_LOCALE.to_owned();
    }
    // Norwegian `no` is written Bokmal here, as in systemLocale.js.
    let normalized = if normalized.eq_ignore_ascii_case("no")
        || normalized
            .get(..3)
            .is_some_and(|head| head.eq_ignore_ascii_case("no-"))
    {
        format!("nb{}", &normalized[2..])
    } else {
        normalized
    };
    // Legacy/alias language subtags `Intl.Locale` canonicalizes
    // (`nob` is Bokmal, `in`/`iw`/`ji` are the old ISO codes for
    // Indonesian/Hebrew/Yiddish) match their catalogs instead of
    // dropping to English.
    let normalized = {
        let (language, rest) = match normalized.split_once('-') {
            Some((language, rest)) => (language, Some(rest)),
            None => (normalized.as_str(), None),
        };
        let alias = match language.to_ascii_lowercase().as_str() {
            "nob" => Some("nb"),
            "nno" => Some("nn"),
            "in" => Some("id"),
            "iw" => Some("he"),
            "ji" => Some("yi"),
            _ => None,
        };
        match (alias, rest) {
            (Some(alias), Some(rest)) => format!("{alias}-{rest}"),
            (Some(alias), None) => alias.to_owned(),
            _ => normalized,
        }
    };
    let lower = normalized.to_ascii_lowercase();
    if lower == "zh" || lower.starts_with("zh-") {
        // An explicit script wins over the region (`zh-Hans-TW`).
        let traditional = if lower.split('-').any(|part| part == "hans") {
            false
        } else {
            ["hant", "tw", "hk", "mo"]
                .iter()
                .any(|tag| lower.split('-').any(|part| part == *tag))
        };
        let wanted = if traditional { "zh-TW" } else { "zh-CN" };
        if let Some(found) = available
            .iter()
            .find(|known| known.eq_ignore_ascii_case(wanted))
        {
            return found.clone();
        }
    }
    let mut candidate: &str = &normalized;
    loop {
        if let Some(found) = available
            .iter()
            .find(|known| known.eq_ignore_ascii_case(candidate))
        {
            return found.clone();
        }
        if candidate.eq_ignore_ascii_case(DEFAULT_LOCALE) {
            return DEFAULT_LOCALE.to_owned();
        }
        if !candidate.contains('-') {
            // Bare language with only a regional catalog: take it,
            // preferring the default catalog for English so `en`
            // never lands on `en-GB` by list order.
            let regional = available.iter().find(|known| {
                known.eq_ignore_ascii_case(DEFAULT_LOCALE) && candidate.eq_ignore_ascii_case("en")
            });
            let regional = regional.or_else(|| {
                available.iter().find(|known| {
                    known
                        .split('-')
                        .next()
                        .is_some_and(|language| language.eq_ignore_ascii_case(candidate))
                        && known.contains('-')
                })
            });
            if let Some(found) = regional {
                return found.clone();
            }
        }
        match fallback_code(candidate) {
            Some(next) => candidate = next,
            None => return DEFAULT_LOCALE.to_owned(),
        }
    }
}

/// App locale for the `system` setting from OS/browser candidates
/// in preference order, mirroring `resolveSystemLocale` in
/// `src/systemLocale.js` for the shipped catalog set: `no`/`nb`
/// mean Bokmal, Traditional-Chinese regions/scripts mean `zh-TW`,
/// other `zh` means `zh-CN`, a bare language with only a regional
/// catalog (`fr` -> `fr-FR`) takes that catalog. `en-US` when no
/// candidate matches.
pub fn resolve_system_locale(candidates: &[String], available: &[String]) -> String {
    for candidate in candidates.iter().take(8) {
        let cleaned = candidate
            .split(['.', '@'])
            .next()
            .unwrap_or_default()
            .trim()
            .replace('_', "-");
        let language = cleaned
            .split('-')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let mapped = match language.as_str() {
            "no" | "nb" => Some("nb-NO"),
            "fr" => Some("fr-FR"),
            "zh" => Some(
                // An explicit Simplified script wins over the
                // region, as in `resolve_locale_code`.
                if cleaned
                    .to_ascii_lowercase()
                    .split('-')
                    .any(|part| part == "hans")
                {
                    "zh-CN"
                } else if ["hant", "tw", "hk", "mo"].iter().any(|tag| {
                    cleaned
                        .to_ascii_lowercase()
                        .split('-')
                        .any(|part| part == *tag)
                }) {
                    "zh-TW"
                } else {
                    "zh-CN"
                },
            ),
            _ => None,
        };
        if let Some(code) = mapped {
            if available.iter().any(|known| known == code) {
                return code.to_owned();
            }
        }
        let resolved = resolve_locale_code(&cleaned, available);
        if resolved != DEFAULT_LOCALE || language == "en" {
            return resolved;
        }
    }
    DEFAULT_LOCALE.to_owned()
}

/// Fallback chain after `code`, mirroring `fallbackLocale` in
/// `src/renderer/i18n/index.js` plus the base catalog composition:
/// `es-AR` -> `es` -> `en-US`, `pt-BR` -> `pt` -> `en-US`, anything
/// else -> `en-US`, and `en-US` itself -> nothing.
pub fn fallback_chain(code: &str) -> Vec<String> {
    let mut chain = Vec::new();
    let mut current = code.trim().replace('_', "-");
    while let Some(next) = fallback_code(&current) {
        // Canonical case, so `ID-ID` chains to the `id` catalog
        // the shell can actually fetch, not a spelling it lacks.
        let next = normalize_locale_code(next);
        chain.push(next.clone());
        current = next;
    }
    chain
}

/// [`load_locale`] with the base-language catalog in the chain
/// (`es-AR` falls back to `es`, then English), for shells that fetch
/// `fallback_chain` texts. A missing/blank base text is skipped.
pub fn load_locale_with_base(
    code: &str,
    english_yaml: &str,
    base_yaml: Option<&str>,
    chosen_yaml: Option<&str>,
) -> Locale {
    load_locale_composed(code, english_yaml, base_yaml, chosen_yaml, None, None)
}

/// English catalog from fetched text, or the built-in table when
/// the text carries no usable message (failed fetch body, error
/// page, oversized input), so labels never degrade to raw keys.
fn english_locale(english_yaml: &str) -> Locale {
    let english = Locale::from_yaml(DEFAULT_LOCALE, english_yaml);
    if english.messages.values().any(|value| !value.is_empty()) {
        english
    } else {
        Locale::builtin(DEFAULT_LOCALE).expect("en-US builtin")
    }
}

/// [`load_locale_with_base`] plus the AI-completion catalogs from
/// `static/locales/ai/`, composed like `composeLocaleMessages` in
/// `src/localeComposition.js`: human chosen, human base, AI chosen,
/// AI base, then English. Human text always wins over AI text, and
/// a missing/blank text at any level is skipped, so a failed AI
/// fetch degrades to the human chain instead of English. The AI
/// levels carry the chosen/base code, so plural rules and document
/// direction follow the language actually shown.
pub fn load_locale_composed(
    code: &str,
    english_yaml: &str,
    base_yaml: Option<&str>,
    chosen_yaml: Option<&str>,
    ai_base_yaml: Option<&str>,
    ai_chosen_yaml: Option<&str>,
) -> Locale {
    let english = english_locale(english_yaml);
    let code = code.trim();
    if code.is_empty()
        || code.eq_ignore_ascii_case("system")
        || code.eq_ignore_ascii_case(DEFAULT_LOCALE)
        || code.eq_ignore_ascii_case("en")
    {
        return english;
    }
    let base_code = fallback_chain(code)
        .into_iter()
        .next()
        .filter(|base| base != DEFAULT_LOCALE);
    let levels: [(&str, Option<&str>); 4] = [
        (code, chosen_yaml),
        (base_code.as_deref().unwrap_or_default(), base_yaml),
        (code, ai_chosen_yaml),
        (base_code.as_deref().unwrap_or_default(), ai_base_yaml),
    ];
    let mut locale = english;
    for (level_code, text) in levels.into_iter().rev() {
        if level_code.is_empty() {
            continue;
        }
        if let Some(text) = text.filter(|text| !text.trim().is_empty()) {
            let level = Locale::from_yaml(level_code, text);
            // A catalog with no usable message (error page parsed
            // as YAML, all values empty) must not become the active
            // locale: its code would set `lang`/`dir` (RTL for `ar`)
            // around the fallback text actually shown.
            if level.messages.values().any(|value| !value.is_empty()) {
                locale = level.with_fallback(locale);
            }
        }
    }
    locale
}

/// Whether a settings change needs a fresh YAML load: yes on the
/// first load (`previous_resolved` is `None`) and whenever the
/// resolved code changes. Edits that resolve to the same code
/// (`id` to `id-ID`) and unrelated settings changes do not reload.
pub fn locale_reload_needed(previous_resolved: Option<&str>, resolved: &str) -> bool {
    previous_resolved != Some(resolved)
}

/// Whether a finished fetch may still be applied: only when its
/// resolved code is the latest one requested, so a slow fetch for
/// a locale the user already switched away from never overwrites
/// the newer choice.
pub fn locale_fetch_is_current(requested_resolved: Option<&str>, fetched_resolved: &str) -> bool {
    !locale_reload_needed(requested_resolved, fetched_resolved)
}

/// Request key for one locale fetch round, for
/// [`locale_fetch_is_current`]. The generation must increase on
/// every round the shell starts: switching `id` -> `es` -> `id`
/// otherwise gives the first and last `id` fetches the same key,
/// and a slow first fetch (say its English text failed) finishing
/// last would overwrite the newer `id` catalog with no reload
/// left to repair it.
pub fn locale_request_key(resolved: &str, ai_completions: bool, generation: u64) -> String {
    format!("{resolved}\0{ai_completions}\0{generation}")
}

/// Builds the active [`Locale`] from the `en-US.yaml` text and, when
/// the resolved code is not English, that locale's YAML text. The
/// chosen locale falls back to English for untranslated keys (the
/// Vue renderer's `default: ['en-US']` chain; use
/// [`load_locale_with_base`] to add the `es` parent of `es-AR`). `system`, empty, and
/// English codes, or a missing/blank chosen text, yield plain
/// English; resolving an unknown code to a fetchable one is
/// [`resolve_locale_code`]'s job, before any fetch.
pub fn load_locale(code: &str, english_yaml: &str, chosen_yaml: Option<&str>) -> Locale {
    let english = english_locale(english_yaml);
    let code = code.trim();
    let chosen = chosen_yaml.filter(|text| !text.trim().is_empty());
    if code.is_empty()
        || code.eq_ignore_ascii_case("system")
        || code.eq_ignore_ascii_case(DEFAULT_LOCALE)
        || code.eq_ignore_ascii_case("en")
    {
        return english;
    }
    match chosen {
        Some(text) => {
            let chosen = Locale::from_yaml(code, text);
            if chosen.messages.values().any(|value| !value.is_empty()) {
                chosen.with_fallback(english)
            } else {
                english
            }
        }
        None => english,
    }
}

/// The locale to apply after a YAML fetch round: [`load_locale`]
/// when the English text arrived (a missing chosen text then still
/// yields real English), otherwise the built-in `en-US` table, so
/// a failed reload falls back to English instead of leaving the
/// previously chosen locale on screen.
pub fn locale_after_fetch(
    code: &str,
    english_yaml: Option<&str>,
    chosen_yaml: Option<&str>,
) -> Locale {
    match english_yaml {
        Some(english) => load_locale(code, english, chosen_yaml),
        None => Locale::builtin(DEFAULT_LOCALE).expect("en-US builtin"),
    }
}

/// [`locale_after_fetch`] with the base-language catalog in the
/// chain, for shells that fetch `fallback_chain` texts too.
pub fn locale_after_fetch_with_base(
    code: &str,
    english_yaml: Option<&str>,
    base_yaml: Option<&str>,
    chosen_yaml: Option<&str>,
) -> Locale {
    match english_yaml {
        Some(english) => load_locale_with_base(code, english, base_yaml, chosen_yaml),
        None => Locale::builtin(DEFAULT_LOCALE).expect("en-US builtin"),
    }
}

/// [`locale_after_fetch_with_base`] with AI-completion texts;
/// see [`load_locale_composed`] for the priority order.
pub fn locale_after_fetch_composed(
    code: &str,
    english_yaml: Option<&str>,
    base_yaml: Option<&str>,
    chosen_yaml: Option<&str>,
    ai_base_yaml: Option<&str>,
    ai_chosen_yaml: Option<&str>,
) -> Locale {
    match english_yaml {
        Some(english) => load_locale_composed(
            code,
            english,
            base_yaml,
            chosen_yaml,
            ai_base_yaml,
            ai_chosen_yaml,
        ),
        None => Locale::builtin(DEFAULT_LOCALE).expect("en-US builtin"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verbatim lines from static/locales/en-US.yaml.
    const EN: &str = "\
Locale Name: English (US)
Color Picker:
  Hue: Hue
Global:
  Counts:
    View Count: 1 view | {count} views
History:
  History: History
";

    // Verbatim lines from static/locales/id.yaml (no Color Picker there).
    const ID: &str = "\
Locale Name: 'Bahasa Indonesia'
Global:
  Counts:
    View Count: 1 ditonton | {count} ditonton
History:
  History: 'Riwayat'
";

    fn available() -> Vec<String> {
        available_locale_codes([
            "en-US.yaml",
            "id.yaml",
            "es.yaml",
            "es-AR.yaml",
            "activeLocales.json",
            "ai",
            "static/locales/fr-FR.yaml",
            "id.yaml",
            ".yaml",
        ])
    }

    #[test]
    fn codes_come_from_yaml_file_names() {
        assert_eq!(available(), ["en-US", "es", "es-AR", "fr-FR", "id"]);
        assert_eq!(locale_file_name("id"), "id.yaml");
    }

    #[test]
    fn system_and_unknown_resolve_to_english() {
        let codes = available();
        for code in ["system", "System", "", "  ", "xx", "xx-YY"] {
            assert_eq!(resolve_locale_code(code, &codes), "en-US", "{code:?}");
        }
        assert_eq!(resolve_locale_code("en", &codes), "en-US");
        assert_eq!(resolve_locale_code("EN-us", &codes), "en-US");
        // en-US is the default even if the listing somehow lacks it.
        assert_eq!(resolve_locale_code("system", &[]), "en-US");
    }

    #[test]
    fn regional_codes_fall_back_to_available_language() {
        let codes = available();
        assert_eq!(resolve_locale_code("id-ID", &codes), "id");
        assert_eq!(resolve_locale_code("id_ID", &codes), "id");
        assert_eq!(resolve_locale_code("es-AR", &codes), "es-AR");
        assert_eq!(resolve_locale_code("es-MX", &codes), "es");
        // Legacy language aliases canonicalize like Intl.Locale.
        assert_eq!(resolve_locale_code("in-ID", &codes), "id");
        let codes: Vec<String> = ["en-US", "he", "nb-NO", "nn"]
            .iter()
            .map(|code| code.to_string())
            .collect();
        assert_eq!(resolve_locale_code("iw-IL", &codes), "he");
        assert_eq!(resolve_locale_code("nob", &codes), "nb-NO");
        assert_eq!(resolve_locale_code("nno-NO", &codes), "nn");
    }

    #[test]
    fn system_locale_follows_os_candidates() {
        let codes: Vec<String> = ["en-US", "id", "de-DE", "fr-FR", "nb-NO", "zh-CN", "zh-TW"]
            .iter()
            .map(|code| code.to_string())
            .collect();
        let resolve = |candidates: &[&str]| {
            resolve_system_locale(
                &candidates
                    .iter()
                    .map(|candidate| candidate.to_string())
                    .collect::<Vec<_>>(),
                &codes,
            )
        };
        assert_eq!(resolve(&["id-ID"]), "id");
        assert_eq!(resolve(&["zh-HK"]), "zh-TW");
        assert_eq!(resolve(&["zh"]), "zh-CN");
        assert_eq!(resolve(&["no"]), "nb-NO");
        assert_eq!(resolve(&["fr-CA"]), "fr-FR");
        assert_eq!(resolve(&["xx", "de-DE"]), "de-DE");
        assert_eq!(resolve(&[]), "en-US");
        // An explicit Simplified script wins over a Traditional
        // region through the system path too.
        assert_eq!(resolve(&["zh-Hans-TW"]), "zh-CN");
        assert_eq!(resolve(&["zh-Hant-CN"]), "zh-TW");
    }

    #[test]
    fn chosen_locale_falls_back_to_english() {
        let locale = load_locale("id", EN, Some(ID));
        assert_eq!(locale.code, "id");
        assert_eq!(locale.t("Locale Name"), "Bahasa Indonesia");
        assert_eq!(locale.t("History.History"), "Riwayat");
        // Missing in id.yaml, present in en-US.yaml.
        assert_eq!(locale.t("Color Picker.Hue"), "Hue");
        assert_eq!(
            locale.count_or("Global.Counts.View Count", "{count} views", 1, "1"),
            "1 ditonton"
        );
        assert_eq!(
            locale.count_or("Global.Counts.View Count", "{count} views", 14_000, "14K"),
            "14K ditonton"
        );
    }

    #[test]
    fn english_system_and_missing_text_load_plain_english() {
        for (code, chosen) in [
            ("en-US", None),
            ("en", Some(ID)),
            ("system", Some(ID)),
            ("", Some(ID)),
            ("id", None),
            ("id", Some("  \n")),
        ] {
            let locale = load_locale(code, EN, chosen);
            assert_eq!(locale.code, "en-US", "{code:?}");
            assert_eq!(locale.t("History.History"), "History", "{code:?}");
            assert!(locale.fallback.is_none(), "{code:?}");
        }
    }

    #[test]
    fn reload_only_when_resolved_code_changes() {
        // First load, then a real change in Settings.
        assert!(locale_reload_needed(None, "id"));
        assert!(locale_reload_needed(Some("id"), "es-AR"));
        assert!(locale_reload_needed(Some("id"), "en-US"));
        // Same resolved code (id edited to id-ID, unrelated
        // settings change) does not refetch.
        assert!(!locale_reload_needed(Some("id"), "id"));
    }

    #[test]
    fn stale_fetch_never_applies() {
        assert!(locale_fetch_is_current(Some("es-AR"), "es-AR"));
        // The id fetch finishing after switching to es-AR is stale.
        assert!(!locale_fetch_is_current(Some("es-AR"), "id"));
        assert!(!locale_fetch_is_current(None, "id"));
    }

    #[test]
    fn failed_fetch_falls_back_to_english() {
        // English text missing: built-in en-US, even though the
        // chosen text is at hand, and never the previous locale.
        let locale = locale_after_fetch("id", None, Some(ID));
        assert_eq!(locale.code, "en-US");
        // Built-in navigation table, keyed by label name.
        assert_eq!(locale.t("History"), "History");
        // Chosen text missing: the real English file applies.
        let locale = locale_after_fetch("id", Some(EN), None);
        assert_eq!(locale.code, "en-US");
        assert_eq!(locale.t("History.History"), "History");
        // Both present: the chosen locale applies.
        let locale = locale_after_fetch("id", Some(EN), Some(ID));
        assert_eq!(locale.code, "id");
        assert_eq!(locale.t("History.History"), "Riwayat");
    }
    #[test]
    fn base_locale_sits_between_chosen_and_english() {
        assert_eq!(fallback_chain("es-AR"), ["es", "en-US"]);
        assert_eq!(fallback_chain("pt-BR"), ["pt", "en-US"]);
        assert_eq!(fallback_chain("id"), ["en-US"]);
        assert!(fallback_chain("en-US").is_empty());
        assert!(fallback_chain("EN-us").is_empty());
        assert_eq!(fallback_chain("ID-ID"), ["id", "en-US"]);
        let locale = load_locale_with_base(
            "es-AR",
            EN,
            Some("History:\n  History: Historial\nColor Picker:\n  Hue: Tono\n"),
            Some("History:\n  History: Historial AR\n"),
        );
        assert_eq!(locale.t("History.History"), "Historial AR");
        // Missing in es-AR, present in the es base catalog.
        assert_eq!(locale.t("Color Picker.Hue"), "Tono");
        // Missing in both, present in English.
        assert_eq!(
            locale.t("Global.Counts.View Count"),
            "1 view | {count} views"
        );
        // Chosen file missing: the base catalog becomes active.
        let locale =
            load_locale_with_base("es-AR", EN, Some("History:\n  History: Historial\n"), None);
        assert_eq!(locale.code, "es");
        assert_eq!(locale.t("History.History"), "Historial");
        assert_eq!(
            locale.t("Global.Counts.View Count"),
            "1 view | {count} views"
        );
    }

    #[test]
    fn regional_only_languages_resolve_to_their_catalog() {
        let codes: Vec<String> = [
            "en-US", "en-GB", "de-DE", "fr-FR", "nb-NO", "nn", "pt", "pt-BR", "zh-CN", "zh-TW",
        ]
        .iter()
        .map(|code| code.to_string())
        .collect();
        // Austrian/German system locales get the German catalog,
        // not English; same for the other regional-only catalogs.
        assert_eq!(resolve_locale_code("de-AT", &codes), "de-DE");
        assert_eq!(resolve_locale_code("de", &codes), "de-DE");
        assert_eq!(resolve_locale_code("fr-CA", &codes), "fr-FR");
        assert_eq!(resolve_locale_code("fr", &codes), "fr-FR");
        assert_eq!(resolve_locale_code("nb", &codes), "nb-NO");
        assert_eq!(resolve_locale_code("no", &codes), "nb-NO");
        assert_eq!(resolve_locale_code("no-NO", &codes), "nb-NO");
        assert_eq!(resolve_locale_code("nn-NO", &codes), "nn");
        assert_eq!(resolve_locale_code("zh-Hant", &codes), "zh-TW");
        assert_eq!(resolve_locale_code("zh-HK", &codes), "zh-TW");
        assert_eq!(resolve_locale_code("zh-Hans-TW", &codes), "zh-CN");
        assert_eq!(resolve_locale_code("zh", &codes), "zh-CN");
        // Exact and base catalogs still win over regional siblings,
        // and English keeps its default.
        assert_eq!(resolve_locale_code("pt-AO", &codes), "pt");
        assert_eq!(resolve_locale_code("en", &codes), "en-US");
        assert_eq!(resolve_locale_code("en-AU", &codes), "en-US");
        // Through the system-candidate path too: de-AT no longer
        // falls through to the next preference.
        assert_eq!(
            resolve_system_locale(&["de-AT".to_string(), "fr-FR".to_string()], &codes),
            "de-DE"
        );
    }

    #[test]
    fn unusable_catalogs_never_become_the_active_locale() {
        // Chosen text is an error page, not YAML messages: English
        // stays active instead of `ar` code/dir around English text.
        let locale = load_locale("ar", EN, Some("<html><body>Not Found</body></html>"));
        assert_eq!(locale.code, "en-US");
        // All values empty is equally unusable.
        let locale = load_locale_composed(
            "ar",
            EN,
            None,
            Some("History:\n  History: ''\n"),
            None,
            Some("History:\n  History: AI\n"),
        );
        assert_eq!(locale.t("History.History"), "AI");
        // English text unusable: built-in table, not raw keys.
        let locale = locale_after_fetch("id", Some("<html>error</html>"), Some(ID));
        assert_eq!(locale.t("History.History"), "Riwayat");
        assert_eq!(locale.t("Search"), "Search");
    }

    #[test]
    fn unsafe_codes_never_reach_a_file_name() {
        for code in [
            "../en-US",
            "id/../../secret",
            "id?x=1",
            "id#frag",
            "",
            "-id",
            "id ",
        ] {
            assert_eq!(locale_file_name(code), "en-US.yaml", "{code:?}");
        }
        assert_eq!(locale_file_name("zh-Hant"), "zh-Hant.yaml");
        assert_eq!(
            available_locale_codes(["id.yaml", "..yaml", "a b.yaml"]),
            ["id"]
        );
    }

    #[test]
    fn same_code_refetch_needs_a_new_generation() {
        let first = locale_request_key("id", true, 1);
        let latest = locale_request_key("id", true, 3);
        assert!(!locale_fetch_is_current(Some(&latest), &first));
        assert!(locale_fetch_is_current(Some(&latest), &latest));
        assert_ne!(
            locale_request_key("id", true, 3),
            locale_request_key("id", false, 3)
        );
    }

    #[test]
    fn ai_completions_fill_only_what_human_text_lacks() {
        // es-AR human has one key, es human another, the AI
        // catalogs fill the rest; human text wins over AI text
        // at both levels, and English is the last resort.
        let locale = load_locale_composed(
            "es-AR",
            EN,
            Some("History:\n  History: Historial\n"),
            Some("Locale Name: Espanol (AR)\n"),
            Some("Color Picker:\n  Hue: Tono AI base\nHistory:\n  History: Historial AI base\n"),
            Some("Color Picker:\n  Hue: Tono AI\nLocale Name: Nombre AI\n"),
        );
        assert_eq!(locale.code, "es-AR");
        assert_eq!(locale.t("Locale Name"), "Espanol (AR)");
        assert_eq!(locale.t("History.History"), "Historial");
        assert_eq!(locale.t("Color Picker.Hue"), "Tono AI");
        assert_eq!(
            locale.t("Global.Counts.View Count"),
            "1 view | {count} views"
        );
        // A failed AI fetch (None) keeps the human chain.
        let locale = load_locale_composed("id", EN, None, Some(ID), None, None);
        assert_eq!(locale.t("History.History"), "Riwayat");
        assert_eq!(locale.t("Color Picker.Hue"), "Hue");
        // Chosen human missing but its AI catalog arrived: the AI
        // text is the active locale, still over English.
        let locale = locale_after_fetch_composed(
            "id",
            Some(EN),
            None,
            None,
            None,
            Some("History:\n  History: Riwayat AI\n"),
        );
        assert_eq!(locale.code, "id");
        assert_eq!(locale.t("History.History"), "Riwayat AI");
        // English missing: built-in, AI text or not.
        let locale = locale_after_fetch_composed(
            "id",
            None,
            None,
            Some(ID),
            None,
            Some("History:\n  History: Riwayat AI\n"),
        );
        assert_eq!(locale.code, "en-US");
    }
}
