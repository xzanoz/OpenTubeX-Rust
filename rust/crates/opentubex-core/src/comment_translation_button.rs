//! Port of the pure decisions in
//! `src/renderer/components/CommentSection/CommentTranslationButton.vue`.
//! There is no JavaScript unit test for this component (the existing
//! comment-translations test covers the helper below), so the tests
//! follow the branches of the source instead.
//!
//! Caller boundary: Vue rendering and watching, the asynchronous
//! `shouldOfferCommentTranslation` language detection, `console.error`
//! on detection failure, and emitting the events stay with the caller.
//! The caller starts a detection with [`CommentTranslationButton::begin_detection`]
//! whenever the watched inputs change (including immediately on mount),
//! then reports the outcome for that generation.

/// Class on the wrapper shown while translation is available.
pub const WRAPPER_CLASS: &str = "commentTranslation";
/// Class on the translation button itself.
pub const BUTTON_CLASS: &str = "commentTranslationButton";
/// Translation key of the button's loading label.
pub const LOADING_LABEL_KEY: &str = "Comments.Translating comment, please wait";
/// Event emitted when the user asks to translate the comment.
pub const TRANSLATE_EVENT: &str = "translate-comment";
/// Event emitted when translation should start on its own.
pub const TRANSLATE_AUTOMATICALLY_EVENT: &str = "translate-comment-automatically";
/// Event emitted when a shown or loading translation is withdrawn.
pub const UNAVAILABLE_EVENT: &str = "translation-unavailable";

/// What the caller should emit after a detection resolves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emission {
    /// `translation-unavailable` with the comment: translation is no
    /// longer offered, so a shown or loading result is dropped too.
    TranslationUnavailable,
    /// `translate-comment-automatically` with the comment and a
    /// still-offered check (see
    /// [`CommentTranslationButton::still_offered`]) for when its turn
    /// comes.
    TranslateAutomatically,
}

/// Whether the button shows the comment as translated: it shows the
/// translation and that translation is into the target language.
pub fn is_translated(
    show_translated: bool,
    translated_language: Option<&str>,
    target_language: &str,
) -> bool {
    show_translated && translated_language == Some(target_language)
}

/// The button's detection state: the latest detection generation,
/// whether translation is currently offered, and whether the component
/// has unmounted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommentTranslationButton {
    translation_available: bool,
    detection_generation: u64,
    unmounted: bool,
}

impl CommentTranslationButton {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the button renders at all.
    pub fn translation_available(&self) -> bool {
        self.translation_available
    }

    /// A watched input changed: the button hides while the caller
    /// detects again. Returns the generation to report back with.
    pub fn begin_detection(&mut self) -> u64 {
        self.detection_generation += 1;
        self.translation_available = false;
        self.detection_generation
    }

    /// The detection for `generation` resolved. A stale generation
    /// (a newer detection has started) changes and emits nothing.
    /// `show_translated` and `loading` are the comment's and button's
    /// current state, `automatic` whether translation starts on its
    /// own when offered.
    pub fn resolve_detection(
        &mut self,
        generation: u64,
        available: bool,
        show_translated: bool,
        loading: bool,
        automatic: bool,
    ) -> Option<Emission> {
        if generation != self.detection_generation {
            return None;
        }
        self.translation_available = available;
        if !available && (show_translated || loading) {
            Some(Emission::TranslationUnavailable)
        } else if available && automatic {
            Some(Emission::TranslateAutomatically)
        } else {
            None
        }
    }

    /// The detection failed: the source only logs the error, so the
    /// offered state is whatever the latest detection left it as
    /// (hidden, unless a newer detection already resolved).
    pub fn detection_failed(&mut self) {}

    /// The still-offered check handed out with
    /// [`Emission::TranslateAutomatically`]: the translation checks
    /// again, when its turn comes, that it is still offered by the
    /// same detection and the component is still mounted.
    pub fn still_offered(&self, generation: u64) -> bool {
        !self.unmounted && generation == self.detection_generation
    }

    /// The component is about to unmount.
    pub fn on_before_unmount(&mut self) {
        self.unmounted = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translated_needs_shown_and_matching_language() {
        assert!(is_translated(true, Some("id"), "id"));
        assert!(!is_translated(true, Some("en"), "id"));
        assert!(!is_translated(true, None, "id"));
        assert!(!is_translated(false, Some("id"), "id"));
    }

    #[test]
    fn button_starts_hidden_and_hides_while_detecting() {
        let mut button = CommentTranslationButton::new();
        assert!(!button.translation_available());
        let generation = button.begin_detection();
        button.resolve_detection(generation, true, false, false, false);
        assert!(button.translation_available());
        button.begin_detection();
        assert!(!button.translation_available());
    }

    #[test]
    fn stale_generation_changes_and_emits_nothing() {
        let mut button = CommentTranslationButton::new();
        let stale = button.begin_detection();
        let current = button.begin_detection();
        assert_eq!(
            button.resolve_detection(stale, true, true, true, true),
            None
        );
        assert!(!button.translation_available());
        button.resolve_detection(current, true, false, false, false);
        assert!(button.translation_available());
        // A late stale result does not withdraw the current one.
        assert_eq!(
            button.resolve_detection(stale, false, true, true, false),
            None
        );
        assert!(button.translation_available());
    }

    #[test]
    fn unavailable_withdraws_shown_or_loading_translation() {
        let mut button = CommentTranslationButton::new();
        let generation = button.begin_detection();
        assert_eq!(
            button.resolve_detection(generation, false, true, false, false),
            Some(Emission::TranslationUnavailable)
        );
        let generation = button.begin_detection();
        assert_eq!(
            button.resolve_detection(generation, false, false, true, false),
            Some(Emission::TranslationUnavailable)
        );
        let generation = button.begin_detection();
        assert_eq!(
            button.resolve_detection(generation, false, false, false, false),
            None
        );
    }

    #[test]
    fn available_and_automatic_starts_translation() {
        let mut button = CommentTranslationButton::new();
        let generation = button.begin_detection();
        assert_eq!(
            button.resolve_detection(generation, true, false, false, true),
            Some(Emission::TranslateAutomatically)
        );
        // Withdrawal wins over automatic when unavailable, and a
        // manual button emits nothing on its own.
        let generation = button.begin_detection();
        assert_eq!(
            button.resolve_detection(generation, true, false, false, false),
            None
        );
    }

    #[test]
    fn still_offered_until_newer_detection_or_unmount() {
        let mut button = CommentTranslationButton::new();
        let generation = button.begin_detection();
        assert!(button.still_offered(generation));
        button.begin_detection();
        assert!(!button.still_offered(generation));
        let generation = button.begin_detection();
        button.on_before_unmount();
        assert!(!button.still_offered(generation));
    }

    #[test]
    fn failed_detection_leaves_the_offered_state() {
        let mut button = CommentTranslationButton::new();
        let generation = button.begin_detection();
        button.detection_failed();
        assert!(!button.translation_available());
        button.resolve_detection(generation, true, false, false, false);
        button.detection_failed();
        assert!(button.translation_available());
    }
}
