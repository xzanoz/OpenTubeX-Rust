//! Port of `src/renderer/helpers/original-text.js`.
//!
//! No JS unit test covers this module directly, so the tests below follow
//! the branches of the source. Caller boundary: the store/i18n settings,
//! `getReadableLanguages`/`isReadableLanguage`, the language-detection
//! promise, and the oEmbed cache/fetch stay with the caller; this module
//! only decides which text shows and keeps the detection cache.

pub const DETECTION_CACHE_LIMIT: usize = 1000;

/// The fields of an adaptive format this module reads.
#[derive(Clone, Debug, PartialEq)]
pub struct AdaptiveFormat {
    pub has_audio: bool,
    pub is_original: bool,
    pub language: Option<String>,
}

/// The fields of a caption track this module reads.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptionTrack {
    pub kind: String,
    pub language_code: String,
}

/// The spoken language of a video, which its title and description
/// usually share.
pub fn original_video_language(
    adaptive_formats: &[AdaptiveFormat],
    caption_tracks: &[CaptionTrack],
) -> Option<String> {
    // Videos with dubs mark the original audio track. An empty language
    // is falsy in the original and falls through.
    if let Some(language) = adaptive_formats
        .iter()
        .find(|format| format.has_audio && format.is_original)
        .and_then(|format| format.language.clone())
        .filter(|language| !language.is_empty())
    {
        return Some(language);
    }

    // Otherwise the single automatic caption track transcribes the only
    // audio track.
    let mut automatic = caption_tracks.iter().filter(|track| track.kind == "asr");
    match (automatic.next(), automatic.next()) {
        (Some(only), None) => Some(only.language_code.clone()),
        _ => None,
    }
}

/// Whether the original text shows, or detection is still needed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OriginalTextDecision {
    Shows(bool),
    /// Run language detection for this cache key, then report the result
    /// through [`OriginalText::record_detection`].
    Detect {
        key: String,
    },
}

/// The unreadable-text detection cache, keyed by readable languages and
/// text, oldest entry first.
#[derive(Default)]
pub struct OriginalText {
    cache: Vec<(String, bool)>,
}

impl OriginalText {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether to show original text instead of YouTube's translation of
    /// it, once the Prefer untranslated video text setting applies.
    /// `language_readable` is `Some(isReadableLanguage(language, ..))`
    /// when YouTube told the original's language, else `None`.
    pub fn shows_original_text(
        &self,
        avoid_translation_languages: &str,
        original: &str,
        translated: Option<&str>,
        language_readable: Option<bool>,
        readable_languages: &[&str],
    ) -> OriginalTextDecision {
        if avoid_translation_languages != "readable"
            || translated.is_none_or(|translated| translated.is_empty())
            || translated == Some(original)
        {
            return OriginalTextDecision::Shows(true);
        }
        if let Some(readable) = language_readable {
            return OriginalTextDecision::Shows(readable);
        }
        let key = format!("{}\n{original}", readable_languages.join(","));
        match self.cache.iter().find(|(cached, _)| *cached == key) {
            Some((_, unreadable)) => OriginalTextDecision::Shows(!unreadable),
            None => OriginalTextDecision::Detect { key },
        }
    }

    /// Records a detection outcome and returns whether the original
    /// shows. `None` is a failed detection: undetectable text keeps the
    /// original, which the setting prefers, and nothing is cached.
    pub fn record_detection(&mut self, key: String, unreadable: Option<bool>) -> bool {
        let Some(unreadable) = unreadable else {
            return true;
        };
        if self.cache.len() >= DETECTION_CACHE_LIMIT {
            self.cache.remove(0);
        }
        self.cache.push((key, unreadable));
        !unreadable
    }
}

/// The title to show from the oEmbed cache. `shows_original` is `None`
/// while the original title's language is still being detected.
pub fn cached_preferred_video_title(
    original: Option<&str>,
    translated_title: Option<&str>,
    shows_original: Option<bool>,
) -> Option<String> {
    let original = original.filter(|title| !title.is_empty())?;
    match shows_original {
        None => None,
        Some(true) => Some(original.to_string()),
        Some(false) => translated_title.map(str::to_string),
    }
}

