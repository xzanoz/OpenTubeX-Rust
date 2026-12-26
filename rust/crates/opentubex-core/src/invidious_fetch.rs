//! Invidious fetch routing, ported from `invidiousFetch`, `getProxyUrl`
//! and `getServerAuthorization` in
//! `src/renderer/helpers/api/invidious.js`.
//!
//! The caller owns the transport: it runs the native HTTP client or the
//! WebView fetch this plan names, waits for Android LAN consent when told
//! to, and carries the caller's cancellation signal through unchanged.

/// The credentials of the two servers a request can belong to, read in
/// the same tick as the URL, so a backend switch cannot send them to
/// another server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerCredentials {
    pub api_server_url: String,
    pub api_server_authorization: Option<String>,
    pub invidious_instance_url: String,
    pub invidious_instance_authorization: Option<String>,
}

fn is_on(url: &str, base: &str) -> bool {
    // Only web servers carry these credentials; an opaque
    // scheme's origin compares equal to every other opaque
    // origin.
    let Some((scheme, _)) = base.split_once(':') else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    // A server that decodes `%2f`/`%5c` in the path could be
    // walked out of the instance with them, and one that decodes
    // twice turns `%252e%252e` into a dot segment after the URL
    // parser has seen only an ordinary segment; real API paths
    // never carry them (continuation tokens ride in the query,
    // which is not checked). Collapsing `%25` layer by layer
    // catches every encoding depth.
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let mut path = path.to_ascii_lowercase();
    if path.contains("%2f") || path.contains("%5c") {
        return false;
    }
    while path.contains("%25") {
        if path.contains("%252e") || path.contains("%252f") || path.contains("%255c") {
            return false;
        }
        path = path.replace("%25", "%");
    }
    // Origin and dot-segment aware, unlike a string prefix: a
    // request for `.../base/../other` does not belong to a
    // server under `.../base`.
    crate::invidious_authorization::is_invidious_instance_url(url, base)
}

/// The credentials of the server that `url` belongs to: only that
/// server's, never another's. A base path must end at a path boundary,
/// so `…/based` does not belong to a server served under `…/base`.
pub fn server_authorization(url: &str, servers: &ServerCredentials) -> Option<String> {
    if is_on(url, &servers.api_server_url) {
        return servers.api_server_authorization.clone();
    }
    if is_on(url, &servers.invidious_instance_url) {
        return servers.invidious_instance_authorization.clone();
    }
    None
}

/// How one Invidious request is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchPlan {
    /// The native HTTP client, allowing plain HTTP, instead of the
    /// WebView: Yattee servers reject CORS preflights without
    /// credentials, and WebKit's fetch can fail before it sends an
    /// Invidious request. The native client checks LAN access per
    /// redirect itself.
    Native {
        allow_http: bool,
        authorization: Option<String>,
    },
    /// The WebView fetch. Android first waits for LAN consent; an
    /// authenticated request bypasses the browser cache, because
    /// Electron's response-header hook runs too late to control it.
    Web {
        wait_for_lan_consent: bool,
        cache_no_store: bool,
        authorization: Option<String>,
    },
}

/// The build flags `invidiousFetch` reads from the environment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FetchEnvironment {
    pub is_capacitor: bool,
    pub is_android: bool,
    pub is_ios: bool,
    pub is_yattee_backend: bool,
}

/// Plans one request. The URL and its credentials are captured together
/// here, before any consent wait, so a switch during the wait cannot
/// pair the kept URL with another server's credentials.
pub fn plan_invidious_fetch(
    url: &str,
    environment: FetchEnvironment,
    servers: &ServerCredentials,
) -> FetchPlan {
    let authorization = server_authorization(url, servers);
    if environment.is_ios || (environment.is_capacitor && environment.is_yattee_backend) {
        return FetchPlan::Native {
            allow_http: true,
            authorization,
        };
    }
    FetchPlan::Web {
        wait_for_lan_consent: environment.is_android,
        cache_no_store: authorization.is_some(),
        authorization,
    }
}

/// What Android does before its WebView request: a cancelled request
/// rejects at once, before shared consent settles, and a denied consent
/// means the LAN instance is never fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanConsent {
    /// Consent is still pending; do not fetch yet.
    Wait,
    /// Consent granted; fetch now.
    Fetch,
    /// Consent denied; never fetch, report the denial.
    Denied,
    /// The caller cancelled while waiting; reject as aborted.
    Aborted,
}

pub fn lan_consent_outcome(aborted: bool, consent: Option<bool>) -> LanConsent {
    if aborted {
        return LanConsent::Aborted;
    }
    match consent {
        None => LanConsent::Wait,
        Some(true) => LanConsent::Fetch,
        Some(false) => LanConsent::Denied,
    }
}

