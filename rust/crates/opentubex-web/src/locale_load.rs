//! Pure loading of a chosen locale from `static/locales/*.yaml` text.
//!
//! The shell owns transport: it lists the locale files, resolves the
//! settings code with [`resolve_locale_code`], fetches that code's YAML
//! plus `en-US.yaml`, and hands both texts to [`load_locale`]. Nothing
//! here fetches, reads files, or knows where the YAML came from.

use super::{fallback_code, Locale, DEFAULT_LOCALE};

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
            (!stem.is_empty()).then(|| stem.to_owned())
        })
        .collect();
    codes.sort();
    codes.dedup();
    codes
}

/// File name under `static/locales` for a resolved code.
pub fn locale_file_name(code: &str) -> String {
    format!("{code}.yaml")
}

/// Resolves a settings/OS locale code against the available codes:
/// `system`, empty, and unknown codes become `en-US`; `id-ID` falls
/// back to `id` and `en` to `en-US` (see [`fallback_code`]); `_` and
/// case differences from OS locale strings (`id_ID`, `EN-us`) match
/// the available spelling. `en-US` is returned even when it is not in
/// `available`, since it is the built-in default.
pub fn resolve_locale_code(code: &str, available: &[String]) -> String {
    let normalized = code.trim().replace('_', "-");
    if normalized.is_empty() || normalized.eq_ignore_ascii_case("system") {
        return DEFAULT_LOCALE.to_owned();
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
                if ["hant", "tw", "hk", "mo"].iter().any(|tag| {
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
        chain.push(next.to_owned());
        current = next.to_owned();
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
    let english = Locale::from_yaml(DEFAULT_LOCALE, english_yaml);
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
            locale = Locale::from_yaml(level_code, text).with_fallback(locale);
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

/// Builds the active [`Locale`] from the `en-US.yaml` text and, when
/// the resolved code is not English, that locale's YAML text. The
/// chosen locale falls back to English for untranslated keys (the
/// Vue renderer's `default: ['en-US']` chain; use
/// [`load_locale_with_base`] to add the `es` parent of `es-AR`). `system`, empty, and
/// English codes, or a missing/blank chosen text, yield plain
/// English; resolving an unknown code to a fetchable one is
/// [`resolve_locale_code`]'s job, before any fetch.
pub fn load_locale(code: &str, english_yaml: &str, chosen_yaml: Option<&str>) -> Locale {
    let english = Locale::from_yaml(DEFAULT_LOCALE, english_yaml);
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
        Some(text) => Locale::from_yaml(code, text).with_fallback(english),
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