/// The title to show once the original title and the decision are known.
pub fn preferred_video_title(
    original: Option<&str>,
    translated_title: Option<&str>,
    shows_original: bool,
) -> Option<String> {
    let original = original.filter(|title| !title.is_empty())?;
    if shows_original {
        Some(original.to_string())
    } else {
        Some(translated_title.unwrap_or(original).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(has_audio: bool, is_original: bool, language: Option<&str>) -> AdaptiveFormat {
        AdaptiveFormat {
            has_audio,
            is_original,
            language: language.map(str::to_string),
        }
    }

    fn track(kind: &str, language_code: &str) -> CaptionTrack {
        CaptionTrack {
            kind: kind.to_string(),
            language_code: language_code.to_string(),
        }
    }

    #[test]
    fn original_audio_track_wins_over_captions() {
        let formats = [
            format(true, false, Some("es")),
            format(false, true, Some("fr")),
            format(true, true, Some("de")),
        ];
        assert_eq!(
            original_video_language(&formats, &[track("asr", "en")]),
            Some("de".to_string())
        );
    }

    #[test]
    fn a_single_automatic_caption_track_gives_the_language() {
        assert_eq!(
            original_video_language(&[], &[track("standard", "es"), track("asr", "ja")]),
            Some("ja".to_string())
        );
        assert_eq!(
            original_video_language(&[], &[track("asr", "ja"), track("asr", "ko")]),
            None
        );
        assert_eq!(original_video_language(&[], &[]), None);
        // An empty original-audio language falls through to captions.
        assert_eq!(
            original_video_language(&[format(true, true, Some(""))], &[track("asr", "it")]),
            Some("it".to_string())
        );
    }

    #[test]
    fn original_shows_without_the_readable_setting_or_a_translation() {
        let text = OriginalText::new();
        for (setting, translated) in [
            ("off", Some("Hola")),
            ("readable", None),
            ("readable", Some("")),
            ("readable", Some("Hello")),
        ] {
            assert_eq!(
                text.shows_original_text(setting, "Hello", translated, None, &["en"]),
                OriginalTextDecision::Shows(true)
            );
        }
    }

    #[test]
    fn a_known_language_decides_without_detection() {
        let text = OriginalText::new();
        assert_eq!(
            text.shows_original_text("readable", "Hallo", Some("Hello"), Some(true), &["de"]),
            OriginalTextDecision::Shows(true)
        );
        assert_eq!(
            text.shows_original_text("readable", "Hallo", Some("Hello"), Some(false), &["en"]),
            OriginalTextDecision::Shows(false)
        );
    }

    #[test]
    fn detection_is_cached_by_readable_languages_and_text() {
        let mut text = OriginalText::new();
        let decision =
            text.shows_original_text("readable", "Hallo", Some("Hello"), None, &["en", "fr"]);
        let OriginalTextDecision::Detect { key } = decision else {
            panic!("expected detection, got {decision:?}");
        };
        assert_eq!(key, "en,fr\nHallo");
        assert!(!text.record_detection(key, Some(true)));
        assert_eq!(
            text.shows_original_text("readable", "Hallo", Some("Hello"), None, &["en", "fr"]),
            OriginalTextDecision::Shows(false)
        );
        // Other readable languages are a different cache entry.
        assert!(matches!(
            text.shows_original_text("readable", "Hallo", Some("Hello"), None, &["de"]),
            OriginalTextDecision::Detect { .. }
        ));
    }

    #[test]
    fn failed_detection_keeps_the_original_and_caches_nothing() {
        let mut text = OriginalText::new();
        assert!(text.record_detection("en\nHallo".to_string(), None));
        assert!(matches!(
            text.shows_original_text("readable", "Hallo", Some("Hello"), None, &["en"]),
            OriginalTextDecision::Detect { .. }
        ));
    }

    #[test]
    fn the_cache_evicts_the_oldest_entry_at_the_limit() {
        let mut text = OriginalText::new();
        for index in 0..DETECTION_CACHE_LIMIT {
            text.record_detection(format!("en\ntext{index}"), Some(false));
        }
        text.record_detection("en\nnew".to_string(), Some(false));
        assert_eq!(text.cache.len(), DETECTION_CACHE_LIMIT);
        assert_eq!(text.cache[0].0, "en\ntext1");
    }

    #[test]
    fn preferred_title_waits_for_detection_only_in_the_cached_path() {
        assert_eq!(
            cached_preferred_video_title(None, Some("Hello"), Some(true)),
            None
        );
        assert_eq!(
            cached_preferred_video_title(Some("Hallo"), Some("Hello"), None),
            None
        );
        assert_eq!(
            cached_preferred_video_title(Some("Hallo"), Some("Hello"), Some(true)),
            Some("Hallo".to_string())
        );
        assert_eq!(
            cached_preferred_video_title(Some("Hallo"), Some("Hello"), Some(false)),
            Some("Hello".to_string())
        );
        assert_eq!(preferred_video_title(None, Some("Hello"), true), None);
        assert_eq!(
            preferred_video_title(Some("Hallo"), None, false),
            Some("Hallo".to_string())
        );
    }
}
