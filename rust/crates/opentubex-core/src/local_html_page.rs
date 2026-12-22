//! The pure parts of `getHTMLPage` in
//! `src/renderer/helpers/api/local.js`: the request headers,
//! the redirect / IP-block classification of the response,
//! and the `ytcfg`, attestation-challenge, and player-ID
//! extractions from the page. `local_watch_page_html` ported
//! the watch-page wrapper around it; this helper itself was
//! left with the caller.
//!
//! Caller boundary: fetching the page (with manual redirects,
//! as the source asks), parsing the extracted JSON, and the
//! loose-JSON parse of the attestation data stay with the
//! caller, which feeds the response's type, status, and body
//! in. No JavaScript unit test covers this helper directly,
//! so the tests follow the source, regexes included.

/// The headers `getHTMLPage` sends: the content language,
/// and on Electron the time zone as a `PREF` cookie smuggled
/// in `X-Cookie` (the main process renames it, as `Cookie`
/// is a forbidden fetch header). The source replaces only
/// the first `/` of the zone name, as `String.replace` with
/// a string pattern does.
pub fn html_page_headers(
    language: &str,
    is_electron: bool,
    time_zone: Option<&str>,
) -> Vec<(String, String)> {
    let mut headers = vec![("Accept-Language".to_string(), language.to_string())];
    if is_electron {
        if let Some(zone) = time_zone {
            headers.push((
                "X-Cookie".to_string(),
                format!("PREF=tz={}", zone.replacen('/', ".", 1)),
            ));
        }
    }
    headers
}

/// How a response reads to `getHTMLPage`: browsers hide a
/// manual redirect behind an opaque status-0 response, and
/// a redirect or a 429 is YouTube's rate-limit / IP-block
/// flow. `ok` is the fetch `Response.ok` range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HtmlPageResponse {
    pub ok: bool,
    pub redirected: bool,
    pub is_ip_block: bool,
}

/// Classify a response from its `type` and `status`.
pub fn classify_html_page_response(response_type: &str, status: u16) -> HtmlPageResponse {
    let redirected = response_type == "opaqueredirect" || (300..400).contains(&status);
    HtmlPageResponse {
        ok: (200..300).contains(&status),
        redirected,
        is_ip_block: redirected || status == 429,
    }
}

/// An error `getHTMLPage` throws, with the flags it sets on
/// it. A flag is `None` when the source does not set it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlPageError {
    pub message: String,
    pub is_ip_block: Option<bool>,
    pub is_redirect: Option<bool>,
}

/// The error for a response that is not `ok`, naming the
/// page `kind` (`watch`, `home`) the caller asked for.
pub fn html_page_http_error(kind: &str, status: u16, response: HtmlPageResponse) -> HtmlPageError {
    HtmlPageError {
        message: if response.redirected {
            format!("YouTube redirected the {kind} HTML page")
        } else {
            format!("YouTube returned HTTP {status} for the {kind} HTML page")
        },
        is_ip_block: Some(response.is_ip_block),
        is_redirect: Some(response.redirected),
    }
}

/// The error when the page carries no `ytcfg`, which
/// BotGuard needs. It keeps the IP-block flag of the
/// response the page came from.
pub fn missing_ytcfg_error(kind: &str, is_ip_block: bool) -> HtmlPageError {
    HtmlPageError {
        message: format!("Could not find ytcfg in the {kind} HTML page"),
        is_ip_block: Some(is_ip_block),
        is_redirect: None,
    }
}

/// The error when the page carries no attestation challenge.
pub fn missing_challenge_error(kind: &str) -> HtmlPageError {
    HtmlPageError {
        message: format!("Could not find challenge in the {kind} HTML page"),
        is_ip_block: None,
        is_redirect: None,
    }
}

/// The error when the attestation data does not parse; the
/// parse failure itself is the error's `cause` in the
/// source and stays with the caller.
pub fn attestation_parse_error(kind: &str) -> HtmlPageError {
    HtmlPageError {
        message: format!("Failed to parse the {kind} page initial attestation data"),
        is_ip_block: None,
        is_redirect: None,
    }
}

/// The `ytcfg` object text: `/ytcfg\.set\(({.+?})\);/s`, the
/// shortest object after `ytcfg.set(`, across line breaks.
/// The caller parses it as JSON.
pub fn extract_ytcfg(html: &str) -> Option<&str> {
    let mut search_from = 0;
    while let Some(found) = html[search_from..].find("ytcfg.set({") {
        let object_start = search_from + found + "ytcfg.set(".len();
        // `.+?` needs at least one character before the `}`.
        if let Some(rest) = html.get(object_start + 2..) {
            if let Some(end) = rest.find("});") {
                return Some(&html[object_start..object_start + 2 + end + 1]);
            }
        }
        search_from = object_start;
    }
    None
}

