//! Port of the pure state logic in
//! `src/renderer/composables/useTextTranslation.js`.
//!
//! Caller boundary: Vue reactivity, the store, `Intl.DisplayNames`,
//! language detection, the translation service, and error toasts stay with
//! the caller. It feeds setting values and detection/translation results
//! in and applies the decisions returned here.

/// The target language's display name: the locale itself when no language
/// could be normalized, else the `Intl.DisplayNames` result, falling back
/// to the language code when that lookup yields nothing.
pub fn target_language_name<'a>(
    locale: &'a str,
    language: Option<&'a str>,
    display_name: Option<&'a str>,
) -> &'a str {
    match language {
        None => locale,
        Some(language) => display_name.unwrap_or(language),
    }
}

/// Ignored languages from the store; anything that is not an array (the
/// caller passes `None`) means none are ignored.
pub fn ignored_languages(stored: Option<&[String]>) -> Vec<String> {
    stored.map_or_else(Vec::new, <[String]>::to_vec)
}

/// The key identifying one text in one target language. A missing
/// language stringifies as JS `null` does in the template literal.
pub fn translation_key(language: Option<&str>, text: &str) -> String {
    format!("{}\n{text}", language.unwrap_or("null"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Translation {
    pub source: String,
    pub language: String,
    pub text: String,
}

/// A detection the caller should run, tagged with its generation so a
/// stale result can be dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectionRequest {
    pub generation: u64,
    pub text: String,
    pub language: String,
    pub automatic: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleAction {
    /// The translation was shown; show the original instead.
    Hide,
    /// Load (or reveal the cached) translation.
    Load,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadAction {
    /// A cached translation for this text and language exists; show it.
    ShowCached,
    /// Another load is in flight; do nothing.
    AlreadyLoading,
    /// Start loading.
    Start,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadFailure {
    /// No message: a declined download, or a failed automatic attempt.
    Silent,
    /// Log the error and show the failure toast.
    Toast,
}

#[derive(Clone, Debug, Default)]
pub struct TextTranslation {
    pub available: bool,
    pub loading: bool,
    pub show_translation: bool,
    pub translation: Option<Translation>,
    detection_generation: u64,
    /// Each text is translated automatically only once, and not after the
    /// user translated it by hand, so Show original sticks.
    handled_keys: Vec<String>,
    /// The text and language detection last offered a translation for.
    offered_key: String,
    disposed: bool,
}

impl TextTranslation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn dispose(&mut self) {
        self.disposed = true;
    }

    /// Reacts to a text/language/settings change. `previous_text` is the
    /// text before the change, `None` on the immediate first run.
    pub fn begin_detection(
        &mut self,
        text: &str,
        language: Option<&str>,
        enabled: bool,
        automatic: bool,
        previous_text: Option<&str>,
    ) -> Option<DetectionRequest> {
        self.detection_generation += 1;
        self.available = false;
        self.offered_key.clear();
        if let Some(previous) = previous_text {
            if previous != text {
                self.show_translation = false;
            }
        }
        let language = language?;
        if !enabled || text.trim().is_empty() {
            return None;
        }
        Some(DetectionRequest {
            generation: self.detection_generation,
            text: text.to_string(),
            language: language.to_string(),
            automatic,
        })
    }

    /// Applies a detection result; returns whether to translate
    /// automatically. A result from an older generation is dropped.
    pub fn finish_detection(&mut self, request: &DetectionRequest, offer: bool) -> bool {
        if request.generation != self.detection_generation {
            return false;
        }
        self.available = offer;
        if offer {
            self.offered_key = translation_key(Some(&request.language), &request.text);
        }
        offer && request.automatic
    }

    /// The translated plain text while it is shown, otherwise `None`. A
    /// translation for another text or language stays hidden.
    pub fn translated_text(
        &self,
        current_text: &str,
        target_language: Option<&str>,
    ) -> Option<&str> {
        if !self.available || !self.show_translation {
            return None;
        }
        let current = self.translation.as_ref()?;
        if Some(current.language.as_str()) != target_language || current.source != current_text {
            return None;
        }
        Some(&current.text)
    }

    /// Whether a queued automatic translation may still run when its turn
    /// comes.
    pub fn can_translate_automatically(
        &self,
        key: &str,
        automatic: bool,
        translated_is_shown: bool,
        current_key: &str,
    ) -> bool {
        !self.disposed
            && automatic
            && !translated_is_shown
            && !self.handled_keys.iter().any(|handled| handled == key)
            && self.offered_key == key
            && current_key == key
    }

    /// Claims a queued automatic translation. While another text is still
    /// loading the claim fails without marking the key handled, so this
    /// one is tried again afterwards.
    pub fn claim_automatic(&mut self, key: &str) -> bool {
        if self.loading {
            return false;
        }
        self.handled_keys.push(key.to_string());
        true
    }

    pub fn toggle(&mut self, current_key: &str, translated_is_shown: bool) -> ToggleAction {
        self.handled_keys.push(current_key.to_string());
        if translated_is_shown {
            self.show_translation = false;
            ToggleAction::Hide
        } else {
            ToggleAction::Load
        }
    }

    pub fn begin_load(&mut self, source: &str, language: Option<&str>) -> LoadAction {
        if let Some(cached) = &self.translation {
            if cached.source == source && Some(cached.language.as_str()) == language {
                self.show_translation = true;
                return LoadAction::ShowCached;
            }
        }
        if self.loading {
            return LoadAction::AlreadyLoading;
        }
        self.loading = true;
        LoadAction::Start
    }

    /// Stores a finished translation. It is shown only if the text did not
    /// change meanwhile.
    pub fn finish_load(
        &mut self,
        source: String,
        language: String,
        text: String,
        current_text: &str,
    ) {
        self.show_translation = current_text == source;
        self.translation = Some(Translation {
            source,
            language,
            text,
        });
        self.loading = false;
    }

    /// A download the user declined, or one automatic translations do not
    /// start, needs no message.
    pub fn fail_load(&mut self, automatically: bool, download_not_confirmed: bool) -> LoadFailure {
        self.loading = false;
        if download_not_confirmed || automatically {
            LoadFailure::Silent
        } else {
            LoadFailure::Toast
        }
    }

    /// After a load ends, whether an automatic translation should be
    /// retried because the text or language changed while it loaded.
    pub fn should_retry_automatic(
        &self,
        automatic: bool,
        current_key: &str,
        translated_is_shown: bool,
    ) -> bool {
        !self.disposed && automatic && self.offered_key == current_key && !translated_is_shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered() -> TextTranslation {
        let mut state = TextTranslation::new();
        let request = state
            .begin_detection("Hola", Some("en"), true, true, None)
            .expect("detection");
        assert!(state.finish_detection(&request, true));
        state
    }

    #[test]
    fn display_name_fallbacks() {
        assert_eq!(target_language_name("pt-BR", None, Some("x")), "pt-BR");
        assert_eq!(
            target_language_name("en", Some("es"), Some("Spanish")),
            "Spanish"
        );
        assert_eq!(target_language_name("en", Some("es"), None), "es");
        assert_eq!(ignored_languages(None), Vec::<String>::new());
        assert_eq!(ignored_languages(Some(&["es".to_string()])), ["es"]);
    }

    #[test]
    fn key_stringifies_missing_language_like_js() {
        assert_eq!(translation_key(Some("en"), "a\nb"), "en\na\nb");
        assert_eq!(translation_key(None, "a"), "null\na");
    }

    #[test]
    fn detection_gates_on_enabled_language_and_blank_text() {
        let mut state = TextTranslation::new();
        assert!(state
            .begin_detection("Hola", Some("en"), false, false, None)
            .is_none());
        assert!(state
            .begin_detection("Hola", None, true, false, None)
            .is_none());
        assert!(state
            .begin_detection("  \n ", Some("en"), true, false, None)
            .is_none());
        assert!(!state.available);
    }

    #[test]
    fn text_change_hides_translation_but_language_change_does_not() {
        let mut state = offered();
        state.show_translation = true;
        state.begin_detection("Hola", Some("fr"), true, false, Some("Hola"));
        assert!(state.show_translation);
        state.begin_detection("Bonjour", Some("fr"), true, false, Some("Hola"));
        assert!(!state.show_translation);
    }

    #[test]
    fn stale_detection_result_is_dropped() {
        let mut state = TextTranslation::new();
        let first = state
            .begin_detection("Hola", Some("en"), true, true, None)
            .unwrap();
        let second = state
            .begin_detection("Bonjour", Some("en"), true, true, Some("Hola"))
            .unwrap();
        assert!(!state.finish_detection(&first, true));
        assert!(!state.available);
        assert!(state.finish_detection(&second, true));
        assert!(state.available);
    }

    #[test]
    fn no_offer_means_no_automatic_translation() {
        let mut state = TextTranslation::new();
        let request = state
            .begin_detection("Hello", Some("en"), true, true, None)
            .unwrap();
        assert!(!state.finish_detection(&request, false));
        assert!(!state.available);
    }

    #[test]
    fn translated_text_requires_matching_source_and_language() {
        let mut state = offered();
        state.translation = Some(Translation {
            source: "Hola".into(),
            language: "en".into(),
            text: "Hello".into(),
        });
        assert_eq!(state.translated_text("Hola", Some("en")), None);
        state.show_translation = true;
        assert_eq!(state.translated_text("Hola", Some("en")), Some("Hello"));
        assert_eq!(state.translated_text("Otra", Some("en")), None);
        assert_eq!(state.translated_text("Hola", Some("fr")), None);
        assert_eq!(state.translated_text("Hola", None), None);
    }

    #[test]
    fn automatic_claim_waits_for_loading_and_runs_once() {
        let mut state = offered();
        let key = translation_key(Some("en"), "Hola");
        assert!(state.can_translate_automatically(&key, true, false, &key));
        state.loading = true;
        assert!(!state.claim_automatic(&key));
        state.loading = false;
        assert!(state.claim_automatic(&key));
        assert!(!state.can_translate_automatically(&key, true, false, &key));
    }

    #[test]
    fn manual_toggle_marks_handled_so_show_original_sticks() {
        let mut state = offered();
        let key = translation_key(Some("en"), "Hola");
        state.show_translation = true;
        assert_eq!(state.toggle(&key, true), ToggleAction::Hide);
        assert!(!state.show_translation);
        assert!(!state.can_translate_automatically(&key, true, false, &key));
        assert_eq!(state.toggle(&key, false), ToggleAction::Load);
    }

    #[test]
    fn load_cache_loading_and_stale_text() {
        let mut state = offered();
        assert_eq!(state.begin_load("Hola", Some("en")), LoadAction::Start);
        assert_eq!(
            state.begin_load("Hola", Some("en")),
            LoadAction::AlreadyLoading
        );
        state.finish_load("Hola".into(), "en".into(), "Hello".into(), "Otra");
        assert!(!state.loading && !state.show_translation);
        assert_eq!(state.begin_load("Hola", Some("en")), LoadAction::ShowCached);
        assert!(state.show_translation);
        assert_eq!(state.begin_load("Hola", Some("fr")), LoadAction::Start);
    }

    #[test]
    fn failure_reporting_and_retry() {
        let mut state = offered();
        let key = translation_key(Some("en"), "Hola");
        state.loading = true;
        assert_eq!(state.fail_load(false, true), LoadFailure::Silent);
        assert!(!state.loading);
        assert_eq!(state.fail_load(true, false), LoadFailure::Silent);
        assert_eq!(state.fail_load(false, false), LoadFailure::Toast);
        assert!(state.should_retry_automatic(true, &key, false));
        assert!(!state.should_retry_automatic(true, &key, true));
        state.dispose();
        assert!(!state.should_retry_automatic(true, &key, false));
        assert!(!state.can_translate_automatically(&key, true, false, &key));
    }
}