/// `getProxyUrl`: a stream URL rewritten through the current instance,
/// keeping the path of an instance served under one. A URL that already
/// goes through the instance is returned unchanged.
pub fn get_proxy_url(uri: &str, current_instance: &str) -> String {
    let Some(origin_end) = uri.find("://").map(|index| {
        uri[index + 3..]
            .find(['/', '?', '#'])
            .map_or(uri.len(), |offset| index + 3 + offset)
    }) else {
        return uri.to_string();
    };
    let origin = &uri[..origin_end];
    let rest = &uri[origin_end..];
    let pathname = rest.split(['?', '#']).next().unwrap_or("");
    // Instances can be served under a path, so the origin alone does not
    // show whether the URL already goes through the instance.
    if origin == current_instance
        || format!("{origin}{pathname}").starts_with(&format!("{current_instance}/"))
    {
        return uri.to_string();
    }
    let mut proxied = format!("{current_instance}{rest}");
    let query = rest.split('#').next().unwrap_or("");
    if !query
        .split(['?', '&'])
        .any(|part| part.starts_with("host="))
    {
        // Invidious requires the host parameter to be filled with the
        // origin of the stream. `URL.origin` in the JS drops
        // userinfo; the string origin here keeps it, and it must
        // not ride into the `host` parameter sent to (and logged
        // by) the instance.
        let host = origin.strip_prefix("https://").unwrap_or(origin);
        let host = host.rsplit('@').next().unwrap_or(host);
        let separator = if query.contains('?') { '&' } else { '?' };
        let (before_fragment, fragment) = match proxied.split_once('#') {
            Some((before, fragment)) => (before.to_string(), format!("#{fragment}")),
            None => (proxied.clone(), String::new()),
        };
        proxied = format!(
            "{before_fragment}{separator}host={}{fragment}",
            percent_encode(host)
        );
    }
    proxied
}

