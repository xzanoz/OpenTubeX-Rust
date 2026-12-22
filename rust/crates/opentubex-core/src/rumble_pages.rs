//! Rumble page loading decisions, ported from `src/main/rumblePages.js`.
//! Tests mirror `tests/unit/rumble-pages.test.mjs`.
//!
//! Caller boundary: Electron `net.request`, timers, response streams, and
//! the challenge `BrowserWindow` stay with the caller; it executes the
//! decisions here in order (manual redirects with session cookies, the
//! `Accept: text/html` header, aborting on failure). URL validation
//! covers the shapes the JavaScript `URL` parser accepts for an HTTPS
//! authority (cleaning, backslashes, empty userinfo, the default port,
//! percent-encoded host characters); it does not percent-encode the
//! path or resolve dot segments the way `URL` does, so the tail is
//! returned as written.

pub const MAX_PAGE_LENGTH: usize = 10_000_000;
pub const MAX_REDIRECTS: u32 = 10;
pub const TIMEOUT_MS: u64 = 15_000;
pub const ACCEPT_HEADER: &str = "text/html";
pub const CHALLENGE_WINDOW_WIDTH: u32 = 520;
pub const CHALLENGE_WINDOW_HEIGHT: u32 = 680;
pub const CHALLENGE_WINDOW_TITLE: &str = "Rumble";

/// A failure of `fetchRumblePage` or `passRumbleChallenge`, with the
/// message of the JavaScript `Error` it rejects or throws with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RumbleError {
    NotRumblePage,
    TooManyRedirects,
    TooLarge,
    TimedOut,
}

impl RumbleError {
    pub fn message(self) -> &'static str {
        match self {
            Self::NotRumblePage => "Not a Rumble page",
            Self::TooManyRedirects => "Too many redirects",
            Self::TooLarge => "Rumble page is too large",
            Self::TimedOut => "Rumble page timed out",
        }
    }
}

/// `rumblePageUrl`: only an HTTPS page on `rumble.com` or one subdomain
/// label of it, without credentials or a non-default port. `None` is a
/// non-string argument. Returns the target href, with `/` for an empty
/// path, as `URL.href` would spell the authority.
pub fn rumble_page_url(url: Option<&str>) -> Result<String, RumbleError> {
    let url = url.ok_or(RumbleError::NotRumblePage)?;
    // The URL parser strips leading/trailing C0 controls and spaces and
    // removes tabs and newlines anywhere in the input.
    let cleaned: String = url
        .trim_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let (scheme, rest) = cleaned.split_once(':').ok_or(RumbleError::NotRumblePage)?;
    if !scheme.eq_ignore_ascii_case("https") {
        return Err(RumbleError::NotRumblePage);
    }
    // Backslashes count as slashes in special-scheme URLs, and
    // `https:rumble.com` still parses with that host.
    let rest = rest.replace('\\', "/");
    let after = rest.trim_start_matches('/');
    let (authority, tail) = match after.find(['/', '?', '#']) {
        Some(index) => (&after[..index], &after[index..]),
        None => (after, ""),
    };
    if authority.is_empty() {
        return Err(RumbleError::NotRumblePage);
    }
    let host_port = match authority.rsplit_once('@') {
        Some((userinfo, host_port)) => {
            // Empty username and password (`https://@rumble.com`) pass;
            // either one present fails.
            let (username, password) = match userinfo.split_once(':') {
                Some((username, password)) => (username, password),
                None => (userinfo, ""),
            };
            if !username.is_empty() || !password.is_empty() {
                return Err(RumbleError::NotRumblePage);
            }
            host_port
        }
        None => authority,
    };
    let (host, port) = match host_port.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (host_port, None),
    };
    if let Some(port) = port {
        // An empty port and the default 443 both leave `url.port` empty.
        if !port.is_empty() {
            if !port.bytes().all(|b| b.is_ascii_digit()) {
                return Err(RumbleError::NotRumblePage);
            }
            let value: u32 = port.parse().map_err(|_| RumbleError::NotRumblePage)?;
            if value != 443 {
                return Err(RumbleError::NotRumblePage);
            }
        }
    }
    let hostname = percent_decode_host(host).ok_or(RumbleError::NotRumblePage)?;
    if !is_rumble_hostname(&hostname) {
        return Err(RumbleError::NotRumblePage);
    }
    let tail = if tail.is_empty() || tail.starts_with(['?', '#']) {
        format!("/{tail}")
    } else {
        tail.to_string()
    };
    Ok(format!("https://{hostname}{tail}"))
}

