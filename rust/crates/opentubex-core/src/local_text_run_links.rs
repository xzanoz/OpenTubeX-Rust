//! The emoji and external-link branches of `parseLocalTextRuns`
//! in `src/renderer/helpers/api/local-feed-parsers.js`. The
//! rest of that parser is ported in `live_chat_message_text`,
//! which leaves exactly these two branches with its caller:
//! the emoji alt text, and resolving an unknown endpoint's
//! redirect URL and tracking parameters.
//!
//! Caller boundary: youtubei.js runs stay with the caller,
//! which reports whether a run is an emoji run, its image URLs
//! and endpoint fields, and renders the icon link
//! (`parseLocalIconLink`, ported in `local_icon_links`) around
//! the URL [`unknown_endpoint_url`] returns, falling back to
//! the URL itself. Rendering the resulting HTML stays with the
//! caller. No JavaScript unit test covers these branches
//! directly, so the tests follow the source branches.

/// The default emoji size, in pixels.
pub const DEFAULT_EMOJI_SIZE: u32 = 16;

/// The error thrown when the runs are not an array.
pub const NOT_AN_ARRAY_ERROR: &str = "not an array of text runs";

/// The tracking parameters removed from a redirect's target.
pub const TRACKING_PARAM_NAMES: [&str; 5] = [
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_term",
    "utm_content",
];

/// An emoji run, reduced to the fields the parser reads.
/// `escaped_text` is the run text after `escapeHTML`, as the
/// source computes it before branching.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmojiRun {
    pub escaped_text: String,
    pub is_custom: bool,
    pub shortcuts: Vec<String>,
    pub search_terms: Vec<String>,
    /// The emoji's image URLs; a removed channel emoji has
    /// none and is ignored.
    pub image_urls: Vec<String>,
}

/// The alt text of an emoji image: a custom emoji names
/// itself by its first shortcut, else its search terms, else
/// generically; a standard emoji keeps its (escaped) text.
pub fn emoji_alt_text(run: &EmojiRun) -> String {
    if !run.is_custom {
        return run.escaped_text.clone();
    }
    if let Some(shortcut) = run.shortcuts.first() {
        shortcut.clone()
    } else if !run.search_terms.is_empty() {
        run.search_terms.join(", ")
    } else {
        "Custom emoji".to_string()
    }
}

/// The emoji run's HTML, or `None` when it has no image. The
/// image lazy-loads with reserved width and height so it does
/// not shift the text layout; the source inserts the URL and
/// alt text unescaped.
pub fn emoji_run_html(run: &EmojiRun, emoji_size: u32) -> Option<String> {
    let url = run.image_urls.first()?;
    Some(format!(
        "<img src=\"{url}\" alt=\"{}\" width=\"{emoji_size}\" height=\"{emoji_size}\" loading=\"lazy\" style=\"vertical-align: middle\">",
        emoji_alt_text(run)
    ))
}

/// Percent-decode one query component the way `URLSearchParams`
/// does: `+` is a space, invalid escapes stay literal, and
/// invalid UTF-8 becomes replacement characters.
fn decode_component(component: &str) -> String {
    let bytes = component.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| (byte as char).to_digit(16);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push((high * 16 + low) as u8);
                        index += 3;
                    }
                    _ => {
                        decoded.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// Encode one query component as `application/x-www-form-urlencoded`,
/// the `URLSearchParams` serialization.
fn encode_component(component: &str) -> String {
    let mut encoded = String::new();
    for byte in component.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                encoded.push(byte as char);
            }
            b' ' => encoded.push('+'),
            _ => {
                encoded.push('%');
                encoded.push_str(&format!("{byte:02X}"));
            }
        }
    }
    encoded
}

/// A URL reduced to the parts the redirect check reads. The
/// caller only hands in URLs `new URL` accepts, as an invalid
/// one throws in the source; `None` from [`parse_url`] is
/// that throw.
struct ParsedUrl<'a> {
    scheme: &'a str,
    hostname: String,
    path: &'a str,
    query: Option<&'a str>,
    fragment: Option<&'a str>,
}

fn parse_url(url: &str) -> Option<ParsedUrl<'_>> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let (before_fragment, fragment) = match rest.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (rest, None),
    };
    let (authority_and_path, query) = match before_fragment.split_once('?') {
        Some((before, query)) => (before, Some(query)),
        None => (before_fragment, None),
    };
    let (authority, path) = match authority_and_path.find('/') {
        Some(index) => (&authority_and_path[..index], &authority_and_path[index..]),
        None => (authority_and_path, ""),
    };
    // Userinfo and port are not part of the hostname.
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let hostname = host_port
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if hostname.is_empty() {
        return None;
    }
    Some(ParsedUrl {
        scheme,
        hostname,
        path,
        query,
        fragment,
    })
}

