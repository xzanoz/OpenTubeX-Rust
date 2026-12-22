//! Port of `src/renderer/helpers/api/playlist-snapshot.js`:
//! `getPlaylistSnapshot(id, { backend, fallback, signal,
//! onProgress })`, which loads a complete playlist snapshot from
//! the preferred API and, when allowed, restarts from page one on
//! the other API instead of mixing snapshots. The snapshot loaders
//! themselves are [`crate::playlist_snapshot`]; this module is the
//! backend routing around them.
//!
//! Caller boundary: the local (youtubei.js) and Invidious requests,
//! continuation handling, video parsing, total-count extraction
//! from `playlist.info.total_items`, progress reporting, the abort
//! signal, and deciding the API order from the backend preference
//! stay with the caller. The caller passes the order as
//! `preferred` plus an optional `alternative`, mirroring
//! `requestWithFallback`. A snapshot must fail on an empty or
//! invalid continuation rather than silently accepting the partial
//! result the browsing view uses; that strictness lives in the
//! caller's local loader closure, which this routing never
//! weakens. No JavaScript unit test covers this helper, so tests
//! follow its code.

/// The two APIs a snapshot can come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Api {
    Local,
    Invidious,
}

/// Why a snapshot load failed: the preferred API's error when no
/// fallback is available or the request was aborted, otherwise the
/// alternative API's error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotFailure<E> {
    pub api: Api,
    pub error: E,
}

/// Load a snapshot through the preferred API, falling back once to
/// the alternative on failure. The alternative loader is invoked
/// fresh, so it restarts from page one without mixing snapshots.
/// An aborted request does not fall back: when `is_aborted` holds
/// after the preferred failure, that failure is returned as-is.
/// Only the result is returned, as the source discards which API
/// answered.
pub fn get_playlist_snapshot<T, E>(
    preferred: Api,
    alternative: Option<Api>,
    is_aborted: impl Fn() -> bool,
    mut load_local: impl FnMut() -> Result<T, E>,
    mut load_invidious: impl FnMut() -> Result<T, E>,
) -> Result<T, SnapshotFailure<E>> {
    let mut load = |api: Api| match api {
        Api::Local => load_local(),
        Api::Invidious => load_invidious(),
    };
    match load(preferred) {
        Ok(result) => Ok(result),
        Err(error) => match alternative {
            Some(other) if !is_aborted() => {
                load(other).map_err(|error| SnapshotFailure { api: other, error })
            }
            _ => Err(SnapshotFailure {
                api: preferred,
                error,
            }),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn preferred_success_never_touches_alternative() {
        let invidious_calls = Cell::new(0);
        let result = get_playlist_snapshot(
            Api::Local,
            Some(Api::Invidious),
            || false,
            || Ok::<_, &str>("local"),
            || {
                invidious_calls.set(invidious_calls.get() + 1);
                Ok("invidious")
            },
        );
        assert_eq!(result, Ok("local"));
        assert_eq!(invidious_calls.get(), 0);
    }

    #[test]
    fn failure_restarts_on_the_other_api() {
        let result = get_playlist_snapshot(
            Api::Local,
            Some(Api::Invidious),
            || false,
            || Err::<&str, _>("local down"),
            || Ok("invidious"),
        );
        assert_eq!(result, Ok("invidious"));

        let result = get_playlist_snapshot(
            Api::Invidious,
            Some(Api::Local),
            || false,
            || Ok::<_, &str>("local"),
            || Err("invidious down"),
        );
        assert_eq!(result, Ok("local"));
    }

    #[test]
    fn no_alternative_returns_preferred_error() {
        let result = get_playlist_snapshot(
            Api::Local,
            None,
            || false,
            || Err::<&str, _>("local down"),
            || Ok("invidious"),
        );
        assert_eq!(
            result,
            Err(SnapshotFailure {
                api: Api::Local,
                error: "local down"
            })
        );
    }

    #[test]
    fn aborted_request_does_not_fall_back() {
        let invidious_calls = Cell::new(0);
        let result = get_playlist_snapshot(
            Api::Local,
            Some(Api::Invidious),
            || true,
            || Err::<&str, _>("aborted"),
            || {
                invidious_calls.set(invidious_calls.get() + 1);
                Ok("invidious")
            },
        );
        assert_eq!(
            result,
            Err(SnapshotFailure {
                api: Api::Local,
                error: "aborted"
            })
        );
        assert_eq!(invidious_calls.get(), 0);
    }

    #[test]
    fn alternative_failure_is_the_reported_one() {
        let result = get_playlist_snapshot(
            Api::Invidious,
            Some(Api::Local),
            || false,
            || Err::<&str, _>("local down"),
            || Err("invidious down"),
        );
        assert_eq!(
            result,
            Err(SnapshotFailure {
                api: Api::Local,
                error: "local down"
            })
        );
    }
}
