//! Port of the proxy helpers in `src/main/utils.js`.
//! The unit tests below mirror `tests/unit/proxy-url.test.mjs`.
//! The environment reads in `isOpenTubeXUrl` are injected as parameters.

use std::net::IpAddr;

pub const DEFAULT_PROXY_PROTOCOL: &str = "socks5";
pub const DEFAULT_PROXY_HOSTNAME: &str = "127.0.0.1";
pub const DEFAULT_PROXY_PORT: &str = "9050";

const NON_PUBLIC_IPV4: &[(u32, u32)] = &[
    (0x0000_0000, 8),  // 0.0.0.0/8
    (0x0a00_0000, 8),  // 10.0.0.0/8
    (0x6440_0000, 10), // 100.64.0.0/10
    (0x7f00_0000, 8),  // 127.0.0.0/8
    (0xa9fe_0000, 16), // 169.254.0.0/16
    (0xac10_0000, 12), // 172.16.0.0/12
    (0xc000_0000, 24), // 192.0.0.0/24
    (0xc000_0200, 24), // 192.0.2.0/24
    (0xc0a8_0000, 16), // 192.168.0.0/16
    (0xc612_0000, 15), // 198.18.0.0/15
    (0xc633_6400, 24), // 198.51.100.0/24
    (0xcb00_7100, 24), // 203.0.113.0/24
    (0xe000_0000, 4),  // 224.0.0.0/4
    (0xf000_0000, 4),  // 240.0.0.0/4
];

const NON_PUBLIC_IPV6: &[(u128, u32)] = &[
    (0, 128),                                        // ::/128
    (1, 128),                                        // ::1/128
    (0x0064_ff9b_0000_0000_0000_0000_0000_0000, 96), // 64:ff9b::/96
    (0x0064_ff9b_0001_0000_0000_0000_0000_0000, 48), // 64:ff9b:1::/48
    (0x0100_0000_0000_0000_0000_0000_0000_0000, 64), // 100::/64
    (0x2001_0002_0000_0000_0000_0000_0000_0000, 48), // 2001:2::/48
    (0x2001_0010_0000_0000_0000_0000_0000_0000, 28), // 2001:10::/28
    (0x2001_0db8_0000_0000_0000_0000_0000_0000, 32), // 2001:db8::/32
    (0x2002_0000_0000_0000_0000_0000_0000_0000, 16), // 2002::/16
    (0xfc00_0000_0000_0000_0000_0000_0000_0000, 7),  // fc00::/7
    (0xfe80_0000_0000_0000_0000_0000_0000_0000, 10), // fe80::/10
    (0xfec0_0000_0000_0000_0000_0000_0000_0000, 10), // fec0::/10
    (0xff00_0000_0000_0000_0000_0000_0000_0000, 8),  // ff00::/8
];

fn in_subnet<T: PartialEq>(
    address: T,
    network: T,
    prefix: u32,
    bits: u32,
    shift: impl Fn(T, u32) -> T,
) -> bool {
    shift(address, bits - prefix) == shift(network, bits - prefix)
}

/// Rejects addresses which must not be reachable through an untrusted URL.
/// Unknown address formats are rejected as well.
pub fn is_non_public_network_address(address: &str) -> bool {
    let normalized = address
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(address);
    match normalized.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            let value = u32::from(ip);
            NON_PUBLIC_IPV4.iter().any(|&(network, prefix)| {
                in_subnet(value, network, prefix, 32, |v, shift| v >> shift)
            })
        }
        Ok(IpAddr::V6(ip)) => {
            // IPv4-mapped addresses are checked as the IPv4 address inside.
            if let Some(mapped) = ip.to_ipv4_mapped() {
                return is_non_public_network_address(&mapped.to_string());
            }
            let value = u128::from(ip);
            NON_PUBLIC_IPV6.iter().any(|&(network, prefix)| {
                in_subnet(value, network, prefix, 128, |v, shift| v >> shift)
            })
        }
        Err(_) => true,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProxySettings<'a> {
    pub protocol: Option<&'a str>,
    pub hostname: Option<&'a str>,
    pub port: Option<&'a str>,
    pub username: Option<&'a str>,
    pub password: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProxyAuthInfo<'a> {
    pub is_proxy: bool,
    pub host: &'a str,
    pub port: u32,
}

/// Whether an authentication challenge comes from the enabled custom proxy,
/// so its saved credentials are never sent to a system or other proxy.
pub fn is_configured_proxy_challenge(
    auth_info: ProxyAuthInfo<'_>,
    use_proxy: bool,
    hostname: Option<&str>,
    port: Option<&str>,
) -> bool {
    if !auth_info.is_proxy || !use_proxy {
        return false;
    }
    let normalize_host = |host: &str| {
        host.strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .unwrap_or(host)
            .to_lowercase()
    };
    let hostname = hostname.filter(|host| !host.is_empty());
    let port = port.filter(|port| !port.is_empty());
    normalize_host(auth_info.host) == normalize_host(hostname.unwrap_or(DEFAULT_PROXY_HOSTNAME))
        && f64::from(auth_info.port)
            == port
                .unwrap_or(DEFAULT_PROXY_PORT)
                .parse::<f64>()
                .unwrap_or(f64::NAN)
}

