//! The two translation entry points of
//! `src/renderer/helpers/api/local.js` that no earlier module
//! covered: `translateCommentText` and `translateDescriptionText`.
//! The line translation they build on is `local_translate_lines`.
//!
//! Caller boundary: creating the Innertube session, the comment
//! translation service (`requestCommentTranslation`), and keeping a
//! description's layout (`translateTextKeepingLayout`) stay with the
//! caller. This module owns which of those each entry point routes
//! through and what it passes them, unchanged.

/// A `translate(source, language)` call into the translation
/// service, as both entry points hand one to their helper.
pub type Translate<'a, T> = &'a mut dyn FnMut(&str, &str) -> T;

/// Which helper an entry point routes through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TranslateRoute {
    /// A comment: `requestCommentTranslation`, whose translate
    /// callback creates a fresh Innertube session per call.
    CommentService,
    /// A description or post: `translateTextKeepingLayout`, keeping
    /// its blank lines and links, over the line translator.
    KeepingLayout,
}

pub const COMMENT_ROUTE: TranslateRoute = TranslateRoute::CommentService;
pub const DESCRIPTION_ROUTE: TranslateRoute = TranslateRoute::KeepingLayout;

/// `translateCommentText`: the text and target language pass to
/// `requestCommentTranslation` as given, with a translate callback
/// that creates a new session for every call it makes (the caller
/// models that as `translate_with_fresh_session`).
pub fn translate_comment_text<T>(
    text: &str,
    target_language: &str,
    mut request_comment_translation: impl FnMut(&str, &str, Translate<'_, T>) -> T,
    mut translate_with_fresh_session: impl FnMut(&str, &str) -> T,
) -> T {
    request_comment_translation(text, target_language, &mut translate_with_fresh_session)
}

/// `translateDescriptionText`: the text passes to
/// `translateTextKeepingLayout` as given, with a lines callback that
/// captures the target language, so the helper only ever supplies
/// the lines.
pub fn translate_description_text(
    text: &str,
    target_language: &str,
    mut translate_keeping_layout: impl FnMut(&str, &mut dyn FnMut(&str) -> String) -> String,
    mut translate_lines: impl FnMut(&str, &str) -> String,
) -> String {
    translate_keeping_layout(text, &mut |lines| translate_lines(lines, target_language))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn a_comment_passes_text_and_language_to_the_comment_service() {
        let seen = RefCell::new(Vec::new());
        let result = translate_comment_text(
            "  bonjour\n",
            "en",
            |text, language, translate| {
                seen.borrow_mut()
                    .push((text.to_string(), language.to_string()));
                translate("bonjour", language)
            },
            |source, language| format!("{source}->{language}"),
        );
        assert_eq!(result, "bonjour->en");
        assert_eq!(seen.into_inner(), [("  bonjour\n".into(), "en".into())]);
        assert_eq!(COMMENT_ROUTE, TranslateRoute::CommentService);
    }

    #[test]
    fn each_comment_translate_call_gets_a_fresh_session() {
        // The callback creates its session inside, so a helper that
        // retries calls it again rather than reusing one.
        let sessions = RefCell::new(0);
        let result = translate_comment_text(
            "hola",
            "de",
            |_, language, translate| {
                let first = translate("hola", language);
                let second = translate("hola", language);
                format!("{first}/{second}")
            },
            |source, language| {
                *sessions.borrow_mut() += 1;
                format!("{source}->{language}#{}", sessions.borrow())
            },
        );
        assert_eq!(result, "hola->de#1/hola->de#2");
    }

    #[test]
    fn a_description_keeps_its_layout_over_the_line_translator() {
        let seen = RefCell::new(Vec::new());
        let result = translate_description_text(
            "one\n\nhttps://example.com\ntwo",
            "ja",
            |text, lines| {
                seen.borrow_mut().push(text.to_string());
                lines("one\ntwo")
            },
            |lines, language| format!("{lines} [{language}]"),
        );
        assert_eq!(result, "one\ntwo [ja]");
        assert_eq!(seen.into_inner(), ["one\n\nhttps://example.com\ntwo"]);
        assert_eq!(DESCRIPTION_ROUTE, TranslateRoute::KeepingLayout);
    }

    #[test]
    fn empty_text_and_language_pass_through_unchanged() {
        let result = translate_description_text(
            "",
            "",
            |text, lines| format!("{text:?}:{}", lines("")),
            |lines, language| format!("{lines:?}/{language:?}"),
        );
        assert_eq!(result, "\"\":\"\"/\"\"");
    }
}
