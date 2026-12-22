//! Port of `src/renderer/helpers/comment-language-detection.js`.
//!
//! Decides, from an eld language detector's scores, whether comment text is
//! in a language the user cannot read and should be offered a translation.
//!
//! Caller boundary: the eld detector itself is not ported. The caller
//! supplies a [`LanguageDetector`] whose `detect` returns the detected
//! language (empty for none), its per-language scores, and eld's reliability
//! verdict for a ratio. Text cleanup (URLs, domains, handles, hashtags) and
//! script detection are ported here; script membership uses Unicode block
//! ranges for the scripts the original names, which is where its
//! `\p{sc=…}` checks land for letters of those scripts.

const MIN_LANGUAGE_SCORE_MARGIN: f64 = 0.25;
// eld calls a result unreliable below 75% of the language's average score by
// default, which rejects most real Korean text: names and a few English words
// keep it well below that average. The margin against the target language
// still keeps ambiguous text button-free.
const MIN_RELIABILITY_RATIO: f64 = 0.5;
// Text that scores this close in a language the user reads, such as German
// detected as Danish, counts as readable: titles keep their original text, and
// text in an ignored language is not offered a translation.
const MIN_READABLE_SCORE_MARGIN: f64 = 0.1;
// A likely language this close to the detected one wins. Short text in the
// likely language is then detected right far more often, while text in
// another language is rarely mistaken for it.
const MIN_LIKELY_LANGUAGE_SCORE_MARGIN: f64 = 0.05;

/// A URL in text, without sentence punctuation after it. URLs may contain
/// letters like `ü`, but end at CJK text, which these languages write right
/// after a URL and which URLs usually percent-encode. Kept verbatim for
/// callers that build their own pattern; the cleanup below implements it.
pub const URL_PATTERN_SOURCE: &str = r#"\b(?:https?:\/\/|www\.)[^\s\p{scx=Han}\p{scx=Hiragana}\p{scx=Katakana}\p{scx=Hangul}\u3000-\u303F\uFF00-\uFFEF]*[^\s.,;:!?'")\]\p{scx=Han}\p{scx=Hiragana}\p{scx=Katakana}\p{scx=Hangul}\u3000-\u303F\uFF00-\uFFEF]"#;

// About a short sentence in Korean, so that a single foreign word in an
// English comment doesn't offer a translation.
const MIN_NON_LATIN_LETTERS: usize = 12;

// Languages included in eld's medium (M60) detector. Keeping the list
// here lets Settings offer only languages that comment detection can identify.
pub const COMMENT_TRANSLATION_LANGUAGE_CODES: [&str; 60] = [
    "am", "ar", "az", "be", "bg", "bn", "ca", "cs", "da", "de", "el", "en", "es", "et", "eu", "fa",
    "fi", "fr", "gu", "he", "hi", "hr", "hu", "hy", "is", "it", "ja", "ka", "kn", "ko", "ku", "lo",
    "lt", "lv", "ml", "mr", "ms", "nl", "no", "or", "pa", "pl", "pt", "ro", "ru", "sk", "sl", "sq",
    "sr", "sv", "ta", "te", "th", "tl", "tr", "uk", "ur", "vi", "yo", "zh",
];

/// One eld detection result.
#[derive(Clone, Debug, Default)]
pub struct Detection {
    /// The detected language code, empty when eld found none.
    pub language: String,
    pub scores: Vec<(String, f64)>,
}

impl Detection {
    pub fn score(&self, language: &str) -> f64 {
        self.scores
            .iter()
            .find(|(code, _)| code == language)
            .map_or(0.0, |(_, score)| *score)
    }
}

pub trait LanguageDetector {
    fn detect(&self, text: &str) -> Detection;
    /// eld's `result.isReliable(ratio)` for a result this detector produced.
    fn is_reliable(&self, result: &Detection, ratio: f64) -> bool;
}

/// Normalize app locales and saved preferences to the codes used by eld.
/// `None` mirrors a non-string JS value.
pub fn normalize_comment_translation_language_code(language: Option<&str>) -> String {
    let Some(language) = language.filter(|language| !language.is_empty()) else {
        return String::new();
    };
    let base_language = language.split('-').next().unwrap_or("");
    match base_language {
        "nb" | "nn" => "no".to_string(),
        "fil" => "tl".to_string(),
        _ => base_language.to_string(),
    }
}

