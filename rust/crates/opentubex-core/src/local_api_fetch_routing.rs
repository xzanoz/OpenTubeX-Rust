//! How `localApiFetch` in `src/renderer/helpers/api/local.js` routes a
//! request per platform and shapes it for the browser-extension build.
//! The visitor-data warming trigger after a successful response is
//! already ported in `local_visitor_data`.
//!
//! Caller boundary: the fetch itself, the Capacitor native HTTP import,
//! and the `Headers`/`Request` objects stay with the caller, which
//! reports the platform flags and which header source the input carries
//! and applies the plan returned here. There is no direct JavaScript
//! unit test for this routing, so the tests follow the source branches.

/// Which fetch implementation a request goes through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchRoute {
    /// Capacitor's native HTTP, because YouTube does not allow WebView
    /// CORS access on Android.
    CapacitorNative,
    /// The plain browser fetch behind the extension, with the shaping
    /// in [`FetchPlan`].
    BrowserExtension,
    /// Electron's fetch, with the caller's `init` passed through.
    ElectronDirect,
}

/// What the caller does with the request before fetching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FetchPlan {
    pub route: FetchRoute,
    /// Firefox sends a script's `User-Agent` header, which makes every
    /// request a preflighted one, and YouTube rejects preflights
    /// outside its API, so the browser build deletes it.
    pub delete_user_agent: bool,
    /// The extension allows any origin to read YouTube's responses,
    /// which browsers only accept for requests without credentials; it
    /// also keeps the browser's YouTube cookies out. `None` leaves the
    /// caller's own credentials setting alone.
    pub credentials: Option<&'static str>,
}

/// Route one `localApiFetch` call. Capacitor wins over Electron when
/// both flags are set, as the source checks it first.
pub fn fetch_plan(is_capacitor: bool, is_electron: bool) -> FetchPlan {
    if is_capacitor {
        FetchPlan {
            route: FetchRoute::CapacitorNative,
            delete_user_agent: false,
            credentials: None,
        }
    } else if is_electron {
        FetchPlan {
            route: FetchRoute::ElectronDirect,
            delete_user_agent: false,
            credentials: None,
        }
    } else {
        FetchPlan {
            route: FetchRoute::BrowserExtension,
            delete_user_agent: true,
            credentials: Some("omit"),
        }
    }
}

/// Where the browser build's `Headers` copy starts from:
/// `init?.headers ?? (input instanceof Request ? input.headers : undefined)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadersSource {
    /// `init.headers` was neither `null` nor `undefined`.
    Init,
    /// No usable `init.headers`, so the `Request` input's headers.
    Request,
    /// Neither, so an empty `Headers`.
    Empty,
}

pub fn headers_source(init_headers_present: bool, input_is_request: bool) -> HeadersSource {
    if init_headers_present {
        HeadersSource::Init
    } else if input_is_request {
        HeadersSource::Request
    } else {
        HeadersSource::Empty
    }
}

/// The raw URL string the warming trigger reads:
/// `typeof input === 'string' ? input : (input?.href ?? input?.url)`.
/// A string input wins even when empty, and an empty `href` wins over
/// `url`, because `??` only skips `null` and `undefined`.
pub fn raw_url<'a>(
    string_input: Option<&'a str>,
    href: Option<&'a str>,
    url: Option<&'a str>,
) -> Option<&'a str> {
    match string_input {
        Some(input) => Some(input),
        None => href.or(url),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacitor_uses_native_http_even_on_electron() {
        let plan = fetch_plan(true, true);
        assert_eq!(plan.route, FetchRoute::CapacitorNative);
        assert!(!plan.delete_user_agent);
        assert_eq!(plan.credentials, None);
        assert_eq!(fetch_plan(true, false).route, FetchRoute::CapacitorNative);
    }

    #[test]
    fn electron_passes_init_through() {
        let plan = fetch_plan(false, true);
        assert_eq!(plan.route, FetchRoute::ElectronDirect);
        assert!(!plan.delete_user_agent);
        assert_eq!(plan.credentials, None);
    }

    #[test]
    fn the_browser_build_drops_the_user_agent_and_credentials() {
        let plan = fetch_plan(false, false);
        assert_eq!(plan.route, FetchRoute::BrowserExtension);
        assert!(plan.delete_user_agent);
        assert_eq!(plan.credentials, Some("omit"));
    }

    #[test]
    fn init_headers_win_over_the_request() {
        assert_eq!(headers_source(true, true), HeadersSource::Init);
        assert_eq!(headers_source(true, false), HeadersSource::Init);
    }

    #[test]
    fn nullish_init_headers_fall_back_to_the_request() {
        // `init?.headers` is nullish both without init and with
        // `headers: null`, so both land on the Request's headers.
        assert_eq!(headers_source(false, true), HeadersSource::Request);
        assert_eq!(headers_source(false, false), HeadersSource::Empty);
    }

    #[test]
    fn a_string_input_is_its_own_raw_url() {
        assert_eq!(
            raw_url(Some("https://example.com"), Some("href"), Some("url")),
            Some("https://example.com")
        );
        // An empty string is still a string input.
        assert_eq!(raw_url(Some(""), Some("href"), None), Some(""));
    }

    #[test]
    fn href_wins_over_url_unless_nullish() {
        assert_eq!(raw_url(None, Some("href"), Some("url")), Some("href"));
        // `??` does not skip an empty href.
        assert_eq!(raw_url(None, Some(""), Some("url")), Some(""));
        assert_eq!(raw_url(None, None, Some("url")), Some("url"));
        assert_eq!(raw_url(None, None, None), None);
    }
}
