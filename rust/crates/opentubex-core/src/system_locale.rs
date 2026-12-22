//! Resolving the "System" language setting, ported from
//! `src/systemLocale.js` with the active locale list of
//! `static/locales/activeLocales.json`.
//!
//! Caller boundary: there is no `Intl.Locale` without external
//! dependencies, so likely subtags are approximated directly. Only the
//! subtags that can change the choice among the active locales are
//! modeled exactly: the script of Chinese (Traditional for HK, TW, and
//! MO, Simplified otherwise) and the likely regions of the languages with
//! more than one active locale (`en` to US, `pt` to BR, `zh` to CN).
//! For a language with a single active locale, a script mismatch falls
//! back to that locale in the original too, so its exact likely script
//! cannot change the result. Tags `Intl.Locale` would reject take the
//! original's fallback split. No JS unit test covers this file, so the
//! tests below follow the branches of the source and its examples.

/// The locales the app ships, in `activeLocales.json` order.
pub const ACTIVE_LOCALES: [&str; 53] = [
    "en-US", "en-GB", "af", "ar", "az", "be", "bg", "br", "ca", "cs", "cy", "da", "de-DE", "el",
    "eo", "es", "es-AR", "es-MX", "et", "eu", "fa", "fi", "fr-FR", "gl", "he", "hu", "hr", "id",
    "is", "it", "ja", "ko", "lt", "nb-NO", "nl", "nn", "pl", "pt", "pt-BR", "pt-PT", "ro", "ru",
    "sk", "sl", "sr", "sv", "ta", "tr", "uk", "ur", "vi", "zh-CN", "zh-TW",
];

struct LocaleParts {
    language: String,
    script: Option<String>,
    region: Option<String>,
    explicit_region: Option<String>,
}

/// CLDR treats Norwegian `no` as its own language, but its written
/// default is Bokmål.
fn language_alias(language: &str) -> &str {
    if language == "no" {
        "nb"
    } else {
        language
    }
}

fn likely_region(language: &str) -> Option<&'static str> {
    match language {
        "en" => Some("US"),
        "pt" => Some("BR"),
        "zh" => Some("CN"),
        "es" => Some("ES"),
        "de" => Some("DE"),
        "fr" => Some("FR"),
        "nb" | "nn" => Some("NO"),
        _ => None,
    }
}

fn likely_script(language: &str, region: Option<&str>) -> &'static str {
    match language {
        "zh" => match region {
            Some("HK" | "TW" | "MO") => "Hant",
            _ => "Hans",
        },
        "ar" | "fa" | "ur" => "Arab",
        "be" | "bg" | "mk" | "ru" | "sr" | "uk" => "Cyrl",
        "el" => "Grek",
        "he" => "Hebr",
        "hy" => "Armn",
        "ja" => "Jpan",
        "ko" => "Kore",
        "ta" => "Taml",
        _ => "Latn",
    }
}

fn title_case(subtag: &str) -> String {
    let lower = subtag.to_ascii_lowercase();
    let mut chars = lower.chars();
    match chars.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
        None => lower,
    }
}

/// The language, script, and region of a locale, with likely subtags
/// added, such as `zh`, `Hant`, and `HK` for `zh-HK`. Later subtags
/// (variants, extensions) are ignored, which is all the original reads.
fn locale_parts(locale_name: &str) -> LocaleParts {
    let mut subtags = locale_name.split('-');
    let language = subtags.next().unwrap_or("");
    let valid_language =
        (2..=8).contains(&language.len()) && language.bytes().all(|b| b.is_ascii_alphabetic());
    if !valid_language {
        // The original's catch branch: a plain split, so the second
        // subtag is the region even when it names a script.
        let lower = locale_name.to_ascii_lowercase();
        let mut parts = lower.split('-');
        let language = parts.next().unwrap_or("");
        let region = parts.next().map(|region| region.to_ascii_uppercase());
        return LocaleParts {
            language: language_alias(language).to_string(),
            script: None,
            region: region.clone(),
            explicit_region: region,
        };
    }

    let language = language_alias(&language.to_ascii_lowercase()).to_string();
    let mut script = None;
    let mut explicit_region = None;
    for subtag in subtags {
        if script.is_none()
            && explicit_region.is_none()
            && subtag.len() == 4
            && subtag.bytes().all(|b| b.is_ascii_alphabetic())
        {
            script = Some(title_case(subtag));
        } else if explicit_region.is_none()
            && ((subtag.len() == 2 && subtag.bytes().all(|b| b.is_ascii_alphabetic()))
                || (subtag.len() == 3 && subtag.bytes().all(|b| b.is_ascii_digit())))
        {
            explicit_region = Some(subtag.to_ascii_uppercase());
        }
    }
    let region = explicit_region
        .clone()
        .or_else(|| likely_region(&language).map(str::to_string));
    let script = script.or_else(|| Some(likely_script(&language, region.as_deref()).to_string()));
    LocaleParts {
        language,
        script,
        region,
        explicit_region,
    }
}