/// The attestation object text:
/// `/window\.ytAtN\(\s*({[\s\S]*?})\s*\)/`, the shortest
/// object the call wraps. The caller loose-parses it.
pub fn extract_attestation(html: &str) -> Option<&str> {
    let mut search_from = 0;
    while let Some(found) = html[search_from..].find("window.ytAtN(") {
        let after = search_from + found + "window.ytAtN(".len();
        let object_start = after + html[after..].len() - html[after..].trim_start().len();
        if html[object_start..].starts_with('{') {
            // The lazy object ends at the first `}` that only
            // whitespace and the closing paren follow.
            for (offset, _) in html[object_start..].match_indices('}') {
                let object_end = object_start + offset + 1;
                if html[object_end..].trim_start().starts_with(')') {
                    return Some(&html[object_start..object_end]);
                }
            }
        }
        search_from = after;
    }
    None
}

/// The player ID in a `PLAYER_JS_URL`:
/// `/player\/([^/]+)\//`.
pub fn player_id_from_url(player_js_url: Option<&str>) -> Option<&str> {
    let url = player_js_url?;
    let start = url.find("player/")? + "player/".len();
    let rest = &url[start..];
    let end = rest.find('/')?;
    (end > 0).then(|| &rest[..end])
}

/// The player ID from the page's player script tag, the
/// fallback when the config names none:
/// `/<script[^>]+src="[^">]+player\/([^/]+)\/[^"]+\/base.js"/`.
pub fn player_id_from_html(html: &str) -> Option<&str> {
    let mut search_from = 0;
    while let Some(found) = html[search_from..].find("<script") {
        let tag_start = search_from + found;
        let tag = &html[tag_start..];
        // `[^>]+src="`: the src attribute inside this tag.
        if let Some(src_at) = tag.find("src=\"") {
            if !tag[..src_at].contains('>') && src_at > "<script".len() {
                let src = &tag[src_at + "src=\"".len()..];
                if let Some(id) = script_src_player_id(src) {
                    return Some(id);
                }
            }
        }
        search_from = tag_start + "<script".len();
    }
    None
}

/// The player ID in one script `src` value, read up to its
/// closing quote: `[^">]+player/([^/]+)/[^"]+/base.js`.
fn script_src_player_id(src: &str) -> Option<&str> {
    let value = &src[..src.find('"')?];
    // `[^">]+` before `player/`: at least one character, and
    // the first `player/` that lets the rest match.
    let mut search_from = 1;
    while let Some(found) = value[search_from..].find("player/") {
        let id_start = search_from + found + "player/".len();
        let rest = &value[id_start..];
        if let Some(slash) = rest.find('/') {
            let after_id = &rest[slash + 1..];
            // `[^"]+/base.js` at the end of the value.
            if slash > 0
                && after_id
                    .strip_suffix("/base.js")
                    .is_some_and(|middle| !middle.is_empty())
            {
                return Some(&rest[..slash]);
            }
        }
        search_from = id_start;
    }
    None
}

