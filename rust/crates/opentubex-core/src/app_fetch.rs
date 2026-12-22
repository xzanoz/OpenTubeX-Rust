//! Port of `src/renderer/helpers/appFetch.js`.
//!
//! Caller boundary: performing the request stays with the caller,
//! which passes the URL and options to the selected implementation
//! and awaits its response; on the Capacitor route it also merges
//! `allow_http` into the options. The caller resolves the build-time
//! `process.env.IS_CAPACITOR` flag to the `is_capacitor` boolean. No
//! JavaScript test covers this file directly, so the tests follow
//! the branches of the source.

/// Which implementation a request goes through. Requests use the
/// native HTTP client on mobile, as sites don't send CORS headers
/// for the app's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppFetchRoute {
    /// The platform `fetch`, with the caller's options unchanged.
    PlatformFetch,
    /// `capacitorHttpFetch` from `api/capacitor-http.js`.
    /// `allow_http` is merged over the caller's options: plain
    /// `appFetch` requests only HTTPS there, while the allowing
    /// variant also requests HTTP addresses, for feeds and
    /// self-hosted RSSHub servers, which don't always use HTTPS.
    CapacitorHttp { allow_http: bool },
}

/// The route for `appFetch`: HTTPS only on Capacitor.
pub fn app_fetch_route(is_capacitor: bool) -> AppFetchRoute {
    if is_capacitor {
        AppFetchRoute::CapacitorHttp { allow_http: false }
    } else {
        AppFetchRoute::PlatformFetch
    }
}

/// The route for `appFetchAllowingHttp`: HTTP allowed on Capacitor,
/// still the platform `fetch` elsewhere.
pub fn app_fetch_allowing_http_route(is_capacitor: bool) -> AppFetchRoute {
    if is_capacitor {
        AppFetchRoute::CapacitorHttp { allow_http: true }
    } else {
        AppFetchRoute::PlatformFetch
    }
}

/// The `allowHttp` value the Capacitor route ends up with: the
/// allowing variant's `true` is spread after the caller's options,
/// so it wins over any value the caller set, while plain `appFetch`
/// passes the caller's options through untouched (`None` when the
/// caller set nothing).
pub fn capacitor_allow_http(route: AppFetchRoute, caller_allow_http: Option<bool>) -> Option<bool> {
    match route {
        AppFetchRoute::CapacitorHttp { allow_http: true } => Some(true),
        AppFetchRoute::CapacitorHttp { allow_http: false } | AppFetchRoute::PlatformFetch => {
            caller_allow_http
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacitor_requests_use_the_native_client_https_only() {
        let route = app_fetch_route(true);
        assert_eq!(route, AppFetchRoute::CapacitorHttp { allow_http: false });
        assert_eq!(capacitor_allow_http(route, None), None);
        assert_eq!(capacitor_allow_http(route, Some(false)), Some(false));
    }

    #[test]
    fn allowing_http_overrides_the_caller_option_on_capacitor() {
        let route = app_fetch_allowing_http_route(true);
        assert_eq!(route, AppFetchRoute::CapacitorHttp { allow_http: true });
        assert_eq!(capacitor_allow_http(route, None), Some(true));
        assert_eq!(capacitor_allow_http(route, Some(false)), Some(true));
    }

    #[test]
    fn other_platforms_use_the_platform_fetch_for_both() {
        assert_eq!(app_fetch_route(false), AppFetchRoute::PlatformFetch);
        assert_eq!(
            app_fetch_allowing_http_route(false),
            AppFetchRoute::PlatformFetch
        );
        assert_eq!(
            capacitor_allow_http(AppFetchRoute::PlatformFetch, Some(true)),
            Some(true)
        );
    }
}
