//! Port of `src/renderer/helpers/content-language.js`.
//!
//! Without external dependencies there is no `Intl.Locale`, so the app
//! locale tag is parsed directly: a language subtag, then an optional
//! script and region, canonicalized to lower/Title/UPPER case with the
//! deprecated language aliases `Intl.Locale` applies (`iw` to `he`, `in`
//! to `id`, `ji` to `yi`, `jw` to `jv`). Tags `Intl.Locale` would reject
//! (empty, underscores, a one-letter language other than a private-use or
//! grandfathered tag) fall back to English like there; exotic valid tags
//! beyond language/script/region only have their later subtags ignored,
//! which is all the original reads.

/// The `hl` codes of the languages YouTube offers, in the order of its
/// language picker.
pub const YOUTUBE_CONTENT_LANGUAGES: [&str; 83] = [
    "af", "az", "id", "ms", "bs", "ca", "cs", "da", "de", "et", "en-IN", "en-GB", "en", "es",
    "es-419", "es-US", "eu", "fil", "fr", "fr-CA", "gl", "hr", "zu", "is", "it", "sw", "lv", "lt",
    "hu", "nl", "no", "uz", "pl", "pt-PT", "pt", "ro", "sq", "sk", "sl", "sr-Latn", "fi", "sv",
    "vi", "tr", "be", "bg", "ky", "kk", "mk", "mn", "ru", "sr", "uk", "el", "hy", "iw", "ur", "ar",
    "fa", "ne", "mr", "hi", "as", "bn", "pa", "gu", "or", "ta", "te", "kn", "ml", "si", "th", "lo",
    "my", "ka", "am", "km", "zh-CN", "zh-TW", "zh-HK", "ja", "ko",
];

/// Languages whose YouTube code differs from the BCP 47 one.
fn youtube_language_alias(language: &str) -> &str {
    match language {
        "he" => "iw",
        "nb" | "nn" => "no",
        other => other,
    }
}

/// `setting` is the `contentLanguage` setting, `app` or a YouTube `hl`
/// code; `app_locale` is the app's display language, such as `de-DE`.
/// Returns the YouTube `hl` code, English when YouTube doesn't offer the
/// language.
pub fn resolve_content_language(setting: &str, app_locale: &str) -> String {
    if setting != "app" {
        return if YOUTUBE_CONTENT_LANGUAGES.contains(&setting) {
            setting.to_string()
        } else {
            "en".to_string()
        };
    }

    let Some((language, script, region)) = parse_locale(app_locale) else {
        return "en".to_string();
    };
    let language = youtube_language_alias(&language);
    let mut candidates = Vec::new();
    if let Some(region) = &region {
        candidates.push(format!("{language}-{region}"));
    }
    if let Some(script) = &script {
        candidates.push(format!("{language}-{script}"));
    }
    // Latin American Spanish
    if language == "es" && region.as_deref().is_some_and(|region| region != "ES") {
        candidates.push("es-419".to_string());
    }
    candidates.push(language.to_string());
    candidates
        .into_iter()
        .find(|candidate| YOUTUBE_CONTENT_LANGUAGES.contains(&candidate.as_str()))
        .unwrap_or_else(|| "en".to_string())
}

/// The BCP 47 tag for a YouTube `hl` code, for `Intl.DisplayNames`.
pub fn get_content_language_tag(language: &str) -> &str {
    match language {
        "iw" => "he",
        "no" => "nb",
        other => other,
    }
}

/// The language, script and region of a locale tag, canonicalized like
/// `Intl.Locale`; `None` for a tag it would reject, and for `und`, whose
/// language it leaves undefined.
fn parse_locale(tag: &str) -> Option<(String, Option<String>, Option<String>)> {
    let mut subtags = tag.split('-');
    let language = subtags.next()?;
    if !(2..=8).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let mut language = language.to_ascii_lowercase();
    match language.as_str() {
        "iw" => language = "he".to_string(),
        "in" => language = "id".to_string(),
        "ji" => language = "yi".to_string(),
        "jw" => language = "jv".to_string(),
        "und" => return None,
        _ => {}
    }

    let mut script = None;
    let mut region = None;
    for subtag in subtags {
        if subtag.is_empty()
            || subtag.len() > 8
            || !subtag.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return None;
        }
        if script.is_none()
            && region.is_none()
            && subtag.len() == 4
            && subtag.bytes().all(|b| b.is_ascii_alphabetic())
        {
            let lower = subtag.to_ascii_lowercase();
            script = Some(format!(
                "{}{}",
                lower[..1].to_ascii_uppercase(),
                &lower[1..]
            ));
        } else if region.is_none()
            && ((subtag.len() == 2 && subtag.bytes().all(|b| b.is_ascii_alphabetic()))
                || (subtag.len() == 3 && subtag.bytes().all(|b| b.is_ascii_digit())))
        {
            region = Some(subtag.to_ascii_uppercase());
        }
    }
    Some((language, script, region))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors the resolveContentLanguage cases in tests/unit/youtube-text.test.mjs.
    #[test]
    fn content_language_follows_the_app_language_where_youtube_offers_it() {
        assert_eq!(resolve_content_language("app", "de-DE"), "de");
        assert_eq!(resolve_content_language("app", "pt-BR"), "pt");
        assert_eq!(resolve_content_language("app", "pt-PT"), "pt-PT");
        assert_eq!(resolve_content_language("app", "he"), "iw");
        assert_eq!(resolve_content_language("app", "es-MX"), "es-419");
        assert_eq!(resolve_content_language("app", "tok"), "en");
        assert_eq!(resolve_content_language("ja", "de-DE"), "ja");
        assert_eq!(resolve_content_language("xx", "de-DE"), "en");
    }

    #[test]
    fn region_then_script_then_language() {
        assert_eq!(resolve_content_language("app", "en-GB"), "en-GB");
        assert_eq!(resolve_content_language("app", "en-US"), "en");
        assert_eq!(resolve_content_language("app", "sr-Latn-RS"), "sr-Latn");
        assert_eq!(resolve_content_language("app", "sr-RS"), "sr");
        assert_eq!(resolve_content_language("app", "es-ES"), "es");
        assert_eq!(resolve_content_language("app", "es-419"), "es-419");
        assert_eq!(resolve_content_language("app", "nb-NO"), "no");
        assert_eq!(resolve_content_language("app", "iw-IL"), "iw");
        assert_eq!(resolve_content_language("app", "DE-de"), "de");
    }

    #[test]
    fn an_unusable_app_locale_is_english() {
        for locale in ["", "de_DE", "x-private", "und", "de--DE"] {
            assert_eq!(resolve_content_language("app", locale), "en", "{locale}");
        }
    }

    #[test]
    fn content_language_tag_maps_back_to_bcp_47() {
        assert_eq!(get_content_language_tag("iw"), "he");
        assert_eq!(get_content_language_tag("no"), "nb");
        assert_eq!(get_content_language_tag("de"), "de");
    }
}