/// The page's player ID: the config's URL first, the script
/// tag as the fallback, as the source's `??=` does.
pub fn player_id<'a>(player_js_url: Option<&'a str>, html: &'a str) -> Option<&'a str> {
    player_id_from_url(player_js_url).or_else(|| player_id_from_html(html))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_carry_the_language_and_electron_time_zone() {
        assert_eq!(
            html_page_headers("en", false, Some("Europe/London")),
            vec![("Accept-Language".to_string(), "en".to_string())]
        );
        assert_eq!(
            html_page_headers("de", true, Some("Europe/Berlin")),
            vec![
                ("Accept-Language".to_string(), "de".to_string()),
                ("X-Cookie".to_string(), "PREF=tz=Europe.Berlin".to_string()),
            ]
        );
        // Only the first slash is replaced.
        assert_eq!(
            html_page_headers("es", true, Some("America/Argentina/Buenos_Aires"))[1].1,
            "PREF=tz=America.Argentina/Buenos_Aires"
        );
        // No zone, no cookie header.
        assert_eq!(html_page_headers("en", true, None).len(), 1);
    }

    #[test]
    fn redirects_and_429_are_the_ip_block_flow() {
        assert_eq!(
            classify_html_page_response("basic", 200),
            HtmlPageResponse {
                ok: true,
                redirected: false,
                is_ip_block: false
            }
        );
        // The opaque redirect a browser reports for a manual one.
        let opaque = classify_html_page_response("opaqueredirect", 0);
        assert!(opaque.redirected && opaque.is_ip_block && !opaque.ok);
        let redirect = classify_html_page_response("basic", 302);
        assert!(redirect.redirected && redirect.is_ip_block);
        let limited = classify_html_page_response("basic", 429);
        assert!(!limited.redirected && limited.is_ip_block && !limited.ok);
        let missing = classify_html_page_response("basic", 404);
        assert!(!missing.redirected && !missing.is_ip_block);
    }

    #[test]
    fn http_errors_name_the_kind_and_carry_the_flags() {
        let redirected =
            html_page_http_error("watch", 302, classify_html_page_response("basic", 302));
        assert_eq!(redirected.message, "YouTube redirected the watch HTML page");
        assert_eq!(redirected.is_ip_block, Some(true));
        assert_eq!(redirected.is_redirect, Some(true));

        let limited = html_page_http_error("home", 429, classify_html_page_response("basic", 429));
        assert_eq!(
            limited.message,
            "YouTube returned HTTP 429 for the home HTML page"
        );
        assert_eq!(limited.is_ip_block, Some(true));
        assert_eq!(limited.is_redirect, Some(false));
    }

    #[test]
    fn extraction_errors_match_the_source() {
        assert_eq!(
            missing_ytcfg_error("watch", true),
            HtmlPageError {
                message: "Could not find ytcfg in the watch HTML page".to_string(),
                is_ip_block: Some(true),
                is_redirect: None,
            }
        );
        assert_eq!(
            missing_challenge_error("home").message,
            "Could not find challenge in the home HTML page"
        );
        assert_eq!(
            attestation_parse_error("watch").message,
            "Failed to parse the watch page initial attestation data"
        );
    }

    #[test]
    fn ytcfg_is_the_shortest_object_across_lines() {
        let html = "x ytcfg.set({\"a\":1}); ytcfg.set({\"b\":2});";
        assert_eq!(extract_ytcfg(html), Some("{\"a\":1}"));
        // The `s` flag lets the object span lines, and nested
        // braces end it at the first `});`, as the lazy regex does.
        let html = "ytcfg.set({\n\"a\":{\"b\":1}});";
        assert_eq!(extract_ytcfg(html), Some("{\n\"a\":{\"b\":1}}"));
        assert_eq!(extract_ytcfg("no config here"), None);
        assert_eq!(extract_ytcfg("ytcfg.set({});"), None);
    }

    #[test]
    fn attestation_is_the_shortest_wrapped_object() {
        let html = "window.ytAtN( {\"a\":1} );";
        assert_eq!(extract_attestation(html), Some("{\"a\":1}"));
        let html = "window.ytAtN({\"a\":{\"b\":2}})";
        assert_eq!(extract_attestation(html), Some("{\"a\":{\"b\":2}}"));
        assert_eq!(extract_attestation("window.ytAtN()"), None);
        assert_eq!(extract_attestation("nothing"), None);
    }

    #[test]
    fn player_id_comes_from_the_config_url_first() {
        assert_eq!(
            player_id_from_url(Some("/s/player/abc123/player_ias.vflset/en_US/base.js")),
            Some("abc123")
        );
        assert_eq!(player_id_from_url(Some("/s/other/base.js")), None);
        assert_eq!(player_id_from_url(None), None);
        let html = "<script src=\"https://www.youtube.com/s/player/xyz789/player_ias.vflset/en_US/base.js\"></script>";
        assert_eq!(player_id(Some("/no/player/here"), html), Some("xyz789"));
        assert_eq!(
            player_id(Some("/s/player/fromconfig/x/base.js"), html),
            Some("fromconfig")
        );
    }

    #[test]
    fn player_id_script_tag_needs_the_base_js_shape() {
        // Not a player script.
        assert_eq!(
            player_id_from_html("<script src=\"https://example.com/app.js\"></script>"),
            None
        );
        // The src of a later tag still counts.
        let html = "<script src=\"a.js\"></script><script nonce=\"n\" src=\"/s/player/p1/v/base.js\"></script>";
        assert_eq!(player_id_from_html(html), Some("p1"));
        assert_eq!(player_id_from_html("no scripts"), None);
    }
}
