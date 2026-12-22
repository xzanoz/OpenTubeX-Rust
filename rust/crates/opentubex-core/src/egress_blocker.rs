//! Port of `e2e/helpers/egressBlocker.mjs`.
//!
//! The JavaScript starts a local HTTP proxy that refuses every request, so
//! offline tests can hand it to the app through the proxy environment
//! variables and catch traffic Playwright routing misses (main-process
//! `net.fetch`/`net.request` and child processes such as yt-dlp). Starting
//! the server, answering 403, and destroying reset CONNECT sockets stay
//! with the caller; this module keeps the pure parts: the environment map,
//! the refused-request log, and the CONNECT refusal bytes. There is no JS
//! unit test for this module; the tests below come from the source branches.

/// Status the proxy answers plain HTTP requests with.
pub const BLOCKED_STATUS: u16 = 403;

/// The raw response written to a CONNECT socket before it is ended.
pub const CONNECT_REFUSAL: &str = "HTTP/1.1 403 Forbidden\r\n\r\n";

/// The requests the proxy has refused since the last drain, in the order
/// they arrived. The caller owns one instance for the life of the proxy,
/// as the JavaScript module-level array does.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BlockedRequests {
    entries: Vec<String>,
}

impl BlockedRequests {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a plain HTTP request, which carries the absolute URL.
    pub fn record_http(&mut self, method: &str, url: &str) {
        self.entries.push(format!("{method} {url}"));
    }

    /// Record a CONNECT request for `url` (a `host:port` authority).
    pub fn record_connect(&mut self, url: &str) {
        self.entries.push(format!("CONNECT {url}"));
    }

    /// Return the refused requests and forget them, as `takeBlockedRequests`
    /// splices the JavaScript array empty.
    pub fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.entries)
    }
}

/// The proxy environment for a proxy listening at `proxy_url`.
///
/// `bypass_hosts` are host patterns such as `*.example.test` that
/// `--host-resolver-rules` maps to local servers; each loses one leading
/// `*` in the `no_proxy` list. Chromium bypasses loopback hosts implicitly,
/// child processes do not, so the loopback names are listed first. Pairs
/// come back in the JavaScript object's key order.
pub fn egress_blocker_env(proxy_url: &str, bypass_hosts: &[&str]) -> Vec<(String, String)> {
    let mut no_proxy = vec!["localhost", ".localhost", "127.0.0.1", "::1"];
    no_proxy.extend(
        bypass_hosts
            .iter()
            .map(|host| host.strip_prefix('*').unwrap_or(host)),
    );
    let no_proxy = no_proxy.join(",");
    [
        ("http_proxy", proxy_url),
        ("https_proxy", proxy_url),
        ("no_proxy", &no_proxy),
        ("HTTP_PROXY", proxy_url),
        ("HTTPS_PROXY", proxy_url),
        ("NO_PROXY", &no_proxy),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_string(), value.to_string()))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_points_every_proxy_variable_at_the_blocker() {
        let env = egress_blocker_env("http://127.0.0.1:4321", &[]);
        assert_eq!(
            env,
            vec![
                ("http_proxy".into(), "http://127.0.0.1:4321".into()),
                ("https_proxy".into(), "http://127.0.0.1:4321".into()),
                (
                    "no_proxy".into(),
                    "localhost,.localhost,127.0.0.1,::1".into()
                ),
                ("HTTP_PROXY".into(), "http://127.0.0.1:4321".into()),
                ("HTTPS_PROXY".into(), "http://127.0.0.1:4321".into()),
                (
                    "NO_PROXY".into(),
                    "localhost,.localhost,127.0.0.1,::1".into()
                ),
            ]
        );
    }

    #[test]
    fn bypass_hosts_lose_one_leading_star() {
        let env = egress_blocker_env(
            "http://127.0.0.1:4321",
            &[
                "*.example.test",
                "plain.test",
                "**double.test",
                "mid*star.test",
            ],
        );
        let no_proxy = &env[2].1;
        assert_eq!(
            no_proxy,
            "localhost,.localhost,127.0.0.1,::1,.example.test,plain.test,*double.test,mid*star.test"
        );
    }

    #[test]
    fn blocked_requests_are_returned_once_and_forgotten() {
        let mut blocked = BlockedRequests::new();
        blocked.record_http("GET", "http://example.test/page");
        blocked.record_connect("example.test:443");
        assert_eq!(
            blocked.take(),
            vec![
                "GET http://example.test/page".to_string(),
                "CONNECT example.test:443".to_string(),
            ]
        );
        assert!(blocked.take().is_empty());
    }

    #[test]
    fn refusals_are_403() {
        assert_eq!(BLOCKED_STATUS, 403);
        assert_eq!(CONNECT_REFUSAL, "HTTP/1.1 403 Forbidden\r\n\r\n");
    }
}