/// The first value of a query parameter, decoded, as
/// `URLSearchParams.get` returns it.
fn query_param(query: Option<&str>, name: &str) -> Option<String> {
    query?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (decode_component(key) == name).then(|| decode_component(value))
    })
}

/// Remove the tracking parameters from a redirect target.
/// Without any, the target is returned verbatim, since
/// `searchParams.delete` would rewrite the query string
/// unnecessarily; with some, the URL is reserialized with the
/// remaining pairs decoded and re-encoded. `None` is the
/// throw for a target `new URL` rejects.
fn clean_redirect_target(target: &str) -> Option<String> {
    let parsed = parse_url(target)?;
    let pairs: Vec<(String, String)> = parsed
        .query
        .filter(|query| !query.is_empty())
        .map(|query| {
            query
                .split('&')
                .map(|pair| {
                    let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
                    (decode_component(key), decode_component(value))
                })
                .collect()
        })
        .unwrap_or_default();
    if !pairs
        .iter()
        .any(|(key, _)| TRACKING_PARAM_NAMES.contains(&key.as_str()))
    {
        return Some(target.to_string());
    }
    let mut result = String::new();
    result.push_str(&parsed.scheme.to_ascii_lowercase());
    result.push_str("://");
    result.push_str(&parsed.hostname);
    result.push_str(if parsed.path.is_empty() {
        "/"
    } else {
        parsed.path
    });
    let kept: Vec<&(String, String)> = pairs
        .iter()
        .filter(|(key, _)| !TRACKING_PARAM_NAMES.contains(&key.as_str()))
        .collect();
    if !kept.is_empty() {
        result.push('?');
        for (index, (key, value)) in kept.iter().enumerate() {
            if index > 0 {
                result.push('&');
            }
            result.push_str(&encode_component(key));
            result.push('=');
            result.push_str(&encode_component(value));
        }
    }
    if let Some(fragment) = parsed.fragment {
        result.push('#');
        result.push_str(fragment);
    }
    Some(result)
}