/// `URLSearchParams` encoding for the host value.
fn percent_encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_do_not_escape_the_instance_path() {
        let servers = ServerCredentials {
            api_server_url: "https://example.test/invidious".to_string(),
            api_server_authorization: Some("Basic secret".to_string()),
            ..Default::default()
        };
        assert_eq!(
            server_authorization("https://example.test/invidious/api/v1/stats", &servers),
            Some("Basic secret".to_string())
        );
        for url in [
            "https://example.test/invidious/../admin",
            "https://example.test/invidious/%2e%2e/admin",
            "https://example.test/invidious\\..\\admin",
            "https://example.test/invidious%2f..%2fadmin",
            "https://example.test/invidious%5c..%5cadmin",
            "https://example.test/invidious/%252e%252e/admin",
            "https://example.test/invidious/%252f..%252fadmin",
            "https://example.test/invidious/%255c..%255cadmin",
            "https://example.test/invidious/.%252e/admin",
            "https://example.test/invidious/%25252e%25252e/admin",
        ] {
            assert_eq!(server_authorization(url, &servers), None, "{url}");
        }
        let opaque = ServerCredentials {
            api_server_url: "foo:/base".to_string(),
            api_server_authorization: Some("Basic secret".to_string()),
            ..Default::default()
        };
        assert_eq!(server_authorization("bar:/base/api", &opaque), None);
        // Double-encoded bytes in the query are continuation
        // tokens, not path escapes.
        assert_eq!(
            server_authorization(
                "https://example.test/invidious/api/v1/search?q=%252e%252e",
                &servers
            ),
            Some("Basic secret".to_string())
        );
    }

    fn servers() -> ServerCredentials {
        ServerCredentials {
            api_server_url: "http://192.168.1.2:8085".to_string(),
            api_server_authorization: Some("Basic secret".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn mobile_yattee_and_ios_requests_use_native_http_instead_of_the_webview() {
        for (environment, yattee) in [
            (
                FetchEnvironment {
                    is_capacitor: true,
                    is_android: true,
                    ..Default::default()
                },
                true,
            ),
            (
                FetchEnvironment {
                    is_capacitor: true,
                    is_ios: true,
                    ..Default::default()
                },
                true,
            ),
            (
                FetchEnvironment {
                    is_capacitor: true,
                    is_ios: true,
                    ..Default::default()
                },
                false,
            ),
        ] {
            let plan = plan_invidious_fetch(
                "http://192.168.1.2:8085/api/v1/videos/id",
                FetchEnvironment {
                    is_yattee_backend: yattee,
                    ..environment
                },
                &servers(),
            );
            assert_eq!(
                plan,
                FetchPlan::Native {
                    allow_http: true,
                    authorization: Some("Basic secret".to_string()),
                }
            );
        }
    }

    #[test]
    fn authenticated_requests_bypass_the_browser_cache() {
        for authorization in [Some("test-account".to_string()), None] {
            let servers = ServerCredentials {
                api_server_url: "https://instance.example".to_string(),
                api_server_authorization: authorization.clone(),
                ..Default::default()
            };
            let plan = plan_invidious_fetch(
                "https://instance.example/api/v1/account",
                FetchEnvironment::default(),
                &servers,
            );
            assert_eq!(
                plan,
                FetchPlan::Web {
                    wait_for_lan_consent: false,
                    cache_no_store: authorization.is_some(),
                    authorization,
                }
            );
        }
    }

    #[test]
    fn requests_send_only_the_credentials_of_the_server_they_go_to() {
        // After a switch to Yattee, a request built for the Invidious
        // instance keeps its own credentials.
        let servers = ServerCredentials {
            api_server_url: "https://yattee.example/base".to_string(),
            api_server_authorization: Some("Basic yattee".to_string()),
            invidious_instance_url: "https://invidious.example".to_string(),
            invidious_instance_authorization: Some("Basic invidious".to_string()),
        };
        let sent: Vec<(&str, Option<String>)> = [
            "https://yattee.example/base/api/v1/videos/id",
            "https://invidious.example/feed/channel/UC",
            "https://yattee.example/based/api/v1/videos/id",
            "https://other.example/feed/channel/UC",
        ]
        .into_iter()
        .map(|url| (url, server_authorization(url, &servers)))
        .collect();
        assert_eq!(
            sent,
            [
                (
                    "https://yattee.example/base/api/v1/videos/id",
                    Some("Basic yattee".to_string())
                ),
                (
                    "https://invidious.example/feed/channel/UC",
                    Some("Basic invidious".to_string())
                ),
                ("https://yattee.example/based/api/v1/videos/id", None),
                ("https://other.example/feed/channel/UC", None),
            ]
        );
    }

    #[test]
    fn android_waits_for_lan_consent_and_never_fetches_after_denial_or_cancel() {
        let plan = plan_invidious_fetch(
            "http://192.168.1.2/api/v1/stats",
            FetchEnvironment {
                is_capacitor: true,
                is_android: true,
                ..Default::default()
            },
            &ServerCredentials::default(),
        );
        assert!(matches!(
            plan,
            FetchPlan::Web {
                wait_for_lan_consent: true,
                ..
            }
        ));
        assert_eq!(lan_consent_outcome(false, None), LanConsent::Wait);
        assert_eq!(lan_consent_outcome(false, Some(true)), LanConsent::Fetch);
        assert_eq!(lan_consent_outcome(false, Some(false)), LanConsent::Denied);
        // Cancelling rejects before shared consent settles.
        assert_eq!(lan_consent_outcome(true, None), LanConsent::Aborted);
    }

    #[test]
    fn pending_consent_keeps_the_request_url_and_its_original_credentials_together() {
        let mut servers = ServerCredentials {
            api_server_url: "https://first.example".to_string(),
            api_server_authorization: Some("first-account".to_string()),
            ..Default::default()
        };
        let url = "https://first.example/api/v1/stats".to_string();
        let plan = plan_invidious_fetch(
            &url,
            FetchEnvironment {
                is_capacitor: true,
                is_android: true,
                ..Default::default()
            },
            &servers,
        );
        // The backend switches while consent is pending.
        servers.api_server_authorization = Some("second-account".to_string());
        assert_eq!(url, "https://first.example/api/v1/stats");
        assert!(matches!(
            plan,
            FetchPlan::Web {
                authorization: Some(ref authorization),
                ..
            } if authorization == "first-account"
        ));
    }

    #[test]
    fn proxied_video_urls_keep_the_path_of_an_instance_served_under_one() {
        for instance in ["https://video.example", "https://video.example/proxy"] {
            assert_eq!(
                get_proxy_url("https://rr1.googlevideo.com/videoplayback?id=1", instance),
                format!("{instance}/videoplayback?id=1&host=rr1.googlevideo.com")
            );
            // Userinfo in a supplied stream URL must not leak
            // into the host parameter.
            assert_eq!(
                get_proxy_url(
                    "https://user:pass@rr1.googlevideo.com/videoplayback?id=1",
                    instance
                ),
                format!("{instance}/videoplayback?id=1&host=rr1.googlevideo.com")
            );
            // URLs the instance returns already go through it.
            let already = format!("{instance}/videoplayback?id=1&host=rr1.googlevideo.com");
            assert_eq!(get_proxy_url(&already, instance), already);
        }
    }
}