/// The hostname test of `rumblePageUrl`, on the lowercased hostname the
/// `URL` parser reports: `rumble.com` or one `[a-z0-9-]+` label before it.
pub fn is_rumble_hostname(hostname: &str) -> bool {
    if hostname == "rumble.com" {
        return true;
    }
    match hostname.strip_suffix(".rumble.com") {
        Some(label) => {
            !label.is_empty()
                && label
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        }
        None => false,
    }
}

/// Whether a navigation or redirect target may proceed; the guard the
/// challenge window and the redirect handler apply.
pub fn is_rumble_page_url(url: Option<&str>) -> bool {
    rumble_page_url(url).is_ok()
}

fn percent_decode_host(host: &str) -> Option<String> {
    let bytes = host.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = if bytes[index] == b'%' && index + 2 < bytes.len() {
            match (
                (bytes[index + 1] as char).to_digit(16),
                (bytes[index + 2] as char).to_digit(16),
            ) {
                (Some(high), Some(low)) => Some((high * 16 + low) as u8),
                _ => None,
            }
        } else {
            None
        };
        if let Some(byte) = hex {
            out.push(byte);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok().map(|s| s.to_ascii_lowercase())
}

/// JavaScript `Number(value)` for a `content-length` header value:
/// missing is `NaN`, empty is 0, and hex and `Infinity` parse.
fn js_number(value: Option<&str>) -> f64 {
    let Some(value) = value else {
        return f64::NAN;
    };
    let value = value.trim();
    if value.is_empty() {
        return 0.0;
    }
    if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        return i64::from_str_radix(hex, 16).map_or(f64::NAN, |n| n as f64);
    }
    for (prefix, radix) in [("0b", 2), ("0B", 2), ("0o", 8), ("0O", 8)] {
        if let Some(digits) = value.strip_prefix(prefix) {
            return i64::from_str_radix(digits, radix).map_or(f64::NAN, |n| n as f64);
        }
    }
    match value {
        "Infinity" | "+Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        _ => value.parse().unwrap_or(f64::NAN),
    }
}

/// The settled result of `fetchRumblePage`, without the body text the
/// caller concatenates from the chunks it was told to keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RumblePage {
    pub status: u16,
    /// Cloudflare wants a browser to pass its check first.
    pub challenge: bool,
}

/// The redirect, size, and settling decisions of one `fetchRumblePage`.
#[derive(Debug, Default)]
pub struct RumbleFetch {
    redirects: u32,
    length: usize,
    settled: bool,
}

impl RumbleFetch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_settled(&self) -> bool {
        self.settled
    }

    /// A redirect answer: follow it only to another Rumble page, at
    /// most [`MAX_REDIRECTS`] times. Returns the validated target.
    pub fn on_redirect(&mut self, url: Option<&str>) -> Result<String, RumbleError> {
        self.redirects += 1;
        if self.redirects > MAX_REDIRECTS {
            self.settled = true;
            return Err(RumbleError::TooManyRedirects);
        }
        match rumble_page_url(url) {
            Ok(target) => Ok(target),
            Err(error) => {
                self.settled = true;
                Err(error)
            }
        }
    }

    /// The declared `content-length`, checked before the body streams.
    pub fn on_content_length(&mut self, header: Option<&str>) -> Result<(), RumbleError> {
        if js_number(header) > MAX_PAGE_LENGTH as f64 {
            self.settled = true;
            return Err(RumbleError::TooLarge);
        }
        Ok(())
    }

    /// One body chunk: keep it unless the running length passes the cap.
    pub fn on_chunk(&mut self, chunk_length: usize) -> Result<(), RumbleError> {
        self.length += chunk_length;
        if self.length > MAX_PAGE_LENGTH {
            self.settled = true;
            return Err(RumbleError::TooLarge);
        }
        Ok(())
    }

    /// The timeout firing; `None` when the fetch already settled, as
    /// the JavaScript `fail` then does nothing.
    pub fn on_timeout(&mut self) -> Option<RumbleError> {
        if self.settled {
            return None;
        }
        self.settled = true;
        Some(RumbleError::TimedOut)
    }

    /// The response ending. `cf_mitigated` is the header value as a
    /// string (`None` when absent); only exactly `challenge` counts.
    pub fn on_end(&mut self, status: u16, cf_mitigated: Option<&str>) -> Option<RumblePage> {
        if self.settled {
            return None;
        }
        self.settled = true;
        Some(RumblePage {
            status,
            challenge: cf_mitigated == Some("challenge"),
        })
    }
}