fn is_cjk_char(c: char) -> bool {
    matches!(c,
        '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' // Han
        | '\u{3040}'..='\u{309F}' // Hiragana
        | '\u{30A0}'..='\u{30FF}' // Katakana
        | '\u{AC00}'..='\u{D7AF}' | '\u{1100}'..='\u{11FF}' // Hangul
        | '\u{3000}'..='\u{303F}' | '\u{FF00}'..='\u{FFEF}')
}

fn is_latin_letter(c: char) -> bool {
    matches!(c,
        'A'..='Z' | 'a'..='z'
        | '\u{00C0}'..='\u{00FF}' | '\u{0100}'..='\u{024F}'
        | '\u{1E00}'..='\u{1EFF}' | '\u{2C60}'..='\u{2C7F}'
        | '\u{A720}'..='\u{A7FF}' | '\u{AB30}'..='\u{AB6F}'
        | '\u{FF21}'..='\u{FF3A}' | '\u{FF41}'..='\u{FF5A}')
        && c.is_alphabetic()
}

fn is_non_latin_letter(c: char) -> bool {
    c.is_alphabetic() && !is_latin_letter(c)
}

/// Removes URLs, domains without a scheme, and `@handles`, replacing each
/// with a space, as the original's ignored-for-detection pattern does.
fn strip_ignored(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some(end) = ignored_span(&chars, i) {
            out.push(' ');
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn ignored_span(chars: &[char], start: usize) -> Option<usize> {
    let rest: String = chars[start..].iter().collect();
    // `@handles` at the start or after whitespace: (?:^|\s)@\S+
    if chars[start] == '@' && (start == 0 || chars[start - 1].is_whitespace()) {
        let mut end = start + 1;
        while end < chars.len() && !chars[end].is_whitespace() {
            end += 1;
        }
        if end > start + 1 {
            return Some(end);
        }
    }
    // URLs: \b(?:https?:\/\/|www\.)… ending before sentence punctuation/CJK.
    let lower = rest.to_ascii_lowercase();
    let url_prefix = ["https://", "http://", "www."]
        .iter()
        .find(|prefix| lower.starts_with(**prefix));
    if let Some(prefix) = url_prefix {
        let word_boundary =
            start == 0 || !(chars[start - 1].is_alphanumeric() || chars[start - 1] == '_');
        if word_boundary {
            let mut end = start + prefix.len();
            while end < chars.len() && !chars[end].is_whitespace() && !is_cjk_char(chars[end]) {
                end += 1;
            }
            // The last character may not be sentence punctuation.
            while end > start + prefix.len()
                && matches!(
                    chars[end - 1],
                    '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' | ')' | ']'
                )
            {
                end -= 1;
            }
            if end > start + prefix.len() {
                return Some(end);
            }
        }
    }
    // Domains without a scheme: (label.)+tld with an optional path, not
    // preceded by a letter, number, `_`, `@`, or `.`.
    let preceded_ok = start == 0
        || !(chars[start - 1].is_alphanumeric() || matches!(chars[start - 1], '_' | '@' | '.'));
    if preceded_ok && (chars[start].is_alphanumeric() || chars[start] == '-') {
        let mut end = start;
        let mut labels = 0;
        let mut last_label = (start, start);
        loop {
            let label_start = end;
            while end < chars.len() && (chars[end].is_alphanumeric() || chars[end] == '-') {
                end += 1;
            }
            if end == label_start {
                break;
            }
            labels += 1;
            last_label = (label_start, end);
            if end < chars.len() && chars[end] == '.' {
                // Only continue when another label follows.
                if end + 1 < chars.len()
                    && (chars[end + 1].is_alphanumeric() || chars[end + 1] == '-')
                {
                    end += 1;
                    continue;
                }
            }
            break;
        }
        let (tld_start, tld_end) = last_label;
        let tld_ok = labels >= 2
            && tld_end - tld_start >= 2
            && chars[tld_start..tld_end]
                .iter()
                .all(|c| c.is_ascii_lowercase());
        if tld_ok {
            // The TLD ends at a word boundary; a following letter/digit
            // would have been part of the label already.
            if end < chars.len() && chars[end] == '/' {
                let mut path_end = end;
                while path_end < chars.len()
                    && !chars[path_end].is_whitespace()
                    && !is_cjk_char(chars[path_end])
                {
                    path_end += 1;
                }
                return Some(path_end);
            }
            return Some(end);
        }
    }
    None
}

/// Replaces hashtags with `replacement(word)`; a hashtag is `#` plus word
/// characters, not preceded by a letter, number, or `_`.
fn replace_hashtags(text: &str, replacement: impl Fn(&str) -> String) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let preceded_ok = i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
        if chars[i] == '#' && preceded_ok {
            let mut end = i + 1;
            while end < chars.len() && (chars[end].is_alphanumeric() || chars[end] == '_') {
                end += 1;
            }
            if end > i + 1 {
                let word: String = chars[i + 1..end].iter().collect();
                out.push_str(&replacement(&word));
                i = end;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// The words of text to detect its language from. Hashtags often hold most of
/// the words of a short Latin title, without which eld can take German for
/// Catalan, but hashtags in another script than the text would outweigh it.
fn get_detected_text(text: &str) -> String {
    let without_links = strip_ignored(text);
    let without_hashtags = replace_hashtags(&without_links, |_| " ".to_string());
    if without_hashtags.chars().any(is_non_latin_letter) {
        return without_hashtags;
    }
    replace_hashtags(&without_links, |word| {
        if word.chars().any(is_non_latin_letter) {
            " ".to_string()
        } else {
            format!(" {word} ")
        }
    })
}

/// Removes Latin words (a Latin letter with surrounding marks, numbers,
/// `_`, and apostrophes), leaving the non-Latin part of the text.
fn strip_latin_words(text: &str) -> String {
    fn is_word_char(c: char) -> bool {
        is_latin_letter(c)
            || c.is_numeric()
            || c == '_'
            || c == '\''
            || c == '\u{2019}'
            || c == '-'
            || ('\u{0300}'..='\u{036F}').contains(&c)
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if is_word_char(chars[i]) {
            let mut end = i;
            let mut has_latin = false;
            while end < chars.len() && is_word_char(chars[end]) {
                has_latin |= is_latin_letter(chars[end]);
                end += 1;
            }
            if has_latin {
                out.push(' ');
            } else {
                out.extend(&chars[i..end]);
            }
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn non_latin_letter_count(text: &str) -> usize {
    text.chars().filter(|c| is_non_latin_letter(*c)).count()
}

/// Whether text is clearly in a language outside `readable_languages`. Short
/// titles rarely reach eld's reliability threshold, so this only requires the
/// detected language to beat every readable one by a margin.
pub fn detect_unreadable_text(
    detector: &dyn LanguageDetector,
    text: &str,
    readable_languages: &[&str],
) -> bool {
    let detected_text = get_detected_text(text);
    if detected_text.trim().is_empty() {
        return false;
    }
    let result = detector.detect(&detected_text);
    let readable: Vec<String> = readable_languages
        .iter()
        .map(|language| normalize_comment_translation_language_code(Some(language)))
        .collect();
    if result.language.is_empty() || readable.contains(&result.language) {
        return false;
    }
    let best_readable_score = readable
        .iter()
        .map(|language| result.score(language))
        .fold(0.0, f64::max);
    result.score(&result.language) - best_readable_score >= MIN_READABLE_SCORE_MARGIN
}

pub fn detect_comment_translation_availability(
    detector: &dyn LanguageDetector,
    text: &str,
    target_language: &str,
    ignored_languages: &[&str],
) -> bool {
    if text.trim().is_empty() || target_language.is_empty() {
        return false;
    }
    let normalized_target = normalize_comment_translation_language_code(Some(target_language));
    if !COMMENT_TRANSLATION_LANGUAGE_CODES.contains(&normalized_target.as_str()) {
        return false;
    }
    let normalized_ignored: Vec<String> = ignored_languages
        .iter()
        .map(|language| normalize_comment_translation_language_code(Some(language)))
        .collect();
    let offers_translation = |detected_text: &str| {
        let result = detector.detect(detected_text);
        if result.language.is_empty()
            || !detector.is_reliable(&result, MIN_RELIABILITY_RATIO)
            || result.language == normalized_target
            || normalized_ignored.contains(&result.language)
        {
            return false;
        }
        let score = result.score(&result.language);
        score - result.score(&normalized_target) >= MIN_LANGUAGE_SCORE_MARGIN
            // Short text in an ignored language often scores almost as high
            // in a related one.
            && normalized_ignored
                .iter()
                .all(|language| score - result.score(language) >= MIN_READABLE_SCORE_MARGIN)
    };

    let detected_text = get_detected_text(text);
    if offers_translation(&detected_text) {
        return true;
    }

    // Latin labels, names and brands can outweigh the actual text, such as a
    // Korean description with a list of social media links.
    let non_latin_text = strip_latin_words(&detected_text);
    if non_latin_text != detected_text
        && non_latin_letter_count(&non_latin_text) >= MIN_NON_LATIN_LETTERS
        && offers_translation(&non_latin_text)
    {
        return true;
    }

    let mut languages = vec![normalized_target];
    languages.extend(normalized_ignored);
    is_in_script_of_no_language(&detected_text, &languages)
}

/// The most likely language of text, to choose the models that translate it
/// on the device. Like translation offers, this prefers the non-Latin part of
/// text whose Latin words are only labels, names and links. Returns an eld
/// language code, or an empty string when there are no words.
pub fn detect_text_language(
    detector: &dyn LanguageDetector,
    text: &str,
    likely_language: Option<&str>,
) -> String {
    let detected_text = get_detected_text(text);
    if detected_text.trim().is_empty() {
        return String::new();
    }
    let non_latin_text = strip_latin_words(&detected_text);
    if non_latin_text != detected_text
        && non_latin_letter_count(&non_latin_text) >= MIN_NON_LATIN_LETTERS
    {
        let result = detector.detect(&non_latin_text);
        if !result.language.is_empty() && detector.is_reliable(&result, MIN_RELIABILITY_RATIO) {
            return prefer_likely_language(&result, likely_language);
        }
    }
    prefer_likely_language(&detector.detect(&detected_text), likely_language)
}

/// Short text often scores almost as high in a related language, such as
/// German in Finnish or Danish, which the likely language settles.
fn prefer_likely_language(result: &Detection, likely_language: Option<&str>) -> String {
    let likely = normalize_comment_translation_language_code(likely_language);
    if result.language.is_empty()
        || !COMMENT_TRANSLATION_LANGUAGE_CODES.contains(&likely.as_str())
        || likely == result.language
    {
        return result.language.clone();
    }
    if result.score(&result.language) - result.score(&likely) < MIN_LIKELY_LANGUAGE_SCORE_MARGIN {
        likely
    } else {
        result.language.clone()
    }
}

// The scripts each language is written in, apart from Latin, which every
// language that is not listed uses. Languages with several scripts, such as
// Punjabi in Shahmukhi or Iranian Azerbaijani, list all of them.
fn language_scripts(language: &str) -> &'static [&'static str] {
    match language {
        "am" => &["Ethiopic"],
        "az" => &["Latin", "Arabic"],
        "ar" => &["Arabic"],
        "be" => &["Cyrillic"],
        "bg" => &["Cyrillic"],
        "bn" => &["Bengali"],
        "el" => &["Greek"],
        "fa" => &["Arabic"],
        "gu" => &["Gujarati"],
        "he" => &["Hebrew"],
        "hi" => &["Devanagari"],
        "hy" => &["Armenian"],
        "ja" => &["Han", "Hiragana", "Katakana"],
        "ka" => &["Georgian"],
        "kn" => &["Kannada"],
        "ko" => &["Hangul", "Han"],
        "ku" => &["Latin", "Arabic"],
        "lo" => &["Lao"],
        "ml" => &["Malayalam"],
        "mr" => &["Devanagari"],
        "or" => &["Oriya"],
        "pa" => &["Gurmukhi", "Arabic"],
        "ru" => &["Cyrillic"],
        "sr" => &["Cyrillic", "Latin"],
        "ta" => &["Tamil"],
        "te" => &["Telugu"],
        "th" => &["Thai"],
        "uk" => &["Cyrillic"],
        "ur" => &["Arabic"],
        "zh" => &["Han"],
        _ => &["Latin"],
    }
}

fn script_of(c: char) -> Option<&'static str> {
    if is_latin_letter(c) {
        return Some("Latin");
    }
    Some(match c {
        '\u{1200}'..='\u{137F}' | '\u{1380}'..='\u{139F}' | '\u{2D80}'..='\u{2DDF}' => "Ethiopic",
        '\u{0600}'..='\u{06FF}'
        | '\u{0750}'..='\u{077F}'
        | '\u{08A0}'..='\u{08FF}'
        | '\u{FB50}'..='\u{FDFF}'
        | '\u{FE70}'..='\u{FEFF}' => "Arabic",
        '\u{0400}'..='\u{04FF}'
        | '\u{0500}'..='\u{052F}'
        | '\u{2DE0}'..='\u{2DFF}'
        | '\u{A640}'..='\u{A69F}' => "Cyrillic",
        '\u{0980}'..='\u{09FF}' => "Bengali",
        '\u{0370}'..='\u{03FF}' | '\u{1F00}'..='\u{1FFF}' => "Greek",
        '\u{0A80}'..='\u{0AFF}' => "Gujarati",
        '\u{0590}'..='\u{05FF}' | '\u{FB1D}'..='\u{FB4F}' => "Hebrew",
        '\u{0900}'..='\u{097F}' | '\u{A8E0}'..='\u{A8FF}' => "Devanagari",
        '\u{0530}'..='\u{058F}' | '\u{FB13}'..='\u{FB17}' => "Armenian",
        '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '\u{F900}'..='\u{FAFF}' => "Han",
        '\u{3040}'..='\u{309F}' => "Hiragana",
        '\u{30A0}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' => "Katakana",
        '\u{10A0}'..='\u{10FF}' | '\u{2D00}'..='\u{2D2F}' => "Georgian",
        '\u{0C80}'..='\u{0CFF}' => "Kannada",
        '\u{AC00}'..='\u{D7AF}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' => "Hangul",
        '\u{0E80}'..='\u{0EFF}' => "Lao",
        '\u{0D00}'..='\u{0D7F}' => "Malayalam",
        '\u{0B00}'..='\u{0B7F}' => "Oriya",
        '\u{0A00}'..='\u{0A7F}' => "Gurmukhi",
        '\u{0B80}'..='\u{0BFF}' => "Tamil",
        '\u{0C00}'..='\u{0C7F}' => "Telugu",
        '\u{0E00}'..='\u{0E7F}' => "Thai",
        _ => return None,
    })
}

// Fewer letters, such as "ok", are rarely worth a translation. A CJK
// character is a word on its own.
const MIN_SCRIPT_LETTERS: usize = 3;
const MIN_CJK_SCRIPT_LETTERS: usize = 2;

/// Whether all letters of text are in a script that none of these languages
/// use, such as a reply too short for detection, like "Awesome!", for a
/// Russian reader. Such text is certainly in none of them.
fn is_in_script_of_no_language(text: &str, languages: &[String]) -> bool {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    let mut scripts: Vec<&str> = Vec::new();
    for letter in &letters {
        let Some(script) = script_of(*letter) else {
            // Letters of other scripts could belong to any language.
            return false;
        };
        if !scripts.contains(&script) {
            scripts.push(script);
        }
    }
    let minimum = if scripts
        .iter()
        .all(|script| ["Han", "Hiragana", "Katakana", "Hangul"].contains(script))
    {
        MIN_CJK_SCRIPT_LETTERS
    } else {
        MIN_SCRIPT_LETTERS
    };
    if letters.len() < minimum {
        return false;
    }
    let used_scripts: Vec<&str> = languages
        .iter()
        .flat_map(|language| language_scripts(language).iter().copied())
        .collect();
    scripts.iter().all(|script| !used_scripts.contains(script))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct FakeDetector {
        language: &'static str,
        scores: Vec<(&'static str, f64)>,
        reliable: bool,
        seen: RefCell<Vec<String>>,
    }

    impl FakeDetector {
        fn new(language: &'static str, scores: Vec<(&'static str, f64)>) -> Self {
            FakeDetector {
                language,
                scores,
                reliable: true,
                seen: RefCell::new(Vec::new()),
            }
        }
    }

    impl LanguageDetector for FakeDetector {
        fn detect(&self, text: &str) -> Detection {
            self.seen.borrow_mut().push(text.to_string());
            Detection {
                language: self.language.to_string(),
                scores: self
                    .scores
                    .iter()
                    .map(|(code, score)| (code.to_string(), *score))
                    .collect(),
            }
        }

        fn is_reliable(&self, _result: &Detection, _ratio: f64) -> bool {
            self.reliable
        }
    }

    #[test]
    fn normalize_language_codes() {
        assert_eq!(normalize_comment_translation_language_code(None), "");
        assert_eq!(normalize_comment_translation_language_code(Some("")), "");
        assert_eq!(
            normalize_comment_translation_language_code(Some("nb-NO")),
            "no"
        );
        assert_eq!(
            normalize_comment_translation_language_code(Some("nn")),
            "no"
        );
        assert_eq!(
            normalize_comment_translation_language_code(Some("fil-PH")),
            "tl"
        );
        assert_eq!(
            normalize_comment_translation_language_code(Some("en-US")),
            "en"
        );
        assert_eq!(COMMENT_TRANSLATION_LANGUAGE_CODES.len(), 60);
    }

    #[test]
    fn detected_text_strips_links_handles_and_domains() {
        let text = get_detected_text(
            "see https://example.com/path. and www.foo.bar/x @someone example.org/page hello",
        );
        assert!(!text.contains("example.com"), "{text}");
        assert!(!text.contains("foo.bar"), "{text}");
        assert!(!text.contains("@someone"), "{text}");
        assert!(!text.contains("example.org"), "{text}");
        assert!(text.contains("hello"), "{text}");
    }

    #[test]
    fn hashtags_kept_only_for_latin_text() {
        assert!(get_detected_text("Guten Tag #Welt").contains(" Welt "));
        // Non-Latin text drops hashtags entirely.
        let korean = get_detected_text("안녕하세요 #hello");
        assert!(!korean.contains("hello"), "{korean}");
    }

    #[test]
    fn unreadable_needs_margin_over_readable() {
        let detector = FakeDetector::new("de", vec![("de", 0.9), ("en", 0.5)]);
        assert!(detect_unreadable_text(
            &detector,
            "Guten Tag zusammen",
            &["en"]
        ));
        let close = FakeDetector::new("de", vec![("de", 0.55), ("en", 0.5)]);
        assert!(!detect_unreadable_text(&close, "Guten Tag", &["en"]));
        let readable = FakeDetector::new("en", vec![("en", 0.9)]);
        assert!(!detect_unreadable_text(
            &readable,
            "Hello there",
            &["en-US"]
        ));
        assert!(!detect_unreadable_text(
            &detector,
            "https://example.com",
            &["en"]
        ));
    }

    #[test]
    fn availability_needs_reliable_margin_and_known_target() {
        let detector = FakeDetector::new("ko", vec![("ko", 0.9), ("en", 0.2)]);
        assert!(detect_comment_translation_availability(
            &detector,
            "안녕하세요 반갑습니다",
            "en",
            &[]
        ));
        // Target language eld cannot identify.
        assert!(!detect_comment_translation_availability(
            &detector,
            "안녕하세요",
            "xx",
            &[]
        ));
        // Ignored language close behind the detected one blocks the offer.
        let close_ignored = FakeDetector::new("da", vec![("da", 0.9), ("de", 0.85), ("en", 0.1)]);
        assert!(!detect_comment_translation_availability(
            &close_ignored,
            "God dag allesammen",
            "en",
            &["de"]
        ));
        let mut unreliable = FakeDetector::new("ko", vec![("ko", 0.9), ("en", 0.2)]);
        unreliable.reliable = false;
        // Latin text has no script fallback, so unreliability blocks it.
        assert!(!detect_comment_translation_availability(
            &unreliable,
            "Bonjour tout le monde",
            "en",
            &[]
        ));
    }

    #[test]
    fn script_fallback_for_short_foreign_text() {
        // Detector finds nothing, but Latin text is certainly not Russian.
        let detector = FakeDetector::new("", vec![]);
        assert!(detect_comment_translation_availability(
            &detector,
            "Awesome!",
            "ru",
            &[]
        ));
        // Two letters are too few.
        assert!(!detect_comment_translation_availability(
            &detector,
            "ok",
            "ru",
            &[]
        ));
        // Two CJK characters are enough.
        assert!(detect_comment_translation_availability(
            &detector,
            "你好",
            "en",
            &[]
        ));
    }

    #[test]
    fn text_language_prefers_likely_when_close() {
        let detector = FakeDetector::new("da", vec![("da", 0.60), ("de", 0.57)]);
        assert_eq!(
            detect_text_language(&detector, "Guten Tag", Some("de")),
            "de"
        );
        let clear = FakeDetector::new("da", vec![("da", 0.9), ("de", 0.5)]);
        assert_eq!(detect_text_language(&clear, "God dag", Some("de")), "da");
        assert_eq!(detect_text_language(&clear, "  ", None), "");
        assert_eq!(detect_text_language(&clear, "God dag", Some("xx")), "da");
    }
}
