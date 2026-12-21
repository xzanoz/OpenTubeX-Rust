//! Port of `src/renderer/helpers/search-continuation.js`.

/// The messages youtubei.js reports an exhausted filtered search with:
/// the response has no contents, or the current feed has no continuation.
pub const EXHAUSTED_SEARCH_CONTINUATION_ERRORS: [&str; 2] = [
    "No contents found in search response",
    "There are no continuations",
];

/// Whether an error message is one of the exhausted-search reports.
/// `None` is a thrown value that is not an `Error`, which the original
/// never treats as exhausted, whatever it stringifies to.
pub fn is_exhausted_search_continuation_error(message: Option<&str>) -> bool {
    message.is_some_and(|message| EXHAUSTED_SEARCH_CONTINUATION_ERRORS.contains(&message))
}

/// Loads a search continuation, reporting an exhausted search as `None`
/// instead of an error. Any other error is returned as it came.
///
/// The original is async; the loading itself stays with the caller, so
/// this takes its outcome. `error_message` reads an error's message, or
/// `None` when the thrown value was not an `Error`.
pub fn load_search_continuation<T, E>(
    load_continuation: impl FnOnce() -> Result<T, E>,
    error_message: impl FnOnce(&E) -> Option<&str>,
) -> Result<Option<T>, E> {
    match load_continuation() {
        Ok(value) => Ok(Some(value)),
        Err(error) if is_exhausted_search_continuation_error(error_message(&error)) => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/search-continuation.test.mjs. The error type is
    // the message itself; `Some` from the reader means it was an `Error`.
    fn load(message: &'static str) -> Result<Option<()>, &'static str> {
        load_search_continuation(|| Err(message), |error| Some(error))
    }

    #[test]
    fn treats_a_search_continuation_without_contents_as_exhausted() {
        assert_eq!(load("No contents found in search response"), Ok(None));
    }

    #[test]
    fn treats_a_search_without_a_continuation_as_exhausted() {
        assert_eq!(load("There are no continuations"), Ok(None));
    }

    #[test]
    fn preserves_unexpected_search_continuation_errors() {
        assert_eq!(load("Search request failed"), Err("Search request failed"));
    }

    #[test]
    fn passes_a_loaded_continuation_through() {
        assert_eq!(
            load_search_continuation(|| Ok::<_, &str>(vec![1, 2]), |error| Some(error)),
            Ok(Some(vec![1, 2]))
        );
    }

    #[test]
    fn a_thrown_value_that_is_not_an_error_is_never_exhausted() {
        // Even one whose text matches an exhausted-search message.
        assert_eq!(
            load_search_continuation(|| Err::<(), _>("There are no continuations"), |_| None),
            Err("There are no continuations")
        );
    }
}