/// What a `passRumbleChallenge` call does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChallengeAction {
    /// Open the challenge window on this validated URL.
    Open(String),
    /// A window is already open; wait for that one, whatever URL this
    /// call asked for.
    SharePending,
}

/// The shared pending challenge window of `passRumbleChallenge`.
#[derive(Debug, Default)]
pub struct RumbleChallenge {
    pending: bool,
}

impl RumbleChallenge {
    pub fn new() -> Self {
        Self::default()
    }

    /// The URL is validated even while a window is pending, as the
    /// JavaScript validates before checking `pendingChallenge`.
    pub fn request(&mut self, url: Option<&str>) -> Result<ChallengeAction, RumbleError> {
        let target = rumble_page_url(url)?;
        if self.pending {
            return Ok(ChallengeAction::SharePending);
        }
        self.pending = true;
        Ok(ChallengeAction::Open(target))
    }

    /// The window closed, by the page loading or by the user: the
    /// waiters settle and the next request opens a new window.
    pub fn on_closed(&mut self) {
        self.pending = false;
    }

    /// `did-navigate`: the window closes once the page itself loads;
    /// the check (403) and other errors keep it open to read.
    pub fn should_close_on_navigate(status: u16) -> bool {
        status < 400
    }

    /// The window may only show Rumble pages and can't open others.
    pub fn navigation_allowed(url: Option<&str>) -> bool {
        is_rumble_page_url(url)
    }

    pub fn window_open_action() -> &'static str {
        "deny"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_only_rumble_pages_over_https() {
        assert_eq!(
            rumble_page_url(Some("https://rumble.com/c/Example?page=2")).unwrap(),
            "https://rumble.com/c/Example?page=2"
        );
        for url in [
            "http://rumble.com/c/Example",
            "https://rumble.com.example.test/c/Example",
            "https://notrumble.com/c/Example",
            "https://user@rumble.com/c/Example",
            "https://:secret@rumble.com/c/Example",
            "https://rumble.com:8443/c/Example",
            "file:///etc/passwd",
            "not a url",
            "",
            "https://",
            "https://a.b.rumble.com/",
            "https://rumble.com./",
            "https://.rumble.com/",
            "https://under_score.rumble.com/",
            "https://rumble.com:99999/",
            "https://rumble.com:abc/",
            "https://rumble.com:+443/",
        ] {
            assert_eq!(
                rumble_page_url(Some(url)),
                Err(RumbleError::NotRumblePage),
                "{url}"
            );
        }
        // A non-string argument, as `42` in the JavaScript test.
        assert_eq!(rumble_page_url(None), Err(RumbleError::NotRumblePage));
    }

    #[test]
    fn url_parser_spellings_of_a_rumble_page_pass() {
        for (url, href) in [
            ("https://www.rumble.com/", "https://www.rumble.com/"),
            ("https://a-1.rumble.com", "https://a-1.rumble.com/"),
            ("HTTPS://RUMBLE.COM/C", "https://rumble.com/C"),
            ("https://rumble.com:443/c", "https://rumble.com/c"),
            ("https://rumble.com:0443/c", "https://rumble.com/c"),
            ("https://rumble.com:/c", "https://rumble.com/c"),
            ("https://@rumble.com/c", "https://rumble.com/c"),
            ("https:\\\\rumble.com\\c", "https://rumble.com/c"),
            ("https:rumble.com/c", "https://rumble.com/c"),
            ("  https://rumble.com/c  ", "https://rumble.com/c"),
            ("https://%72umble.com/c", "https://rumble.com/c"),
            ("https://rumble.com?q=1", "https://rumble.com/?q=1"),
            ("https://rumble.com#frag", "https://rumble.com/#frag"),
        ] {
            assert_eq!(rumble_page_url(Some(url)).unwrap(), href, "{url}");
        }
    }