/// Builds a proxy URL from the app's proxy settings, for tools that take
/// the proxy as a single URL (e.g. yt-dlp's `--proxy`). Settings are only
/// written to the database once they get changed, so missing values mean
/// that the default is still in use.
pub fn build_proxy_url(settings: ProxySettings<'_>) -> String {
    // Settings can come from a damaged or imported database; an
    // unvalidated component could inject `@host` and send the
    // saved credentials to another proxy, so anything off-spec
    // falls back to the default like a missing value does.
    let protocol = match settings.protocol {
        Some(value)
            if matches!(
                value.to_ascii_lowercase().as_str(),
                "http" | "https" | "socks4" | "socks5"
            ) =>
        {
            value.to_ascii_lowercase()
        }
        _ => DEFAULT_PROXY_PROTOCOL.to_string(),
    };
    let hostname = settings
        .hostname
        .filter(|value| valid_proxy_hostname(value))
        .unwrap_or(DEFAULT_PROXY_HOSTNAME);
    let port = settings
        .port
        .filter(|value| {
            !value.is_empty()
                && value.bytes().all(|byte| byte.is_ascii_digit())
                && value.parse::<u16>().is_ok_and(|port| port != 0)
        })
        .unwrap_or(DEFAULT_PROXY_PORT);

    let credentials = match settings.username.filter(|value| !value.is_empty()) {
        Some(username) => format!(
            "{}:{}@",
            encode_uri_component(username),
            encode_uri_component(settings.password.unwrap_or(""))
        ),
        None => String::new(),
    };

    // IPv6 addresses have to be wrapped in brackets to separate them from the port
    let host = if hostname.contains(':') && !hostname.starts_with('[') {
        format!("[{hostname}]")
    } else {
        hostname.to_string()
    };

    format!("{protocol}://{credentials}{host}:{port}")
}

/// A DNS name, an IPv4 address, or an IPv6 address (bracketed
/// or not). Anything carrying URL punctuation (`@`, `/`, `?`,
/// `#`, `%`, spaces) is refused, so the hostname can never move
/// the URL's authority.
fn valid_proxy_hostname(hostname: &str) -> bool {
    if let Some(inner) = hostname
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    {
        return inner.parse::<std::net::Ipv6Addr>().is_ok();
    }
    if hostname.contains(':') {
        return hostname.parse::<std::net::Ipv6Addr>().is_ok();
    }
    let hostname = hostname.strip_suffix('.').unwrap_or(hostname);
    !hostname.is_empty()
        && hostname.len() <= 253
        && hostname.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        })
}

/// `url` is `None` for an IPC message whose frame is gone. In development
/// (`development` mirrors `NODE_ENV === 'development'`) the app is served
/// from `http://localhost:<dev_server_port>` instead of `app://bundle`.
pub fn is_opentubex_url(
    url: Option<&str>,
    development: bool,
    dev_server_port: Option<&str>,
) -> bool {
    let Some((protocol, host, pathname)) = url.and_then(parse_url) else {
        return false;
    };
    if pathname != "/" && pathname != "/index.html" {
        return false;
    }
    if development {
        protocol == "http" && host == format!("localhost:{}", dev_server_port.unwrap_or("9080"))
    } else {
        protocol == "app" && host == "bundle"
    }
}

/// Splits `protocol://host/pathname`, dropping any query or fragment.
fn parse_url(url: &str) -> Option<(&str, String, &str)> {
    let (protocol, rest) = url.split_once("://")?;
    if protocol.is_empty()
        || !protocol
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let (host, pathname) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    if host.is_empty() {
        return None;
    }
    let pathname = pathname
        .split(['?', '#'])
        .next()
        .filter(|path| !path.is_empty())
        .unwrap_or("/");
    Some((protocol, host.to_lowercase(), pathname))
}

