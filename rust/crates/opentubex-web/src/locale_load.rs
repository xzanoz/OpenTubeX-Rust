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
            let stem = base
                .strip_suffix(".yaml")
                .or_else(|| base.strip_suffix(".yml"))?;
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
/// Vue renderer's `default: ['en-US']` chain; intermediate parents
/// such as `es` for `es-AR` are not loaded). `system`, empty, and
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
}
