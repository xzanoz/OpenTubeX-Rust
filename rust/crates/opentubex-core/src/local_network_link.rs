//! Port of `src/main/localNetworkLink.js`, with `isNonPublicNetworkAddress`
//! and its subnet list from `src/main/utils.js`.
//! The unit test below mirrors `tests/unit/local-network-link.test.mjs`.
//! `resolve_host` is synchronous where the original's is a promise; an `Err`
//! stands in for its rejection. Hostname extraction covers the
//! `scheme://[userinfo@]host[:port]` shape instead of a full URL parser.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

const NON_PUBLIC_IPV4: &[(&str, u32)] = &[
    ("0.0.0.0", 8),
    ("10.0.0.0", 8),
    ("100.64.0.0", 10),
    ("127.0.0.0", 8),
    ("169.254.0.0", 16),
    ("172.16.0.0", 12),
    ("192.0.0.0", 24),
    ("192.0.2.0", 24),
    ("192.168.0.0", 16),
    ("198.18.0.0", 15),
    ("198.51.100.0", 24),
    ("203.0.113.0", 24),
    ("224.0.0.0", 4),
    ("240.0.0.0", 4),
];

const NON_PUBLIC_IPV6: &[(&str, u32)] = &[
    ("::", 128),
    ("::1", 128),
    ("64:ff9b::", 96),
    ("64:ff9b:1::", 48),
    ("100::", 64),
    ("2001:2::", 48),
    ("2001:10::", 28),
    ("2001:db8::", 32),
    ("2002::", 16),
    ("fc00::", 7),
    ("fe80::", 10),
    ("fec0::", 10),
    ("ff00::", 8),
];

fn in_subnet(address: u128, base: u128, prefix: u32, bits: u32) -> bool {
    let shift = bits - prefix;
    address >> shift == base >> shift
}

/// Rejects addresses which must not be reachable through an untrusted URL.
/// Unknown address formats are rejected as well.
pub fn is_non_public_network_address(address: &str) -> bool {
    let normalized = address
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(address);
    match normalized.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => NON_PUBLIC_IPV4.iter().any(|(base, prefix)| {
            in_subnet(
                u32::from(ip) as u128,
                u32::from(base.parse::<Ipv4Addr>().unwrap()) as u128,
                *prefix,
                32,
            )
        }),
        Ok(IpAddr::V6(ip)) => {
            // An IPv4-mapped address is judged by the IPv4 address inside it.
            if let Some(mapped) = ip.to_ipv4_mapped() {
                return is_non_public_network_address(&mapped.to_string());
            }
            NON_PUBLIC_IPV6.iter().any(|(base, prefix)| {
                in_subnet(
                    u128::from(ip),
                    u128::from(base.parse::<Ipv6Addr>().unwrap()),
                    *prefix,
                    128,
                )
            })
        }
        Err(_) => true,
    }
}

/// The hostname of a `scheme://[userinfo@]host[:port][/...]` URL, or `None`
/// when the URL does not parse.
fn hostname(url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let host = if let Some(bracketed) = host_port.strip_prefix('[') {
        let (host, after) = bracketed.split_once(']')?;
        if !after.is_empty() && !after.strip_prefix(':').is_some_and(valid_port) {
            return None;
        }
        host
    } else {
        match host_port.split_once(':') {
            Some((host, port)) if valid_port(port) => host,
            Some(_) => return None,
            None => host_port,
        }
    };
    (!host.is_empty() && !host.chars().any(char::is_whitespace)).then_some(host)
}

fn valid_port(port: &str) -> bool {
    port.is_empty() || port.chars().all(|c| c.is_ascii_digit())
}

/// Whether a link points to this computer or the local network, so opening it
/// from another app or a website could make the app request a local service.
/// A host that does not resolve counts as public, as nothing could reach it.
pub fn points_to_local_network<E>(
    url: &str,
    resolve_host: impl FnOnce(&str) -> Result<Vec<String>, E>,
) -> bool {
    let Some(hostname) = hostname(url) else {
        return false;
    };
    let addresses = if hostname.parse::<IpAddr>().is_ok() {
        vec![hostname.to_string()]
    } else {
        match resolve_host(hostname) {
            Ok(addresses) => addresses,
            Err(_) => return false,
        }
    };
    addresses
        .iter()
        .any(|address| is_non_public_network_address(address))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_to_this_computer_or_the_local_network_need_confirmation_public_ones_do_not() {
        let resolve_host = |hostname: &str| match hostname {
            "router.example" => Ok(vec!["192.168.1.1".to_string()]),
            "localhost" => Ok(vec!["::1".to_string(), "127.0.0.1".to_string()]),
            "media.example" => Ok(vec!["93.184.215.14".to_string()]),
            _ => Err("ERR_NAME_NOT_RESOLVED"),
        };
        for (url, expected) in [
            ("http://192.168.1.1/admin", true),
            ("http://[::1]:8080/", true),
            ("http://router.example/", true),
            ("http://localhost:3000/", true),
            ("https://media.example/video", false),
            ("https://unresolved.example/", false),
        ] {
            assert_eq!(
                points_to_local_network(url, resolve_host),
                expected,
                "{url}"
            );
        }
    }
}