/// JavaScript's `encodeURIComponent`.
fn encode_uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_proxy_settings_cannot_redirect_the_credentials() {
        let base = ProxySettings {
            username: Some("user"),
            password: Some("pass"),
            ..Default::default()
        };
        for settings in [
            ProxySettings {
                hostname: Some("127.0.0.1:9050@evil.example:3128#"),
                ..base
            },
            ProxySettings {
                hostname: Some("evil.example/path"),
                ..base
            },
            ProxySettings {
                port: Some("9050@evil.example:3128"),
                ..base
            },
            ProxySettings {
                port: Some("0"),
                ..base
            },
            ProxySettings {
                protocol: Some("http://evil.example:3128#"),
                ..base
            },
        ] {
            assert_eq!(
                build_proxy_url(settings),
                "socks5://user:pass@127.0.0.1:9050"
            );
        }
        assert_eq!(
            build_proxy_url(ProxySettings {
                protocol: Some("SOCKS5"),
                hostname: Some("proxy.example.com."),
                port: Some("1080"),
                ..base
            }),
            "socks5://user:pass@proxy.example.com.:1080"
        );
    }

    #[test]
    fn identifies_network_addresses_which_are_unsafe_for_untrusted_fetches() {
        for address in [
            "127.0.0.1",
            "10.0.0.1",
            "100.64.0.1",
            "169.254.169.254",
            "192.168.1.1",
            "::1",
            "[::ffff:127.0.0.1]",
            "fc00::1",
            "fe80::1",
            "not-an-address",
        ] {
            assert!(is_non_public_network_address(address), "{address}");
        }

        for address in ["8.8.8.8", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(!is_non_public_network_address(address), "{address}");
        }
    }

    #[test]
    fn wraps_ipv6_hosts_in_brackets() {
        assert_eq!(
            build_proxy_url(ProxySettings {
                protocol: Some("socks5"),
                hostname: Some("::1"),
                port: Some("9050"),
                ..Default::default()
            }),
            "socks5://[::1]:9050"
        );
        assert_eq!(
            build_proxy_url(ProxySettings {
                protocol: Some("http"),
                hostname: Some("2001:db8::1"),
                port: Some("8080"),
                username: Some("user"),
                password: Some("pass"),
            }),
            "http://user:pass@[2001:db8::1]:8080"
        );
        // already bracketed hosts are left alone
        assert_eq!(
            build_proxy_url(ProxySettings {
                protocol: Some("socks5"),
                hostname: Some("[::1]"),
                port: Some("9050"),
                ..Default::default()
            }),
            "socks5://[::1]:9050"
        );
    }

    #[test]
    fn includes_escaped_proxy_credentials() {
        let base = ProxySettings {
            protocol: Some("socks5"),
            hostname: Some("127.0.0.1"),
            port: Some("9050"),
            username: Some("user"),
            password: None,
        };
        assert_eq!(
            build_proxy_url(ProxySettings {
                password: Some("p@ss:word"),
                ..base
            }),
            "socks5://user:p%40ss%3Aword@127.0.0.1:9050"
        );
        assert_eq!(build_proxy_url(base), "socks5://user:@127.0.0.1:9050");
        // a password without a username can't be represented, so it is ignored
        assert_eq!(
            build_proxy_url(ProxySettings {
                username: None,
                password: Some("pass"),
                ..base
            }),
            "socks5://127.0.0.1:9050"
        );
    }

    // settings are only written to the database once they get changed,
    // so unchanged proxy settings are missing entirely
    #[test]
    fn falls_back_to_the_default_proxy_settings() {
        assert_eq!(
            build_proxy_url(ProxySettings::default()),
            "socks5://127.0.0.1:9050"
        );
        assert_eq!(
            build_proxy_url(ProxySettings {
                hostname: Some("proxy.example.com"),
                ..Default::default()
            }),
            "socks5://proxy.example.com:9050"
        );
        assert_eq!(
            build_proxy_url(ProxySettings {
                protocol: Some("http"),
                port: Some("8080"),
                ..Default::default()
            }),
            "http://127.0.0.1:8080"
        );
        assert_eq!(
            build_proxy_url(ProxySettings {
                protocol: Some(""),
                hostname: Some(""),
                port: Some(""),
                ..Default::default()
            }),
            "socks5://127.0.0.1:9050"
        );
        assert_eq!(
            build_proxy_url(ProxySettings {
                username: Some("user"),
                password: Some("pass"),
                ..Default::default()
            }),
            "socks5://user:pass@127.0.0.1:9050"
        );
    }

    #[test]
    fn recognizes_the_configured_development_server_origin() {
        assert!(is_opentubex_url(
            Some("http://localhost:12345/"),
            true,
            Some("12345")
        ));
        assert!(is_opentubex_url(
            Some("http://localhost:12345/index.html"),
            true,
            Some("12345")
        ));
        assert!(!is_opentubex_url(
            Some("http://localhost:9080/"),
            true,
            Some("12345")
        ));
        assert!(!is_opentubex_url(
            Some("http://127.0.0.1:12345/"),
            true,
            Some("12345")
        ));
    }

    #[test]
    fn only_the_enabled_custom_proxy_receives_the_saved_proxy_credentials() {
        let challenge = |is_proxy, host, port| ProxyAuthInfo {
            is_proxy,
            host,
            port,
        };
        assert!(is_configured_proxy_challenge(
            challenge(true, "proxy.example", 3128),
            true,
            Some("Proxy.Example"),
            Some("3128")
        ));
        assert!(is_configured_proxy_challenge(
            challenge(true, "::1", 9050),
            true,
            Some("[::1]"),
            Some("")
        ));
        assert!(!is_configured_proxy_challenge(
            challenge(true, "proxy.example", 3128),
            false,
            Some("Proxy.Example"),
            Some("3128")
        ));
        assert!(!is_configured_proxy_challenge(
            challenge(true, "system-proxy.example", 3128),
            true,
            Some("Proxy.Example"),
            Some("3128")
        ));
        assert!(!is_configured_proxy_challenge(
            challenge(true, "proxy.example", 8080),
            true,
            Some("Proxy.Example"),
            Some("3128")
        ));
        assert!(!is_configured_proxy_challenge(
            challenge(false, "proxy.example", 3128),
            true,
            Some("Proxy.Example"),
            Some("3128")
        ));
    }
}
