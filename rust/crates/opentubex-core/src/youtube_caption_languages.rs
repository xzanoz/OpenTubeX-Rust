//! Port of `src/renderer/helpers/player/youtubeCaptionLanguages.js`.
//!
//! YouTube returns this list with player caption metadata. Keep a bundled copy
//! so the setting is useful before the first video has been opened; player
//! responses add any languages YouTube introduces later in the session.

pub const YOUTUBE_CAPTION_LANGUAGES: &[(&str, &str)] = &[
    ("ab", "Abkhazian"),
    ("aa", "Afar"),
    ("af", "Afrikaans"),
    ("ak", "Akan"),
    ("sq", "Albanian"),
    ("am", "Amharic"),
    ("ar", "Arabic"),
    ("hy", "Armenian"),
    ("as", "Assamese"),
    ("ay", "Aymara"),
    ("az", "Azerbaijani"),
    ("bn", "Bangla"),
    ("ba", "Bashkir"),
    ("eu", "Basque"),
    ("be", "Belarusian"),
    ("bho", "Bhojpuri"),
    ("bs", "Bosnian"),
    ("br", "Breton"),
    ("bg", "Bulgarian"),
    ("my", "Burmese"),
    ("ca", "Catalan"),
    ("ceb", "Cebuano"),
    ("zh-Hans", "Chinese (Simplified)"),
    ("zh-Hant", "Chinese (Traditional)"),
    ("co", "Corsican"),
    ("hr", "Croatian"),
    ("cs", "Czech"),
    ("da", "Danish"),
    ("dv", "Divehi"),
    ("nl", "Dutch"),
    ("dz", "Dzongkha"),
    ("en", "English"),
    ("eo", "Esperanto"),
    ("et", "Estonian"),
    ("ee", "Ewe"),
    ("fo", "Faroese"),
    ("fj", "Fijian"),
    ("fil", "Filipino"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("gaa", "Ga"),
    ("gl", "Galician"),
    ("lg", "Ganda"),
    ("ka", "Georgian"),
    ("de", "German"),
    ("el", "Greek"),
    ("gn", "Guarani"),
    ("gu", "Gujarati"),
    ("ht", "Haitian Creole"),
    ("ha", "Hausa"),
    ("haw", "Hawaiian"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("hmn", "Hmong"),
    ("hu", "Hungarian"),
    ("is", "Icelandic"),
    ("ig", "Igbo"),
    ("id", "Indonesian"),
    ("iu", "Inuktitut"),
    ("ga", "Irish"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("jv", "Javanese"),
    ("kl", "Kalaallisut"),
    ("kn", "Kannada"),
    ("kk", "Kazakh"),
    ("kha", "Khasi"),
    ("km", "Khmer"),
    ("rw", "Kinyarwanda"),
    ("ko", "Korean"),
    ("kri", "Krio"),
    ("ku", "Kurdish"),
    ("ky", "Kyrgyz"),
    ("lo", "Lao"),
    ("la", "Latin"),
    ("lv", "Latvian"),
    ("ln", "Lingala"),
    ("lt", "Lithuanian"),
    ("lua", "Luba-Lulua"),
    ("luo", "Luo"),
    ("lb", "Luxembourgish"),
    ("mk", "Macedonian"),
    ("mg", "Malagasy"),
    ("ms", "Malay"),
    ("ml", "Malayalam"),
    ("mt", "Maltese"),
    ("gv", "Manx"),
    ("mi", "Māori"),
    ("mr", "Marathi"),
    ("mn", "Mongolian"),
    ("mfe", "Morisyen"),
    ("ne", "Nepali"),
    ("new", "Newari"),
    ("nso", "Northern Sotho"),
    ("no", "Norwegian"),
    ("ny", "Nyanja"),
    ("oc", "Occitan"),
    ("or", "Odia"),
    ("om", "Oromo"),
    ("os", "Ossetic"),
    ("pam", "Pampanga"),
    ("ps", "Pashto"),
    ("fa", "Persian"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("pt-PT", "Portuguese (Portugal)"),
    ("pa", "Punjabi"),
    ("qu", "Quechua"),
    ("ro", "Romanian"),
    ("rn", "Rundi"),
    ("ru", "Russian"),
    ("sm", "Samoan"),
    ("sg", "Sango"),
    ("sa", "Sanskrit"),
    ("gd", "Scottish Gaelic"),
    ("sr", "Serbian"),
    ("crs", "Seselwa Creole French"),
    ("sn", "Shona"),
    ("sd", "Sindhi"),
    ("si", "Sinhala"),
    ("sk", "Slovak"),
    ("sl", "Slovenian"),
    ("so", "Somali"),
    ("st", "Southern Sotho"),
    ("es", "Spanish"),
    ("su", "Sundanese"),
    ("sw", "Swahili"),
    ("ss", "Swati"),
    ("sv", "Swedish"),
    ("tg", "Tajik"),
    ("ta", "Tamil"),
    ("tt", "Tatar"),
    ("te", "Telugu"),
    ("th", "Thai"),
    ("bo", "Tibetan"),
    ("ti", "Tigrinya"),
    ("to", "Tongan"),
    ("ts", "Tsonga"),
    ("tn", "Tswana"),
    ("tum", "Tumbuka"),
    ("tr", "Turkish"),
    ("tk", "Turkmen"),
    ("uk", "Ukrainian"),
    ("ur", "Urdu"),
    ("ug", "Uyghur"),
    ("uz", "Uzbek"),
    ("ve", "Venda"),
    ("vi", "Vietnamese"),
    ("war", "Waray"),
    ("cy", "Welsh"),
    ("fy", "Western Frisian"),
    ("wo", "Wolof"),
    ("xh", "Xhosa"),
    ("yi", "Yiddish"),
    ("yo", "Yoruba"),
    ("zu", "Zulu"),
];

/// The bundled codes, in list order (`YOUTUBE_CAPTION_LANGUAGE_CODES`).
pub fn youtube_caption_language_codes() -> Vec<&'static str> {
    YOUTUBE_CAPTION_LANGUAGES
        .iter()
        .map(|(code, _)| *code)
        .collect()
}

/// Bundled fallback name for a code (`YOUTUBE_CAPTION_LANGUAGE_FALLBACK_NAMES`).
pub fn youtube_caption_language_fallback_name(code: &str) -> Option<&'static str> {
    YOUTUBE_CAPTION_LANGUAGES
        .iter()
        .find(|(candidate, _)| *candidate == code)
        .map(|(_, name)| *name)
}

fn is_bundled(code: &str) -> bool {
    YOUTUBE_CAPTION_LANGUAGES.iter().any(|(c, _)| *c == code)
}

/// Approximation of `Intl.getCanonicalLocales(value)[0]`: BCP 47 case
/// normalization plus the legacy language aliases Intl rewrites. Returns
/// `None` where Intl throws a RangeError for structurally invalid tags.
// shortcut: no full Unicode locale data (extension reordering, likely
// subtags); upgrade if a caller needs canonical forms beyond caption codes.
fn canonical_locale(value: &str) -> Option<String> {
    let mut parts = value.split('-');
    let language = parts.next()?;
    if !(2..=3).contains(&language.len()) && !(5..=8).contains(&language.len()) {
        return None;
    }
    if !language.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let language = match language.to_ascii_lowercase().as_str() {
        "iw" => "he".to_string(),
        "in" => "id".to_string(),
        "ji" => "yi".to_string(),
        "jw" => "jv".to_string(),
        "tl" => "fil".to_string(),
        other => other.to_string(),
    };
    let mut out = vec![language];
    let mut seen_region = false;
    for part in parts {
        if part.is_empty() || part.len() > 8 || !part.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        // A singleton (extension/private-use marker) needs a following subtag;
        // the loop rejects a trailing one because it stays last.
        if part.len() == 4 && part.bytes().all(|b| b.is_ascii_alphabetic()) && !seen_region {
            // Script subtag, e.g. Hans.
            let lower = part.to_ascii_lowercase();
            out.push(format!(
                "{}{}",
                lower[..1].to_ascii_uppercase(),
                &lower[1..]
            ));
        } else if (part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()))
            || (part.len() == 3 && part.bytes().all(|b| b.is_ascii_digit()))
        {
            seen_region = true;
            out.push(part.to_ascii_uppercase());
        } else {
            out.push(part.to_ascii_lowercase());
        }
    }
    if out.last().is_some_and(|last| last.len() == 1) {
        return None;
    }
    Some(out.join("-"))
}

/// Convert locale values used by the old app-language selector to the codes
/// returned by YouTube's caption translation list. `None` stands in for the
/// non-string values the original accepts.
pub fn normalize_youtube_caption_language_code(value: Option<&str>) -> String {
    let Some(value) = value.filter(|value| !value.is_empty()) else {
        return String::new();
    };
    let Some(canonical) = canonical_locale(value) else {
        return String::new();
    };
    if is_bundled(&canonical) {
        return canonical;
    }
    let language = canonical.split('-').next().unwrap_or_default();
    if language == "zh" {
        let traditional = canonical
            .split('-')
            .skip(1)
            .any(|part| matches!(part, "Hant" | "TW" | "HK" | "MO"));
        return if traditional { "zh-Hant" } else { "zh-Hans" }.to_string();
    }
    if language == "nb" || language == "nn" {
        return "no".to_string();
    }
    if is_bundled(language) {
        language.to_string()
    } else {
        canonical
    }
}

/// Merge language codes from a YouTube player response into the bundled list.
/// Each item is the code itself, or the entry's `language_code` when present.
pub fn merge_youtube_caption_language_codes<'a>(
    languages: impl IntoIterator<Item = Option<&'a str>>,
) -> Vec<String> {
    let mut codes: Vec<String> = youtube_caption_language_codes()
        .into_iter()
        .map(str::to_string)
        .collect();
    for code in languages.into_iter().flatten() {
        if code.is_empty() {
            continue;
        }
        if let Some(canonical) = canonical_locale(code) {
            if !codes.contains(&canonical) {
                codes.push(canonical);
            }
        }
    }
    codes
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/youtube-caption-languages.test.mjs.
    #[test]
    fn normalizes_legacy_regional_caption_preferences() {
        for (value, expected) in [
            ("en-US", "en"),
            ("de-DE", "de"),
            ("es-AR", "es"),
            ("pt-BR", "pt"),
            ("zh-CN", "zh-Hans"),
            ("zh-TW", "zh-Hant"),
            ("nb-NO", "no"),
            ("nn", "no"),
        ] {
            assert_eq!(
                normalize_youtube_caption_language_code(Some(value)),
                expected,
                "{value}"
            );
        }
    }

    #[test]
    fn bundled_codes_pass_through_and_invalid_values_are_empty() {
        assert_eq!(
            normalize_youtube_caption_language_code(Some("pt-PT")),
            "pt-PT"
        );
        assert_eq!(
            normalize_youtube_caption_language_code(Some("zh-Hant")),
            "zh-Hant"
        );
        assert_eq!(normalize_youtube_caption_language_code(Some("")), "");
        assert_eq!(normalize_youtube_caption_language_code(None), "");
        assert_eq!(normalize_youtube_caption_language_code(Some("en_US")), "");
        assert_eq!(
            youtube_caption_language_fallback_name("en"),
            Some("English")
        );
        assert_eq!(
            youtube_caption_language_codes().len(),
            YOUTUBE_CAPTION_LANGUAGES.len()
        );
    }

    #[test]
    fn merging_keeps_bundled_order_and_appends_new_codes_once() {
        let merged = merge_youtube_caption_language_codes([
            Some("en"),
            Some("xx-YY"),
            Some("xx-yy"),
            None,
            Some(""),
        ]);
        assert_eq!(&merged[..2], ["ab", "aa"]);
        assert_eq!(merged.last().map(String::as_str), Some("xx-YY"));
        assert_eq!(merged.len(), YOUTUBE_CAPTION_LANGUAGES.len() + 1);
    }
}
