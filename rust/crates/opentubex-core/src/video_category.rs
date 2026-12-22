//! Port of `src/renderer/helpers/videoCategory.js` (with the backend
//! order from `requestWithFallback`/`getApiOrder` in
//! `src/renderer/helpers/api/fallback.js` and `src/apiBackends.js`,
//! duplicated in miniature so this module stays standalone; when wired
//! into the crate it should reuse `api_fallback.rs`).
//!
//! Caller boundary: the store settings (`backendPreference`,
//! `backendFallback`), the `SUPPORTS_LOCAL_API` build flag, the abort and
//! fail-over signals, the fallback toast, and the two backend requests
//! themselves stay with the caller. The requests arrive as closures that
//! already carry the right signal; `aborted` reports the caller's signal
//! at the moment a request fails, because a cancelled request does not
//! fall back.

/// Loads the category of a video, such as "Music", with the preferred
/// backend and its fallback. Invidious and Yattee share the
/// Invidious-compatible API; builds without the local API use only that
/// one, and then there is no fallback either.
pub fn load_video_category<E>(
    backend: &str,
    fallback: bool,
    supports_local_api: bool,
    mut aborted: impl FnMut() -> bool,
    mut local: impl FnMut() -> Result<String, E>,
    mut invidious: impl FnMut() -> Result<String, E>,
) -> Result<String, E> {
    let prefer_invidious = !supports_local_api || matches!(backend, "invidious" | "yattee");
    let can_fall_back = fallback && supports_local_api;

    let first = if prefer_invidious {
        invidious()
    } else {
        local()
    };
    match first {
        Ok(category) => Ok(category),
        Err(error) => {
            if !can_fall_back || aborted() {
                return Err(error);
            }
            if prefer_invidious {
                local()
            } else {
                invidious()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn load(
        backend: &str,
        fallback: bool,
        supports_local_api: bool,
        aborted: bool,
        local: Result<&str, &str>,
        invidious: Result<&str, &str>,
    ) -> (Result<String, String>, Vec<&'static str>) {
        let calls = RefCell::new(Vec::new());
        let result = load_video_category(
            backend,
            fallback,
            supports_local_api,
            || aborted,
            || {
                calls.borrow_mut().push("local");
                local.map(str::to_string).map_err(str::to_string)
            },
            || {
                calls.borrow_mut().push("invidious");
                invidious.map(str::to_string).map_err(str::to_string)
            },
        );
        (result, calls.into_inner())
    }

    #[test]
    fn preferred_backend_answers_without_fallback() {
        let (result, calls) = load("local", true, true, false, Ok("Music"), Ok("Gaming"));
        assert_eq!(result.as_deref(), Ok("Music"));
        assert_eq!(calls, ["local"]);

        for backend in ["invidious", "yattee"] {
            let (result, calls) = load(backend, true, true, false, Ok("Music"), Ok("Gaming"));
            assert_eq!(result.as_deref(), Ok("Gaming"));
            assert_eq!(calls, ["invidious"]);
        }
    }

    #[test]
    fn failure_falls_back_to_the_other_backend() {
        let (result, calls) = load("local", true, true, false, Err("down"), Ok("Gaming"));
        assert_eq!(result.as_deref(), Ok("Gaming"));
        assert_eq!(calls, ["local", "invidious"]);

        let (result, calls) = load("invidious", true, true, false, Ok("Music"), Err("down"));
        assert_eq!(result.as_deref(), Ok("Music"));
        assert_eq!(calls, ["invidious", "local"]);
    }

    #[test]
    fn fallback_failure_is_the_reported_error() {
        let (result, calls) = load("local", true, true, false, Err("first"), Err("second"));
        assert_eq!(result, Err("second".to_string()));
        assert_eq!(calls, ["local", "invidious"]);
    }

    #[test]
    fn no_fallback_when_disabled_aborted_or_local_api_unsupported() {
        let (result, calls) = load("local", false, true, false, Err("down"), Ok("Gaming"));
        assert_eq!(result, Err("down".to_string()));
        assert_eq!(calls, ["local"]);

        let (result, calls) = load("local", true, true, true, Err("down"), Ok("Gaming"));
        assert_eq!(result, Err("down".to_string()));
        assert_eq!(calls, ["local"]);

        // Without local API support only the Invidious-compatible API
        // runs, whatever the preference, and it has no fallback.
        let (result, calls) = load("local", true, false, false, Ok("Music"), Err("down"));
        assert_eq!(result, Err("down".to_string()));
        assert_eq!(calls, ["invidious"]);
    }
}
