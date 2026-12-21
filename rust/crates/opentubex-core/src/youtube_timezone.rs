//! The renderer timezone on YouTube HTML requests, ported from `getHTMLPage`
//! in `src/renderer/helpers/api/local.js` and the `onBeforeSendHeaders` /
//! `onHeadersReceived` hooks in `src/main/index.js`. The unit tests mirror
//! `tests/unit/youtube-timezone.test.mjs`.
//!
//! Headers are ordered name/value pairs, as the Electron header objects
//! behave: setting a name replaces its value in place, deleting removes it.
//! Only the timezone-relevant branches of the hooks are ported; the other
//! header adjustments (user agents, InnerTube, storyboards, CORS) live in
//! their own modules.

pub type Headers = Vec<(String, String)>;

fn set_header(headers: &mut Headers, name: &str, value: &str) {
    match headers.iter_mut().find(|(key, _)| key == name) {
        Some((_, existing)) => *existing = value.to_string(),
        None => headers.push((name.to_string(), value.to_string())),
    }
}

fn delete_header(headers: &mut Headers, name: &str) {
    headers.retain(|(key, _)| key != name);
}

fn get_header<'a>(headers: &'a Headers, name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// The `X-Cookie` value carrying the renderer timezone, when running in
/// Electron and a timezone is known. The `Cookie` header is forbidden by
/// the fetch spec, so the renderer sets it as `X-Cookie` and the main
/// process converts it. Only the first `/` becomes a `.`, as in the JS
/// string `replace`.
pub fn timezone_x_cookie(is_electron: bool, time_zone: Option<&str>) -> Option<String> {
    if !is_electron {
        return None;
    }
    time_zone.map(|zone| format!("PREF=tz={}", zone.replacen('/', ".", 1)))
}

/// The headers `getHTMLPage` sends for a YouTube HTML page.
pub fn html_page_headers(language: &str, is_electron: bool, time_zone: Option<&str>) -> Headers {
    let mut headers = vec![("Accept-Language".to_string(), language.to_string())];
    if let Some(x_cookie) = timezone_x_cookie(is_electron, time_zone) {
        headers.push(("X-Cookie".to_string(), x_cookie));
    }
    headers
}

/// Hostname and pathname of a URL, as `new URL(url)` reports them: the
/// hostname without any port, the pathname defaulting to `/`.
fn hostname_and_pathname(url: &str) -> Option<(&str, &str)> {
    let (_, rest) = url.split_once("://")?;
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let host = authority.rsplit('@').next().unwrap_or("");
    let hostname = host.split(':').next().unwrap_or("");
    let after_authority = &rest[authority_end..];
    let pathname = if after_authority.starts_with('/') {
        let end = after_authority
            .find(['?', '#'])
            .unwrap_or(after_authority.len());
        &after_authority[..end]
    } else {
        "/"
    };
    Some((hostname, pathname))
}

/// The watch-page / home-page branch of `onBeforeSendHeaders`: present as
/// a document navigation and apply the renderer's timezone cookie without
/// leaking `X-Cookie`. Returns whether the branch applied.
pub fn apply_watch_page_request_headers(url: &str, headers: &mut Headers) -> bool {
    let is_home_page = hostname_and_pathname(url)
        .is_some_and(|(hostname, pathname)| hostname == "www.youtube.com" && pathname == "/");
    if !url.starts_with("https://www.youtube.com/watch") && !is_home_page {
        return false;
    }
    delete_header(headers, "Referer");
    delete_header(headers, "Origin");
    set_header(headers, "Sec-Fetch-Dest", "document");
    set_header(headers, "Sec-Fetch-Mode", "navigate");
    set_header(headers, "Sec-Fetch-Site", "none");
    set_header(headers, "Sec-Fetch-User", "?1");

    if let Some(x_cookie) = get_header(headers, "X-Cookie").filter(|value| !value.is_empty()) {
        let x_cookie = x_cookie.to_string();
        let cookie = match get_header(headers, "Cookie").filter(|value| !value.is_empty()) {
            Some(cookie) => format!("{cookie};{x_cookie}"),
            None => x_cookie,
        };
        set_header(headers, "Cookie", &cookie);
        delete_header(headers, "X-Cookie");
    }
    true
}

/// The `onHeadersReceived` cleanup for YouTube HTML responses: when a real
/// session is created on the watch page, YouTube returns tracking cookies,
/// which we definitely don't want. Returns whether headers were stripped.
pub fn strip_html_response_headers(url: &str, headers: &mut Headers) -> bool {
    let is_html_page = url.starts_with("https://www.youtube.com/")
        && (url == "https://www.youtube.com/sw.js_data"
            || url == "https://www.youtube.com/iframe_api"
            || url.starts_with("https://www.youtube.com/watch?")
            || hostname_and_pathname(url).is_some_and(|(_, pathname)| pathname == "/"));
    if !is_html_page {
        return false;
    }
    for name in [
        "set-cookie",
        "content-security-policy",
        "cross-origin-opener-policy",
        "report-to",
        "reporting-endpoints",
    ] {
        delete_header(headers, name);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> Headers {
        pairs
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn applies_the_renderer_timezone_cookie_without_leaking_x_cookie() {
        for url in [
            "https://www.youtube.com/watch?v=example",
            "https://www.youtube.com/?hl=en",
        ] {
            for cookie in [None, Some("SOCS=value")] {
                let mut request_headers = headers(&[
                    ("X-Cookie", "PREF=tz=Europe.Warsaw"),
                    ("Origin", "app://bundle"),
                ]);
                if let Some(cookie) = cookie {
                    request_headers.push(("Cookie".to_string(), cookie.to_string()));
                }
                assert!(apply_watch_page_request_headers(url, &mut request_headers));
                let expected = match cookie {
                    Some(cookie) => format!("{cookie};PREF=tz=Europe.Warsaw"),
                    None => "PREF=tz=Europe.Warsaw".to_string(),
                };
                assert_eq!(
                    get_header(&request_headers, "Cookie"),
                    Some(expected.as_str()),
                    "{url}"
                );
                assert_eq!(get_header(&request_headers, "X-Cookie"), None);
                assert_eq!(
                    get_header(&request_headers, "Sec-Fetch-Mode"),
                    Some("navigate")
                );
            }
        }
    }

    #[test]
    fn removes_tracking_cookies_from_the_html_response() {
        for url in [
            "https://www.youtube.com/watch?v=example",
            "https://www.youtube.com/?hl=en",
        ] {
            let mut response_headers = headers(&[
                ("set-cookie", "tracking=value"),
                ("content-type", "text/html"),
            ]);
            assert!(strip_html_response_headers(url, &mut response_headers));
            assert_eq!(get_header(&response_headers, "set-cookie"), None, "{url}");
            assert_eq!(
                get_header(&response_headers, "content-type"),
                Some("text/html")
            );
        }
    }

    #[test]
    fn html_fetching_handles_the_renderer_timezone() {
        for time_zone in [Some("Europe/Warsaw"), None] {
            let headers = html_page_headers("en", true, time_zone);
            assert_eq!(
                get_header(&headers, "X-Cookie"),
                time_zone.map(|_| "PREF=tz=Europe.Warsaw"),
                "{time_zone:?}"
            );
        }
    }
}