/// The app locale that the "System" language setting uses for a system
/// locale, such as `de-DE` for `de`, or `None` if the language isn't
/// available. Locales in the system's script, such as Traditional
/// Chinese for `zh-HK`, win over the language alone.
pub fn resolve_system_locale(system_locale: &str) -> Option<&'static str> {
    // POSIX names such as `de_DE.UTF-8` or `sr_RS@latin` carry an
    // encoding or modifier.
    let name = system_locale
        .split(['.', '@'])
        .next()
        .unwrap_or("")
        .replace('_', "-");
    let system = locale_parts(&name);

    let same_language: Vec<(&str, LocaleParts)> = ACTIVE_LOCALES
        .iter()
        .map(|name| (*name, locale_parts(name)))
        .filter(|(_, locale)| locale.language == system.language)
        .collect();
    let same_script: Vec<&(&str, LocaleParts)> = same_language
        .iter()
        .filter(|(_, locale)| locale.script == system.script)
        .collect();
    let mut options: Vec<&(&str, LocaleParts)> = if same_script.is_empty() {
        same_language.iter().collect()
    } else {
        same_script
    };

    let rank = |locale: &LocaleParts| match &locale.explicit_region {
        Some(region) if Some(region) == system.region.as_ref() => 0,
        None => 1,
        Some(_) => 2,
    };
    options.sort_by(|a, b| rank(&a.1).cmp(&rank(&b.1)).then_with(|| a.0.cmp(b.0)));
    options.first().map(|(name, _)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_alone_resolves_to_its_likely_region() {
        assert_eq!(resolve_system_locale("de"), Some("de-DE"));
        assert_eq!(resolve_system_locale("en"), Some("en-US"));
        assert_eq!(resolve_system_locale("pt"), Some("pt-BR"));
        assert_eq!(resolve_system_locale("fr"), Some("fr-FR"));
        assert_eq!(resolve_system_locale("zh"), Some("zh-CN"));
    }

    #[test]
    fn explicit_region_wins_and_base_locale_beats_other_regions() {
        assert_eq!(resolve_system_locale("en-GB"), Some("en-GB"));
        assert_eq!(resolve_system_locale("es-MX"), Some("es-MX"));
        assert_eq!(resolve_system_locale("es"), Some("es"));
        assert_eq!(resolve_system_locale("es-419"), Some("es"));
        assert_eq!(resolve_system_locale("pt-PT"), Some("pt-PT"));
        assert_eq!(resolve_system_locale("pt-AO"), Some("pt"));
    }

    #[test]
    fn traditional_chinese_wins_for_hong_kong() {
        assert_eq!(resolve_system_locale("zh-HK"), Some("zh-TW"));
        assert_eq!(resolve_system_locale("zh-TW"), Some("zh-TW"));
        assert_eq!(resolve_system_locale("zh-Hant"), Some("zh-TW"));
        assert_eq!(resolve_system_locale("zh-SG"), Some("zh-CN"));
    }

    #[test]
    fn norwegian_alias_and_variants() {
        assert_eq!(resolve_system_locale("no"), Some("nb-NO"));
        assert_eq!(resolve_system_locale("nb"), Some("nb-NO"));
        assert_eq!(resolve_system_locale("nn"), Some("nn"));
    }

    #[test]
    fn posix_names_lose_encoding_and_modifier() {
        assert_eq!(resolve_system_locale("de_DE.UTF-8"), Some("de-DE"));
        assert_eq!(resolve_system_locale("en_US"), Some("en-US"));
        assert_eq!(resolve_system_locale("sr_RS@latin"), Some("sr"));
    }

    #[test]
    fn single_locale_language_survives_a_script_mismatch() {
        // `sr` maximizes to Cyrillic, so a Latin system locale matches no
        // script and falls back to the language alone.
        assert_eq!(resolve_system_locale("sr-Latn"), Some("sr"));
        assert_eq!(resolve_system_locale("id"), Some("id"));
    }

    #[test]
    fn unavailable_language_resolves_to_none() {
        assert_eq!(resolve_system_locale("xx"), None);
        assert_eq!(resolve_system_locale("xx-YY"), None);
        assert_eq!(resolve_system_locale(""), None);
    }

    #[test]
    fn other_region_of_a_duplicated_language_sorts_by_name() {
        // Both English locales rank last for Australia; the name breaks
        // the tie, as `localeCompare` does there.
        assert_eq!(resolve_system_locale("en-AU"), Some("en-GB"));
    }
}