    #[test]
    fn follows_redirects_only_to_rumble_pages() {
        let mut fetch = RumbleFetch::new();
        assert_eq!(
            fetch
                .on_redirect(Some("https://rumble.com/c/Example?checked"))
                .unwrap(),
            "https://rumble.com/c/Example?checked"
        );
        let mut fetch = RumbleFetch::new();
        assert_eq!(
            fetch.on_redirect(Some("http://127.0.0.1:8080/")),
            Err(RumbleError::NotRumblePage)
        );
        assert!(fetch.is_settled());

        let mut fetch = RumbleFetch::new();
        for _ in 0..MAX_REDIRECTS {
            assert!(fetch.on_redirect(Some("https://rumble.com/loop")).is_ok());
        }
        assert_eq!(
            fetch.on_redirect(Some("https://rumble.com/loop")),
            Err(RumbleError::TooManyRedirects)
        );
    }

    #[test]
    fn rejects_oversized_pages_declared_or_streamed() {
        let mut fetch = RumbleFetch::new();
        assert_eq!(
            fetch.on_content_length(Some("20000000")),
            Err(RumbleError::TooLarge)
        );
        for header in [None, Some(""), Some("abc"), Some("10000000"), Some(" 42 ")] {
            let mut fetch = RumbleFetch::new();
            assert_eq!(fetch.on_content_length(header), Ok(()), "{header:?}");
        }
        for header in ["10000001", "Infinity", "0x989681", "1e8"] {
            let mut fetch = RumbleFetch::new();
            assert_eq!(
                fetch.on_content_length(Some(header)),
                Err(RumbleError::TooLarge),
                "{header}"
            );
        }

        let mut fetch = RumbleFetch::new();
        for _ in 0..10 {
            assert_eq!(fetch.on_chunk(1_000_000), Ok(()));
        }
        assert_eq!(fetch.on_chunk(1), Err(RumbleError::TooLarge));
        assert!(fetch.is_settled());
    }

    #[test]
    fn reports_challenge_and_settles_once() {
        let mut fetch = RumbleFetch::new();
        assert_eq!(
            fetch.on_end(403, Some("challenge")),
            Some(RumblePage {
                status: 403,
                challenge: true
            })
        );
        assert_eq!(fetch.on_end(200, None), None);
        assert_eq!(fetch.on_timeout(), None);

        let mut fetch = RumbleFetch::new();
        assert_eq!(
            fetch.on_end(404, Some("Challenge")),
            Some(RumblePage {
                status: 404,
                challenge: false
            })
        );

        let mut fetch = RumbleFetch::new();
        assert_eq!(fetch.on_timeout(), Some(RumbleError::TimedOut));
        assert_eq!(fetch.on_end(200, None), None);
    }

    #[test]
    fn challenge_window_is_shared_until_it_closes() {
        let mut challenge = RumbleChallenge::new();
        assert_eq!(
            challenge.request(Some("https://example.com/")),
            Err(RumbleError::NotRumblePage)
        );
        let url = "https://rumble.com/search/video?q=example";
        assert_eq!(
            challenge.request(Some(url)),
            Ok(ChallengeAction::Open(url.to_string()))
        );
        // Requests that hit the check meanwhile wait for the same window.
        assert_eq!(
            challenge.request(Some("https://rumble.com/c/Example")),
            Ok(ChallengeAction::SharePending)
        );
        // But an invalid URL still throws while one is pending.
        assert_eq!(
            challenge.request(Some("https://example.com/")),
            Err(RumbleError::NotRumblePage)
        );
        assert_eq!(RumbleChallenge::window_open_action(), "deny");
        assert!(RumbleChallenge::navigation_allowed(Some(
            "https://rumble.com/search/video?q=example&__cf_chl_tk=1"
        )));
        assert!(!RumbleChallenge::navigation_allowed(Some(
            "https://example.com/"
        )));
        assert!(!RumbleChallenge::navigation_allowed(Some(
            "http://rumble.com/"
        )));

        // The check, and other errors, keep the window open.
        assert!(!RumbleChallenge::should_close_on_navigate(403));
        assert!(!RumbleChallenge::should_close_on_navigate(503));
        assert!(!RumbleChallenge::should_close_on_navigate(400));
        assert!(RumbleChallenge::should_close_on_navigate(399));
        assert!(RumbleChallenge::should_close_on_navigate(200));

        challenge.on_closed();
        assert_eq!(
            challenge.request(Some("https://rumble.com/")),
            Ok(ChallengeAction::Open("https://rumble.com/".to_string()))
        );
    }
}
