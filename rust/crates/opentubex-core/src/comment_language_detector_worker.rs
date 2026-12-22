//! Port of the pure decisions in
//! `src/renderer/workers/comment-language-detector.worker.js`.
//!
//! Caller boundary: the worker's message listener and `postMessage`,
//! the `eld` detector, and the detection functions themselves (ported
//! from `comment-language-detection.js`) stay with the caller. This
//! module decides which detection a request asks for and the shape of
//! the reply, including how a thrown value becomes the error text.

/// One request message. `None` mirrors a field the sender left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request<'a> {
    pub id: u64,
    pub text: &'a str,
    pub target_language: Option<&'a str>,
    pub ignored_languages: Option<&'a [&'a str]>,
    pub readable_languages: Option<&'a [&'a str]>,
    pub detect_language: bool,
    pub likely_language: Option<&'a str>,
}

/// Which detection a request runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// `detectTextLanguage(eld, text, likelyLanguage)`.
    DetectLanguage,
    /// `detectUnreadableText(eld, text, readableLanguages)`.
    UnreadableText,
    /// `detectCommentTranslationAvailability(eld, text, targetLanguage,
    /// ignoredLanguages)`.
    TranslationAvailability,
}

/// The route for a request. Language detection wins over the readable
/// list, and a present-but-empty readable list still routes to
/// unreadable detection, because an empty array is truthy in the
/// source.
pub fn route(request: &Request<'_>) -> Route {
    if request.detect_language {
        Route::DetectLanguage
    } else if request.readable_languages.is_some() {
        Route::UnreadableText
    } else {
        Route::TranslationAvailability
    }
}

/// The reply posted back, always carrying the request's id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub id: u64,
    pub kind: ResponseKind,
}

/// The reply's payload besides the id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResponseKind {
    /// `{ id, language }` for a language-detection request.
    Language(String),
    /// `{ id, available }` for the other two routes.
    Available(bool),
    /// `{ id, error }` when detection threw.
    Error(String),
}

pub fn language_response(id: u64, language: &str) -> Response {
    Response {
        id,
        kind: ResponseKind::Language(language.to_string()),
    }
}

pub fn available_response(id: u64, available: bool) -> Response {
    Response {
        id,
        kind: ResponseKind::Available(available),
    }
}

/// A thrown value, as the source distinguishes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thrown<'a> {
    /// An `Error`: its `message` is posted.
    Error(&'a str),
    /// Anything else: the caller passes `String(error)`.
    Other(&'a str),
}

/// The error reply: `error instanceof Error ? error.message :
/// String(error)`.
pub fn error_response(id: u64, thrown: Thrown<'_>) -> Response {
    let message = match thrown {
        Thrown::Error(message) | Thrown::Other(message) => message,
    };
    Response {
        id,
        kind: ResponseKind::Error(message.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request<'a>() -> Request<'a> {
        Request {
            id: 7,
            text: "Bonjour le monde",
            target_language: Some("en"),
            ignored_languages: Some(&[]),
            readable_languages: None,
            detect_language: false,
            likely_language: None,
        }
    }

    #[test]
    fn plain_requests_check_translation_availability() {
        assert_eq!(route(&request()), Route::TranslationAvailability);
    }

    #[test]
    fn a_readable_list_routes_to_unreadable_detection() {
        let mut request = request();
        request.readable_languages = Some(&["en", "id"]);
        assert_eq!(route(&request), Route::UnreadableText);
        // An empty array is truthy in JavaScript, so it still routes here.
        request.readable_languages = Some(&[]);
        assert_eq!(route(&request), Route::UnreadableText);
    }

    #[test]
    fn language_detection_wins_over_the_readable_list() {
        let mut request = request();
        request.detect_language = true;
        request.readable_languages = Some(&["en"]);
        request.likely_language = Some("fr");
        assert_eq!(route(&request), Route::DetectLanguage);
    }

    #[test]
    fn replies_carry_the_request_id() {
        assert_eq!(
            language_response(7, "fr"),
            Response {
                id: 7,
                kind: ResponseKind::Language("fr".to_string())
            }
        );
        assert_eq!(
            available_response(8, true),
            Response {
                id: 8,
                kind: ResponseKind::Available(true)
            }
        );
        assert_eq!(
            available_response(9, false).kind,
            ResponseKind::Available(false)
        );
    }

    #[test]
    fn errors_post_the_message_or_the_stringified_value() {
        assert_eq!(
            error_response(7, Thrown::Error("eld failed")),
            Response {
                id: 7,
                kind: ResponseKind::Error("eld failed".to_string())
            }
        );
        assert_eq!(
            error_response(7, Thrown::Other("42")).kind,
            ResponseKind::Error("42".to_string())
        );
        assert_eq!(
            error_response(7, Thrown::Other("undefined")).kind,
            ResponseKind::Error("undefined".to_string())
        );
    }
}
