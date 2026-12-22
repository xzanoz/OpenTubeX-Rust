//! Translating newline-separated lines, ported from `translateLines`
//! in `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: creating the Innertube session and calling its
//! translation service stay with the caller, as does sanitizing one
//! line (`sanitizeCommentTranslationSource`). This module owns the
//! retry rule around them and the response check. The service can
//! reject emoji and other symbols; music notes translate fine, so
//! they are only dropped after a rejection.

/// The error thrown when the service answers without a translation.
pub const NO_TRANSLATION_ERROR: &str = "YouTube did not return a translation";

/// The text to retry with after the service rejected the original:
/// each line sanitized on its own, so the line breaks survive. `None`
/// when sanitizing changed nothing, which rethrows the rejection
/// instead of repeating the same request.
pub fn sanitized_retry_text(text: &str, sanitize: impl Fn(&str) -> String) -> Option<String> {
    let sanitized = text
        .split('\n')
        .map(&sanitize)
        .collect::<Vec<_>>()
        .join("\n");
    (sanitized != text).then_some(sanitized)
}

/// The translated lines from a response: its `translated_content`
/// when that is a string, empty included, and the source's error
/// otherwise. `None` is a missing or non-string field.
pub fn translated_content(content: Option<&str>) -> Result<&str, &'static str> {
    content.ok_or(NO_TRANSLATION_ERROR)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drop_symbols(line: &str) -> String {
        line.chars()
            .filter(|c| c.is_alphanumeric() || *c == ' ')
            .collect()
    }

    #[test]
    fn a_rejected_text_retries_without_its_symbols() {
        assert_eq!(
            sanitized_retry_text("hello 🎵\nworld!", drop_symbols),
            Some("hello \nworld".to_string())
        );
    }

    #[test]
    fn an_unchanged_text_rethrows_instead_of_retrying() {
        assert_eq!(
            sanitized_retry_text("plain lines\nonly", drop_symbols),
            None
        );
        assert_eq!(sanitized_retry_text("", drop_symbols), None);
    }

    #[test]
    fn line_breaks_survive_including_a_trailing_one() {
        assert_eq!(
            sanitized_retry_text("a!\n\nb!\n", drop_symbols),
            Some("a\n\nb\n".to_string())
        );
        // A carriage return is part of its line, as `split('\n')`
        // leaves it there for the sanitizer.
        assert_eq!(
            sanitized_retry_text("a\r\nb", |line| line.replace('\r', "")),
            Some("a\nb".to_string())
        );
    }

    #[test]
    fn only_a_string_content_is_a_translation() {
        assert_eq!(translated_content(Some("hola")), Ok("hola"));
        assert_eq!(translated_content(Some("")), Ok(""));
        assert_eq!(translated_content(None), Err(NO_TRANSLATION_ERROR));
    }
}