/// The URL an unknown or external endpoint run links to.
/// `dialog_confirm_url` is the confirm button's URL when the
/// endpoint's dialog is a `ConfirmDialog`, else `None`; a
/// missing or empty one falls back to the payload URL for the
/// redirect check. A YouTube `/redirect` URL unwraps to its
/// cleaned target; anything else (a special YouTube URL, say)
/// links to the payload URL itself, even when the dialog
/// named another. `None` is the throw for a URL `new URL`
/// rejects, including a redirect target that is not a URL.
pub fn unknown_endpoint_url(dialog_confirm_url: Option<&str>, payload_url: &str) -> Option<String> {
    let checked = dialog_confirm_url
        .filter(|url| !url.is_empty())
        .unwrap_or(payload_url);
    let parsed = parse_url(checked)?;
    if parsed.hostname == "www.youtube.com" && parsed.path == "/redirect" {
        if let Some(target) = query_param(parsed.query, "q") {
            return clean_redirect_target(&target);
        }
    }
    Some(payload_url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emoji() -> EmojiRun {
        EmojiRun {
            escaped_text: ":wave:".to_string(),
            is_custom: true,
            shortcuts: vec![":wave:".to_string()],
            search_terms: vec!["wave".to_string(), "hello".to_string()],
            image_urls: vec!["https://example.com/wave.png".to_string()],
        }
    }

    #[test]
    fn custom_emoji_alt_text_prefers_shortcut_then_search_terms() {
        assert_eq!(emoji_alt_text(&emoji()), ":wave:");
        let run = EmojiRun {
            shortcuts: Vec::new(),
            ..emoji()
        };
        assert_eq!(emoji_alt_text(&run), "wave, hello");
        let run = EmojiRun {
            shortcuts: Vec::new(),
            search_terms: Vec::new(),
            ..emoji()
        };
        assert_eq!(emoji_alt_text(&run), "Custom emoji");
        // An empty first shortcut is still the shortcut.
        let run = EmojiRun {
            shortcuts: vec![String::new()],
            ..emoji()
        };
        assert_eq!(emoji_alt_text(&run), "");
    }

    #[test]
    fn standard_emoji_keeps_its_escaped_text() {
        let run = EmojiRun {
            escaped_text: "&lt;3".to_string(),
            is_custom: false,
            ..emoji()
        };
        assert_eq!(emoji_alt_text(&run), "&lt;3");
    }

    #[test]
    fn emoji_html_reserves_its_box_and_skips_removed_emoji() {
        assert_eq!(
            emoji_run_html(&emoji(), DEFAULT_EMOJI_SIZE).as_deref(),
            Some(
                "<img src=\"https://example.com/wave.png\" alt=\":wave:\" width=\"16\" height=\"16\" loading=\"lazy\" style=\"vertical-align: middle\">"
            )
        );
        let run = EmojiRun {
            image_urls: Vec::new(),
            ..emoji()
        };
        assert_eq!(emoji_run_html(&run, 20), None);
    }

    #[test]
    fn a_youtube_redirect_unwraps_to_its_target() {
        assert_eq!(
            unknown_endpoint_url(
                None,
                "https://www.youtube.com/redirect?q=https%3A%2F%2Fexample.com%2Fpage"
            )
            .as_deref(),
            Some("https://example.com/page")
        );
        // Without tracking parameters the target is verbatim,
        // query spelling and all.
        assert_eq!(
            unknown_endpoint_url(
                None,
                "https://www.youtube.com/redirect?q=https%3A%2F%2Fexample.com%2Fp%3Fa%3D1%2520b"
            )
            .as_deref(),
            Some("https://example.com/p?a=1%20b")
        );
    }

    #[test]
    fn tracking_parameters_are_removed_from_the_target() {
        assert_eq!(
            unknown_endpoint_url(
                None,
                "https://www.youtube.com/redirect?q=https%3A%2F%2Fexample.com%2Fp%3Futm_source%3Dyt%26a%3D1%26utm_medium%3Ddesc%23top"
            )
            .as_deref(),
            Some("https://example.com/p?a=1#top")
        );
        // Removing the only parameter drops the query entirely,
        // and a bare host gains its slash.
        assert_eq!(
            unknown_endpoint_url(
                None,
                "https://www.youtube.com/redirect?q=https%3A%2F%2Fexample.com%3Futm_campaign%3Dx"
            )
            .as_deref(),
            Some("https://example.com/")
        );
    }

    #[test]
    fn non_redirects_link_to_the_payload_url() {
        // A special YouTube URL, not a redirect.
        assert_eq!(
            unknown_endpoint_url(None, "http://www.youtube.com/approachingnirvana").as_deref(),
            Some("http://www.youtube.com/approachingnirvana")
        );
        // A redirect path without `q`, another host, and a
        // lookalike path all stay payload URLs.
        for url in [
            "https://www.youtube.com/redirect?event=video_description",
            "https://example.com/redirect?q=https%3A%2F%2Fexample.com",
            "https://www.youtube.com/redirect/extra?q=https%3A%2F%2Fexample.com",
        ] {
            assert_eq!(unknown_endpoint_url(None, url).as_deref(), Some(url));
        }
    }

    #[test]
    fn the_dialog_url_is_checked_but_the_payload_is_linked() {
        // The confirm dialog's redirect unwraps.
        assert_eq!(
            unknown_endpoint_url(
                Some("https://www.youtube.com/redirect?q=https%3A%2F%2Fexample.com"),
                "https://www.youtube.com/redirect?payload=1"
            )
            .as_deref(),
            Some("https://example.com")
        );
        // A dialog URL that is no redirect still links the
        // payload, not the dialog URL.
        assert_eq!(
            unknown_endpoint_url(
                Some("https://example.com/dialog"),
                "https://example.com/payload"
            )
            .as_deref(),
            Some("https://example.com/payload")
        );
        // An empty dialog URL falls back to the payload check.
        assert_eq!(
            unknown_endpoint_url(
                Some(""),
                "https://www.youtube.com/redirect?q=https%3A%2F%2Fexample.com"
            )
            .as_deref(),
            Some("https://example.com")
        );
    }

    #[test]
    fn invalid_urls_throw() {
        assert_eq!(unknown_endpoint_url(None, "not a url"), None);
        assert_eq!(unknown_endpoint_url(None, "/relative/path"), None);
        // A redirect to a non-URL throws on the target.
        assert_eq!(
            unknown_endpoint_url(None, "https://www.youtube.com/redirect?q=not-a-url"),
            None
        );
    }
}
