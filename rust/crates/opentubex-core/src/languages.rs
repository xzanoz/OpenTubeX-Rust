//! On-device translation model languages, ported from
//! `src/renderer/helpers/translation/languages.js`.
//! The mapping and step cases mirror
//! `tests/unit/device-translation-catalog.test.mjs`; the remaining tests
//! cover branches of the source that test does not reach.
//!
//! Caller boundary: `None` stands for a language value that is not a
//! string, which the JavaScript original also maps to an empty string.

/// The languages that Mozilla's models translate between, through English.
/// Messages one sends can be translated into these with either service.
pub const MODEL_LANGUAGES: [&str; 58] = [
    "af", "ar", "az", "be", "bg", "bn", "bs", "ca", "cs", "da", "de", "el", "en", "es", "et", "eu",
    "fa", "fi", "fr", "gl", "gu", "he", "hi", "hr", "hu", "id", "is", "it", "ja", "kn", "ko", "lt",
    "lv", "ml", "mr", "ms", "nb", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sq", "sr", "sv", "ta",
    "te", "th", "tl", "tr", "ug", "uk", "ur", "vi", "zh-Hans", "zh-Hant",
];

// Common characters that Simplified and Traditional Chinese write
// differently, in matching order.
const SIMPLIFIED_CHARACTERS: &str =
    "们这个说时来会对为国学发过还没么样经东见长话让开关问间动体点实现进从头亲机爱欢乐车电视频买卖钱觉读书写听语认识应该谁后边号员门题业务产华议";
const TRADITIONAL_CHARACTERS: &str =
    "們這個說時來會對為國學發過還沒麼樣經東見長話讓開關問間動體點實現進從頭親機愛歡樂車電視頻買賣錢覺讀書寫聽語認識應該誰後邊號員門題業務產華議";

/// Whether Chinese text is written in Traditional characters. Language
/// detection only tells that text is Chinese, while each script has its own
/// models.
pub fn is_traditional_chinese(text: &str) -> bool {
    let mut simplified = 0;
    let mut traditional = 0;
    for character in text.chars() {
        if SIMPLIFIED_CHARACTERS.contains(character) {
            simplified += 1;
        } else if TRADITIONAL_CHARACTERS.contains(character) {
            traditional += 1;
        }
    }
    traditional > simplified
}

/// Maps a language code, such as an app locale, a YouTube caption language
/// or a detected language, to the code of the on-device translation models.
/// `text` is Chinese text, to tell its script from when the code doesn't.
/// Returns an empty string when there is no language.
pub fn to_model_language(language: Option<&str>, text: &str) -> String {
    let Some(language) = language.filter(|language| !language.is_empty()) else {
        return String::new();
    };

    // The JavaScript original replaces only the first underscore.
    let language = language.replacen('_', "-", 1);
    let mut parts = language.split('-');
    let base = parts.next().unwrap_or("");
    let subtags: Vec<&str> = parts.collect();
    let lower_base = base.to_lowercase();
    if lower_base == "zh" {
        let has_subtag = |wanted: &[&str]| {
            subtags.iter().any(|subtag| {
                wanted
                    .iter()
                    .any(|wanted| subtag.eq_ignore_ascii_case(wanted))
            })
        };
        // A script, as in `zh-Hans-TW`, says more than a region.
        if has_subtag(&["hant"]) {
            return "zh-Hant".to_string();
        }
        if has_subtag(&["hans"]) {
            return "zh-Hans".to_string();
        }
        if has_subtag(&["tw", "hk", "mo"]) {
            return "zh-Hant".to_string();
        }
        if has_subtag(&["cn", "sg"]) {
            return "zh-Hans".to_string();
        }
        return if is_traditional_chinese(text) {
            "zh-Hant".to_string()
        } else {
            "zh-Hans".to_string()
        };
    }
    match lower_base.as_str() {
        // Norwegian has Bokmål models, which Nynorsk readers understand too.
        "no" | "nn" => "nb".to_string(),
        "fil" => "tl".to_string(),
        "iw" => "he".to_string(),
        "in" => "id".to_string(),
        _ => lower_base,
    }
}

/// The model directions that translate between two languages. Models exist
/// between English and each other language, so other pairs pivot through
/// English.
pub fn get_translation_steps<'a>(
    source_language: &'a str,
    target_language: &'a str,
) -> Vec<(&'a str, &'a str)> {
    if source_language == target_language {
        Vec::new()
    } else if source_language == "en" || target_language == "en" {
        vec![(source_language, target_language)]
    } else {
        vec![(source_language, "en"), ("en", target_language)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_app_and_detected_languages_to_the_models() {
        assert_eq!(to_model_language(Some("zh-TW"), ""), "zh-Hant");
        assert_eq!(to_model_language(Some("zh-Hans-TW"), ""), "zh-Hans");
        assert_eq!(to_model_language(Some("zh"), "我們這個說話"), "zh-Hant");
        assert_eq!(to_model_language(Some("zh"), "我们这个说话"), "zh-Hans");
        assert_eq!(to_model_language(Some("no"), ""), "nb");
        assert_eq!(to_model_language(Some("pt-BR"), ""), "pt");
    }

    #[test]
    fn chinese_script_wins_over_region_and_text_breaks_ties() {
        assert_eq!(to_model_language(Some("zh-Hant-CN"), ""), "zh-Hant");
        assert_eq!(to_model_language(Some("zh-HK"), ""), "zh-Hant");
        assert_eq!(to_model_language(Some("zh-SG"), ""), "zh-Hans");
        assert_eq!(to_model_language(Some("zh"), ""), "zh-Hans");
        assert!(is_traditional_chinese("們這"));
        assert!(!is_traditional_chinese("们这"));
        assert!(!is_traditional_chinese("们們"));
    }

    #[test]
    fn legacy_and_regional_codes_map_to_their_models() {
        assert_eq!(to_model_language(Some("nn"), ""), "nb");
        assert_eq!(to_model_language(Some("fil"), ""), "tl");
        assert_eq!(to_model_language(Some("iw"), ""), "he");
        assert_eq!(to_model_language(Some("in"), ""), "id");
        assert_eq!(to_model_language(Some("EN_us"), ""), "en");
        assert_eq!(to_model_language(Some(""), ""), "");
        assert_eq!(to_model_language(None, ""), "");
    }

    #[test]
    fn translation_steps_pivot_through_english() {
        assert_eq!(
            get_translation_steps("de", "fr"),
            [("de", "en"), ("en", "fr")]
        );
        assert_eq!(get_translation_steps("en", "fr"), [("en", "fr")]);
        assert_eq!(get_translation_steps("fr", "en"), [("fr", "en")]);
        assert!(get_translation_steps("fr", "fr").is_empty());
    }
}
