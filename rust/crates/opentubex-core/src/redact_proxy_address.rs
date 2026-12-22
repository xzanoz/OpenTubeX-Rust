//! Port of the pure address logic of `_scripts/github/redactProxyAddress.mjs`.
//!
//! The caller owns the filesystem, archives (zip, gzip, zstd, embedded
//! base64 zips), and SQLite databases: it walks the given directories,
//! decompresses as [`archive_kind`] directs, feeds every text through
//! [`collect_addresses`] first and then [`redact`] (skipping the second
//! pass when nothing was collected), and prints [`summary_line`].
//! Replacements keep the original length, so binary offsets survive.

use std::net::IpAddr;

/// Whether `address` is a public IP address, as Node's `net.isIP` plus the
/// script's private-range checks decide. Anything that is not a plain IPv4
/// or IPv6 address is not public.
pub fn is_public_address(address: &str) -> bool {
    match address.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            let [a, b, _, _] = ip.octets();
            !(a == 0
                || a == 10
                || a == 127
                || (a == 100 && (64..128).contains(&b))
                || (a == 169 && b == 254)
                || (a == 172 && (16..32).contains(&b))
                || (a == 192 && b == 168))
        }
        // The script tests the text, not the parsed address: `::`, `::1`,
        // unique-local `fc`/`fd`, and link-local `fe80` prefixes are out.
        // A longer `fe80...` first group such as `fe801::` is not a valid
        // address and already failed to parse.
        Ok(IpAddr::V6(_)) => {
            let lower = address.to_ascii_lowercase();
            !(lower == "::"
                || lower == "::1"
                || lower.starts_with("fc")
                || lower.starts_with("fd")
                || lower.starts_with("fe80"))
        }
        Err(_) => false,
    }
}

fn is_address_char(byte: u8) -> bool {
    byte.is_ascii_hexdigit() || matches!(byte, b'.' | b':' | b'%')
}

/// The raw captures of one address source: every run of address characters
/// right after one of `prefixes`. The JavaScript patterns are greedy, so a
/// trailing `.` or `%` is captured too and then usually fails `isIP`.
fn captures_after<'a>(text: &'a str, prefixes: &[&str]) -> Vec<(usize, &'a str)> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut from = 0;
    while from < text.len() {
        // One left-to-right scan, as `matchAll` over the alternation does.
        let next = prefixes
            .iter()
            .filter_map(|prefix| {
                text[from..]
                    .find(prefix)
                    .map(|at| (from + at, prefix.len()))
            })
            .min();
        let Some((at, prefix_len)) = next else { break };
        let start = at + prefix_len;
        let mut end = start;
        while end < bytes.len() && is_address_char(bytes[end]) {
            end += 1;
        }
        if end > start {
            found.push((start, &text[start..end]));
            from = end;
        } else {
            from = start;
        }
    }
    found
}

/// Collects the public addresses YouTube embeds in `text` into `addresses`,
/// in the script's source order and without duplicates: the `ip` parameter
/// of googlevideo URLs (also with `&` escaped as `\u0026` or `%26`), HAR
/// query strings, HLS manifest path segments, and InnerTube `remoteHost`.
/// An IPv6 address is also collected in its `%3A`-escaped form.
pub fn collect_addresses(text: &str, addresses: &mut Vec<String>) {
    // The `/ip/.../` source needs the closing slash, so its captures are
    // filtered separately below.
    let sources: [&[&str]; 4] = [
        &["?ip=", "&ip=", "\\u0026ip=", "%26ip="],
        &["\"name\":\"ip\",\"value\":\""],
        &["/ip/"],
        &["\"remoteHost\":\""],
    ];
    for (index, prefixes) in sources.iter().enumerate() {
        for (start, raw) in captures_after(text, prefixes) {
            if index == 2 {
                // `/ip/([0-9A-Fa-f.:%]+)/`: without the closing slash the
                // pattern does not match at all. The capture is greedy but
                // cannot contain `/`, so it is the whole run.
                let after = &text[start + raw.len()..];
                if !after.starts_with('/') {
                    continue;
                }
            }
            let address = raw.replace("%3A", ":").replace("%3a", ":");
            if !is_public_address(&address) {
                continue;
            }
            if !addresses.contains(&address) {
                addresses.push(address.clone());
            }
            if address.contains(':') {
                let escaped = address.replace(':', "%3A");
                if !addresses.contains(&escaped) {
                    addresses.push(escaped);
                }
            }
        }
    }
}

/// Replaces every occurrence of each address with `x` characters of the
/// same length, in collection order, as the script's `replaceAll` loop.
pub fn redact(text: &str, addresses: &[String]) -> String {
    let mut out = text.to_string();
    for address in addresses {
        if !address.is_empty() {
            out = out.replace(address.as_str(), &"x".repeat(address.len()));
        }
    }
    out
}

/// How the caller should look inside a file's bytes before treating them
/// as latin1 text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveKind {
    Zstd,
    Gzip,
    Zip,
    Plain,
}

/// The archive kind from the magic bytes, checked in the script's order.
pub fn archive_kind(data: &[u8]) -> ArchiveKind {
    if data.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        ArchiveKind::Zstd
    } else if data.starts_with(&[0x1f, 0x8b]) {
        ArchiveKind::Gzip
    } else if data.starts_with(b"PK\x03\x04") {
        ArchiveKind::Zip
    } else {
        ArchiveKind::Plain
    }
}

