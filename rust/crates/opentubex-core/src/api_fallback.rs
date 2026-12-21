//! Port of `src/renderer/helpers/api/fallback.js` (tested by
//! `tests/unit/api-fallback.test.mjs`).
//!
//! The caller owns the actual requests, the abort/fail-over signals, the
//! fallback toast, and the `SUPPORTS_LOCAL_API` build flag: requests are
//! closures that receive which signal to use ([`SignalKind`]), warnings go
//! through a closure, and the build flag is passed in as a boolean. The API
//! ordering duplicates the tiny `getApiOrder`/`usesInvidiousApi` logic of
//! `src/apiBackends.js` (already ported as `api_backends.rs`) so this module
//! stays standalone; when wired into the crate it should reuse that module.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Api {
    Local,
    Invidious,
}

/// Which abort signal a request should be sent with. `FailOver` is the
/// signal from `createFailOverSignal`: it fails a request to an unreachable
/// preferred server at once, instead of waiting for it, so the other API
/// can answer. `Caller` is the caller's own signal, unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalKind {
    Caller,
    FailOver,
}

/// Invidious and Yattee servers share the Invidious-compatible API.
pub fn uses_invidious_api(backend: &str) -> bool {
    backend == "invidious" || backend == "yattee"
}

/// The APIs to request data from, in order: the preferred one and, if the
/// user allows falling back, the other one. Builds without the local API
/// use only the Invidious-compatible API.
pub fn get_api_order(backend: &str, fallback: bool, supports_local_api: bool) -> Vec<Api> {
    if !supports_local_api {
        return vec![Api::Invidious];
    }
    let order = if uses_invidious_api(backend) {
        [Api::Invidious, Api::Local]
    } else {
        [Api::Local, Api::Invidious]
    };
    if fallback {
        order.to_vec()
    } else {
        order[..1].to_vec()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FallbackOptions<'a> {
    /// The backendPreference setting.
    pub backend: &'a str,
    /// The backendFallback setting.
    pub fallback: bool,
    /// The `SUPPORTS_LOCAL_API` build flag.
    pub supports_local_api: bool,
    /// Whether the caller's signal has aborted; a cancelled request does
    /// not fall back.
    pub aborted: bool,
}

/// Requests data from the preferred API and, if the user allows it, retries
/// a failed request once on the other one. Before falling back from an
/// Invidious instance or Yattee server to the local API, which contacts
/// YouTube directly, `warn` is called with the backend setting so the
/// caller can warn on all tabs.
///
/// `can_fall_back` returning false keeps errors the other API would repeat
/// from falling back. `release` runs when the fail-over signal attempt is
/// over (the JS `finally { attempt.release() }`); it is not called when
/// there is no alternative API.
pub fn request_with_fallback<T, E>(
    mut request: impl FnMut(Api, SignalKind) -> Result<T, E>,
    options: FallbackOptions<'_>,
    mut can_fall_back: impl FnMut(&E) -> bool,
    mut warn: impl FnMut(&str),
    mut release: impl FnMut(),
) -> Result<(Api, T), E> {
    let order = get_api_order(
        options.backend,
        options.fallback,
        options.supports_local_api,
    );
    let preferred = order[0];
    let Some(&alternative) = order.get(1) else {
        return request(preferred, SignalKind::Caller).map(|result| (preferred, result));
    };
    let outcome = match request(preferred, SignalKind::FailOver) {
        Ok(result) => Ok((preferred, result)),
        Err(error) => {
            if options.aborted || !can_fall_back(&error) {
                Err(error)
            } else {
                if alternative == Api::Local {
                    warn(options.backend);
                }
                request(alternative, SignalKind::Caller).map(|result| (alternative, result))
            }
        }
    };
    release();
    outcome
}

/// The signal for a request to the preferred API by code that retries on
/// the other API itself when it fails, like [`request_with_fallback`]. With
/// a fallback, requests sent with it fail at once when only their server
/// is unreachable; otherwise it is the caller's signal.
pub fn preferred_api_signal(options: FallbackOptions<'_>) -> SignalKind {
    if get_api_order(
        options.backend,
        options.fallback,
        options.supports_local_api,
    )
    .len()
        < 2
    {
        SignalKind::Caller
    } else {
        SignalKind::FailOver
    }
}

/// The signal for a request to the Invidious-compatible API by code that
/// falls back to the local API when it fails. When that API is the
/// fallback, it is the caller's signal.
pub fn invidious_fallback_signal(options: FallbackOptions<'_>) -> SignalKind {
    if uses_invidious_api(options.backend) {
        preferred_api_signal(options)
    } else {
        SignalKind::Caller
    }
}

/// The signal for a request to the local API by code that falls back to the
/// Invidious-compatible API when it fails. When the local API is the
/// fallback, it is the caller's signal.
pub fn local_fallback_signal(options: FallbackOptions<'_>) -> SignalKind {
    if uses_invidious_api(options.backend) {
        SignalKind::Caller
    } else {
        preferred_api_signal(options)
    }
}

/// Sends the first request of a client session of the local API, for code
/// that falls back to the Invidious-compatible API when it fails. The
/// session's later requests, such as the next pages, have no fallback, so
/// they wait for their server again, but they keep the caller's signal.
///
/// `stop_failing_over` runs after the request (the JS
/// `finally { attempt.stopFailingOver() }`), also when it fails; it is not
/// called when the local API is not the preferred API with a fallback.
pub fn request_local_with_fallback<T, E>(
    options: FallbackOptions<'_>,
    mut request: impl FnMut(SignalKind) -> Result<T, E>,
    mut stop_failing_over: impl FnMut(),
) -> Result<T, E> {
    let order = get_api_order(
        options.backend,
        options.fallback,
        options.supports_local_api,
    );
    if order[0] != Api::Local || order.len() < 2 {
        return request(SignalKind::Caller);
    }
    let outcome = request(SignalKind::FailOver);
    stop_failing_over();
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn options(backend: &str, fallback: bool) -> FallbackOptions<'_> {
        FallbackOptions {
            backend,
            fallback,
            supports_local_api: true,
            aborted: false,
        }
    }

    /// Mirrors the JS test harness: each API either fails or answers, and
    /// every request and warning is recorded in order.
    struct Harness {
        events: Rc<RefCell<Vec<String>>>,
        local_failure: Option<&'static str>,
        invidious_failure: Option<&'static str>,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                events: Rc::new(RefCell::new(Vec::new())),
                local_failure: None,
                invidious_failure: None,
            }
        }

        fn run(&self, options: FallbackOptions<'_>) -> Result<(Api, &'static str), &'static str> {
            self.run_with(options, |_| true)
        }

        fn run_with(
            &self,
            options: FallbackOptions<'_>,
            can_fall_back: impl FnMut(&&'static str) -> bool,
        ) -> Result<(Api, &'static str), &'static str> {
            let events = Rc::clone(&self.events);
            let warn_events = Rc::clone(&self.events);
            let (local_failure, invidious_failure) = (self.local_failure, self.invidious_failure);
            request_with_fallback(
                move |api, _signal| {
                    let (name, failure, result) = match api {
                        Api::Local => ("local", local_failure, "local result"),
                        Api::Invidious => ("invidious", invidious_failure, "invidious result"),
                    };
                    events.borrow_mut().push(name.to_string());
                    match failure {
                        Some(error) => Err(error),
                        None => Ok(result),
                    }
                },
                options,
                can_fall_back,
                move |backend| warn_events.borrow_mut().push(format!("{backend} warning")),
                || {},
            )
        }

        fn events(&self) -> Vec<String> {
            self.events.borrow().clone()
        }
    }

    #[test]
    fn orders_the_apis_by_preference_fallback_setting_and_build_support() {
        assert_eq!(
            get_api_order("local", true, true),
            [Api::Local, Api::Invidious]
        );
        assert_eq!(get_api_order("local", false, true), [Api::Local]);
        assert_eq!(
            get_api_order("invidious", true, true),
            [Api::Invidious, Api::Local]
        );
        assert_eq!(
            get_api_order("yattee", true, true),
            [Api::Invidious, Api::Local]
        );
        assert_eq!(get_api_order("yattee", false, true), [Api::Invidious]);
        for backend in ["local", "invidious", "yattee"] {
            assert_eq!(get_api_order(backend, true, false), [Api::Invidious]);
        }
    }

    #[test]
    fn a_successful_request_neither_falls_back_nor_warns() {
        let harness = Harness::new();
        assert_eq!(
            harness.run(options("invidious", true)),
            Ok((Api::Invidious, "invidious result"))
        );
        assert_eq!(harness.events(), ["invidious"]);
    }

    #[test]
    fn warns_before_each_fallback_that_contacts_youtube_directly() {
        let mut harness = Harness::new();
        harness.invidious_failure = Some("Invidious failed");
        for _ in 0..2 {
            assert_eq!(
                harness.run(options("invidious", true)),
                Ok((Api::Local, "local result"))
            );
        }
        assert_eq!(
            harness.events(),
            [
                "invidious",
                "invidious warning",
                "local",
                "invidious",
                "invidious warning",
                "local"
            ]
        );
    }

    #[test]
    fn a_fallback_to_invidious_does_not_show_a_direct_connection_warning() {
        let mut harness = Harness::new();
        harness.local_failure = Some("Local failed");
        assert_eq!(
            harness.run(options("local", true)).map(|(api, _)| api),
            Ok(Api::Invidious)
        );
        assert_eq!(harness.events(), ["local", "invidious"]);
    }

    #[test]
    fn does_not_fall_back_when_the_setting_is_off() {
        let mut harness = Harness::new();
        harness.invidious_failure = Some("Invidious failed");
        assert_eq!(
            harness.run(options("invidious", false)),
            Err("Invidious failed")
        );
        assert_eq!(harness.events(), ["invidious"]);
    }

    #[test]
    fn does_not_fall_back_when_the_error_would_repeat() {
        let mut harness = Harness::new();
        harness.invidious_failure = Some("Invidious failed");
        assert_eq!(
            harness.run_with(options("invidious", true), |_| false),
            Err("Invidious failed")
        );
        assert_eq!(harness.events(), ["invidious"]);
    }

    #[test]
    fn does_not_fall_back_when_the_request_was_cancelled() {
        let mut harness = Harness::new();
        harness.invidious_failure = Some("Invidious failed");
        let mut cancelled = options("invidious", true);
        cancelled.aborted = true;
        assert_eq!(harness.run(cancelled), Err("Invidious failed"));
        assert_eq!(harness.events(), ["invidious"]);
    }

    #[test]
    fn builds_without_the_local_api_only_use_invidious() {
        let mut harness = Harness::new();
        let mut no_local = options("local", true);
        no_local.supports_local_api = false;
        assert_eq!(
            harness.run(no_local).map(|(api, _)| api),
            Ok(Api::Invidious)
        );
        harness.invidious_failure = Some("Invidious failed");
        assert_eq!(harness.run(no_local), Err("Invidious failed"));
        assert_eq!(harness.events(), ["invidious", "invidious"]);
    }

    #[test]
    fn preferred_attempt_uses_the_fail_over_signal_and_releases_it() {
        let mut signals = Vec::new();
        let mut releases = 0;
        let result = request_with_fallback(
            |api, signal| {
                signals.push((api, signal));
                if api == Api::Invidious {
                    Err("Invidious failed")
                } else {
                    Ok("local result")
                }
            },
            options("yattee", true),
            |_| true,
            |_| {},
            || releases += 1,
        );
        assert_eq!(result, Ok((Api::Local, "local result")));
        assert_eq!(
            signals,
            [
                (Api::Invidious, SignalKind::FailOver),
                (Api::Local, SignalKind::Caller)
            ]
        );
        assert_eq!(releases, 1);
    }

    #[test]
    fn signal_helpers_follow_the_preferred_api() {
        assert_eq!(
            preferred_api_signal(options("local", true)),
            SignalKind::FailOver
        );
        assert_eq!(
            preferred_api_signal(options("local", false)),
            SignalKind::Caller
        );
        assert_eq!(
            invidious_fallback_signal(options("yattee", true)),
            SignalKind::FailOver
        );
        assert_eq!(
            invidious_fallback_signal(options("local", true)),
            SignalKind::Caller
        );
        assert_eq!(
            local_fallback_signal(options("local", true)),
            SignalKind::FailOver
        );
        assert_eq!(
            local_fallback_signal(options("invidious", true)),
            SignalKind::Caller
        );
    }

    #[test]
    fn local_session_request_stops_failing_over_even_on_failure() {
        let mut stopped = 0;
        let result: Result<(), &'static str> = request_local_with_fallback(
            options("local", true),
            |signal| {
                assert_eq!(signal, SignalKind::FailOver);
                Err("Local failed")
            },
            || stopped += 1,
        );
        assert_eq!(result, Err("Local failed"));
        assert_eq!(stopped, 1);

        // No fallback: the caller's signal, and nothing to stop.
        let result: Result<&str, &str> = request_local_with_fallback(
            options("invidious", true),
            |signal| {
                assert_eq!(signal, SignalKind::Caller);
                Ok("done")
            },
            || stopped += 1,
        );
        assert_eq!(result, Ok("done"));
        assert_eq!(stopped, 1);
    }
}