/// The byte ranges of the base64 payloads of zips embedded as data URLs
/// (Playwright's HTML report), for the caller to decode, edit, and
/// re-encode. A payload with no base64 characters does not match.
pub fn embedded_zip_payloads(text: &str) -> Vec<(usize, usize)> {
    const PREFIX: &str = "data:application/zip;base64,";
    let bytes = text.as_bytes();
    let mut ranges = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find(PREFIX) {
        let start = from + at + PREFIX.len();
        let mut end = start;
        while end < bytes.len()
            && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'+' | b'/' | b'='))
        {
            end += 1;
        }
        if end > start {
            ranges.push((start, end));
        }
        from = start;
    }
    ranges
}

/// Whether the caller rewrites this file as a SQLite database instead of
/// as bytes: only the `.sqlite3` suffix counts, case-sensitively.
pub fn is_sqlite_file(name: &str) -> bool {
    name.ends_with(".sqlite3")
}

/// The line the script prints at the end.
pub fn summary_line(addresses: usize, files: usize) -> String {
    format!("Redacted {addresses} addresses in {files} files")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_ipv4_boundaries() {
        for public in [
            "1.2.3.4",
            "100.63.0.1",
            "100.128.0.1",
            "169.253.0.1",
            "172.15.0.1",
            "172.32.0.1",
            "192.167.0.1",
            "192.169.0.1",
            "8.8.8.8",
        ] {
            assert!(is_public_address(public), "{public}");
        }
        for private in [
            "0.0.0.0",
            "0.1.2.3",
            "10.0.0.1",
            "127.0.0.1",
            "100.64.0.1",
            "100.127.255.255",
            "169.254.1.1",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
        ] {
            assert!(!is_public_address(private), "{private}");
        }
    }

    #[test]
    fn public_ipv6_and_invalid() {
        assert!(is_public_address("2606:4700:4700::1111"));
        assert!(is_public_address("2001:db8::1"));
        // `fe81::` is not caught by the script's `fe80` text prefix.
        assert!(is_public_address("fe81::1"));
        for private in [
            "::", "::1", "fc00::1", "fd12::1", "fe80::1", "FE80::1", "FC00::1",
        ] {
            assert!(!is_public_address(private), "{private}");
        }
        for invalid in [
            "",
            "1.2.3",
            "1.2.3.4.5",
            "256.1.1.1",
            "example.com",
            "1.2.3.4.",
            "::g",
        ] {
            assert!(!is_public_address(invalid), "{invalid}");
        }
    }

    #[test]
    fn collects_from_every_source_in_order() {
        let text = concat!(
            "https://rr.example/videoplayback?ip=203.0.113.7&expire=1 ",
            "{\"name\":\"ip\",\"value\":\"198.51.100.9\"} ",
            "https://rr.example/ip/192.0.2.55/seg.ts ",
            "{\"remoteHost\":\"203.0.113.99\"}"
        );
        let mut addresses = Vec::new();
        collect_addresses(text, &mut addresses);
        assert_eq!(
            addresses,
            ["203.0.113.7", "198.51.100.9", "192.0.2.55", "203.0.113.99"]
        );
    }

    #[test]
    fn escaped_and_ipv6_forms() {
        let text = "a\\u0026ip=2001%3Adb8%3A%3A1&x=1 b%26ip=203.0.113.7&y=2";
        let mut addresses = Vec::new();
        collect_addresses(text, &mut addresses);
        assert_eq!(
            addresses,
            ["2001:db8::1", "2001%3Adb8%3A%3A1", "203.0.113.7"]
        );
    }

    #[test]
    fn private_duplicates_and_unclosed_path_are_skipped() {
        let text = "?ip=192.168.1.1&ip=203.0.113.7&ip=203.0.113.7 /ip/198.51.100.9";
        let mut addresses = Vec::new();
        collect_addresses(text, &mut addresses);
        assert_eq!(addresses, ["203.0.113.7"]);
    }

    #[test]
    fn greedy_capture_with_trailing_dot_is_not_an_address() {
        let mut addresses = Vec::new();
        collect_addresses("?ip=203.0.113.7.", &mut addresses);
        assert!(addresses.is_empty());
    }

    #[test]
    fn redact_keeps_length() {
        let addresses = vec!["203.0.113.7".to_string(), "2001:db8::1".to_string()];
        let out = redact(
            "ip=203.0.113.7 host 2001:db8::1 again 203.0.113.7",
            &addresses,
        );
        assert_eq!(out, "ip=xxxxxxxxxxx host xxxxxxxxxxx again xxxxxxxxxxx");
        assert_eq!(redact("unchanged", &[]), "unchanged");
    }

    #[test]
    fn archive_magic_and_embedded_zips() {
        assert_eq!(
            archive_kind(&[0x28, 0xb5, 0x2f, 0xfd, 1]),
            ArchiveKind::Zstd
        );
        assert_eq!(archive_kind(&[0x1f, 0x8b, 8]), ArchiveKind::Gzip);
        assert_eq!(archive_kind(b"PK\x03\x04rest"), ArchiveKind::Zip);
        assert_eq!(archive_kind(b"PK\x05\x06"), ArchiveKind::Plain);
        assert_eq!(archive_kind(&[]), ArchiveKind::Plain);
        let text = "a data:application/zip;base64,QUJD+/== b data:application/zip;base64, c";
        assert_eq!(embedded_zip_payloads(text), [(30, 38)]);
    }

    #[test]
    fn sqlite_suffix_and_summary() {
        assert!(is_sqlite_file("trace.sqlite3"));
        assert!(!is_sqlite_file("trace.SQLITE3"));
        assert!(!is_sqlite_file("sqlite3"));
        assert_eq!(summary_line(2, 5), "Redacted 2 addresses in 5 files");
        assert_eq!(summary_line(0, 0), "Redacted 0 addresses in 0 files");
    }
}
