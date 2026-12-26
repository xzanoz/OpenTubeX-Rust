//! Port of `src/platforms/normalize.js`.
//! Tests mirror `tests/unit/platform-normalize.test.mjs` (the
//! `platformRequest` case belongs to `request.js`, not this module).
//! Unknown JS values arrive as `Option`: `None` is a non-string/non-number.

use std::cmp::Ordering;

/// The trimmed string, or empty for other values.
pub fn text(value: Option<&str>) -> String {
    value.map_or_else(String::new, |v| v.trim().to_string())
}

/// The value if it is a finite number that isn't negative.
pub fn count(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v >= 0.0)
}

/// Days from civil date (Howard Hinnant's algorithm), epoch 1970-01-01.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Ms since 1970 for an ISO 8601 date string (`YYYY-MM-DD`, optionally with
/// `Thh:mm[:ss[.fff]]` and `Z` or a `±hh:mm` offset), else `None`.
/// JS `Date.parse` accepts more shapes; platform responses use ISO 8601.
pub fn date_timestamp(value: Option<&str>) -> Option<i64> {
    let s = value?.trim();
    let (date, rest) = match s.split_once(['T', ' ']) {
        Some((d, r)) => (d, Some(r)),
        None => (s, None),
    };
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if parts.next().is_some()
        || !(1970..=2100).contains(&year)
        || !(1..=12).contains(&month)
        || day < 1
        || day > month_days[(month - 1) as usize]
    {
        return None;
    }
    let mut ms = days_from_civil(year, month, day).checked_mul(86_400_000)?;
    if let Some(rest) = rest {
        let (time, offset_ms) = if let Some(t) = rest.strip_suffix('Z') {
            (t, 0)
        } else if let Some(idx) = rest.rfind(['+', '-']) {
            let (t, off) = rest.split_at(idx);
            let sign = if rest[idx..].starts_with('-') { -1 } else { 1 };
            let (oh, om) = off[1..].split_once(':')?;
            let oh: i64 = oh.parse().ok()?;
            let om: i64 = om.parse().ok()?;
            if !(0..=14).contains(&oh) || !(0..=59).contains(&om) {
                return None;
            }
            (t, sign * (oh * 60 + om) * 60_000)
        } else {
            (rest, 0)
        };
        let (time, frac_ms) = match time.split_once('.') {
            Some((t, f)) => {
                let digits: String = f.chars().take(3).collect();
                let scale = 10i64.pow(3 - digits.len() as u32);
                (t, digits.parse::<i64>().ok()? * scale)
            }
            None => (time, 0),
        };
        let mut tp = time.split(':');
        let hour: i64 = tp.next()?.parse().ok()?;
        let minute: i64 = tp.next()?.parse().ok()?;
        let second: i64 = tp.next().map_or(Ok(0), |v| v.parse()).ok()?;
        if tp.next().is_some()
            || !(0..=23).contains(&hour)
            || !(0..=59).contains(&minute)
            || !(0..=60).contains(&second)
        {
            return None;
        }
        ms = ms.checked_add(((hour * 60 + minute) * 60 + second) * 1000 + frac_ms - offset_ms)?;
    }
    Some(ms)
}

/// Ms since 1970 for seconds since 1970, when positive and finite.
pub fn unix_timestamp(value: Option<f64>) -> Option<f64> {
    value
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| v * 1000.0)
}

#[derive(Debug, PartialEq)]
pub struct PlatformPage<T> {
    pub results: Vec<T>,
    pub continuation: Option<String>,
}

pub fn empty_page<T>() -> PlatformPage<T> {
    PlatformPage {
        results: Vec::new(),
        continuation: None,
    }
}

struct ParsedUrl {
    scheme: String,
    hostname: String,
    port: Option<u16>,
    has_credentials: bool,
    pathname: String,
    suffix: String, // query and/or fragment, as written
}

fn parse_url(value: &str) -> Option<ParsedUrl> {
    let (scheme, rest) = value.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme.is_empty()
        || !scheme.chars().next()?.is_ascii_alphabetic()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    if authority.is_empty() {
        return None;
    }
    let (has_credentials, host_port) = match authority.rsplit_once('@') {
        Some((_, hp)) => (true, hp),
        None => (false, authority),
    };
    let (host, port) = if let Some(rest) = host_port.strip_prefix('[') {
        // IPv6 literal: `[2001:db8::1]` with an optional `:port`.
        let (inside, after) = rest.split_once(']')?;
        if inside.is_empty()
            || !inside
                .chars()
                .all(|c| c.is_ascii_hexdigit() || ":.".contains(c))
        {
            return None;
        }
        let port = match after.strip_prefix(':') {
            Some(p) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => {
                Some(p.parse::<u16>().ok()?)
            }
            None if after.is_empty() => None,
            _ => return None,
        };
        (format!("[{inside}]"), port)
    } else {
        let (h, p) = match host_port.rsplit_once(':') {
            Some((h, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => {
                (h, Some(p.parse::<u16>().ok()?))
            }
            _ => (host_port, None),
        };
        // Underscore and IDN hosts are real on self-hosted
        // instances; whitespace and controls are not.
        if h.is_empty() || !h.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c)) {
            return None;
        }
        (h.to_string(), p)
    };
    // A default port is dropped, as `new URL` does.
    let port = port.filter(|p| !(scheme == "https" && *p == 443 || scheme == "http" && *p == 80));
    let (pathname, suffix) = match tail.find(['?', '#']) {
        Some(idx) => tail.split_at(idx),
        None => (tail, ""),
    };
    Some(ParsedUrl {
        scheme,
        hostname: host.to_ascii_lowercase(),
        port,
        has_credentials,
        pathname: if pathname.is_empty() {
            "/".to_string()
        } else {
            pathname.to_string()
        },
        suffix: suffix.to_string(),
    })
}

impl ParsedUrl {
    fn href(&self) -> String {
        let port = self.port.map_or_else(String::new, |p| format!(":{p}"));
        let encode = |s: &str| {
            s.chars()
                .map(|c| {
                    if c == ' ' {
                        "%20".to_string()
                    } else {
                        c.to_string()
                    }
                })
                .collect::<String>()
        };
        format!(
            "{}://{}{}{}{}",
            self.scheme,
            self.hostname,
            port,
            encode(&self.pathname),
            encode(&self.suffix)
        )
    }
}

/// Images and pages that platforms link to. Credentials in them would reach
/// other sites, so such addresses are left out like other invalid ones.
/// Returns the normalized address, or empty for other values.
pub fn https_url(value: Option<&str>) -> String {
    match value.and_then(parse_url) {
        Some(url) if url.scheme == "https" && !url.has_credentials => url.href(),
        _ => String::new(),
    }
}

#[derive(Debug, PartialEq)]
pub struct SiteUrl {
    pub hostname: String,
    pub pathname: String,
    pub href: String,
}

/// A page of a platform's site that a user entered. Other ports and addresses
/// with credentials aren't the platform's pages. `hosts` are the site's
/// hostnames in lowercase; `bare_host` also takes addresses without a scheme,
/// such as `example.com/name`.
pub fn site_url(input: Option<&str>, hosts: &[&str], bare_host: bool) -> Option<SiteUrl> {
    site_url_with(input, |hostname| hosts.contains(&hostname), bare_host)
}

/// [`site_url`] with a hostname predicate instead of a list.
pub fn site_url_with(
    input: Option<&str>,
    is_site_host: impl Fn(&str) -> bool,
    bare_host: bool,
) -> Option<SiteUrl> {
    let value = input?.trim();
    let has_scheme = value.split_once("://").is_some_and(|(scheme, _)| {
        scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    });
    let candidate = if bare_host && !has_scheme {
        format!("https://{value}")
    } else {
        value.to_string()
    };
    let url = parse_url(&candidate)?;
    if (url.scheme == "https" || url.scheme == "http")
        && url.port.is_none()
        && !url.has_credentials
        && is_site_host(&url.hostname)
    {
        Some(SiteUrl {
            hostname: url.hostname.clone(),
            pathname: url.pathname.clone(),
            href: url.href(),
        })
    } else {
        None
    }
}

/// Decodes the character references of HTML text. Text that only looks like
/// one, such as a lone `&`, stays as it is.
pub fn decode_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(idx) = rest.find('&') {
        out.push_str(&rest[..idx]);
        let entity = &rest[idx..];
        match decode_entity(entity) {
            Some((decoded, len)) => {
                out.push_str(&decoded);
                rest = &entity[len..];
            }
            None => {
                out.push('&');
                rest = &entity[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// One `&...;` reference at the start of `entity`: its decoding (or the
/// reference itself when it names nothing known) and its byte length.
fn decode_entity(entity: &str) -> Option<(String, usize)> {
    // The longest reference accepted below is ten bytes
    // (`&#1114111;` / `&#x10FFFF;`), so a ';' further out is
    // not this entity's. Searching the whole tail for it
    // rescans that tail for every '&' in it, which is
    // quadratic on a run of ampersands.
    let semi = entity
        .as_bytes()
        .iter()
        .take(10)
        .position(|byte| *byte == b';')?;
    let body = &entity[1..semi];
    let whole = || entity[..=semi].to_string();
    if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
        if hex.is_empty() || hex.len() > 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let code = u32::from_str_radix(hex, 16).ok()?;
        return Some((
            char::from_u32(code)
                .filter(|_| code > 0)
                .map_or_else(whole, |c| c.to_string()),
            semi + 1,
        ));
    }
    if let Some(decimal) = body.strip_prefix('#') {
        if decimal.is_empty() || decimal.len() > 7 || !decimal.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let code: u32 = decimal.parse().ok()?;
        return Some((
            char::from_u32(code)
                .filter(|_| code > 0)
                .map_or_else(whole, |c| c.to_string()),
            semi + 1,
        ));
    }
    if !(2..=6).contains(&body.len()) || !body.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let named = match body {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        _ => return Some((whole(), semi + 1)),
    };
    Some((named.to_string(), semi + 1))
}

/// Removes the matches of a pattern until none is left, since removing one can
/// join the parts of another, as with `<scr<script>ipt>`. `remove_once` is
/// one global pass of the caller's pattern.
pub fn remove_all(value: &str, mut remove_once: impl FnMut(&str) -> String) -> String {
    let mut content = value.to_string();
    loop {
        let next = remove_once(&content);
        if next == content {
            return content;
        }
        content = next;
    }
}

/// Sorts items newest first, in place, the undated ones last.
pub fn sort_newest_first<T>(items: &mut [T], published: impl Fn(&T) -> Option<f64>) {
    items.sort_by(|a, b| {
        let a = published(a).unwrap_or(f64::NEG_INFINITY);
        let b = published(b).unwrap_or(f64::NEG_INFINITY);
        b.partial_cmp(&a).unwrap_or(Ordering::Equal)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_https_addresses_without_credentials_normalized() {
        assert_eq!(
            https_url(Some("https://Images.Example.test/a b.jpg")),
            "https://images.example.test/a%20b.jpg"
        );
        // Underscore, IDN, and IPv6-literal hosts are real on
        // self-hosted instances and stay usable.
        assert_eq!(
            https_url(Some("https://my_host.example/v")),
            "https://my_host.example/v"
        );
        assert_eq!(
            https_url(Some("https://[2001:db8::1]:8443/v")),
            "https://[2001:db8::1]:8443/v"
        );
        assert_eq!(https_url(Some("https://[2001:db8::1")), "");
        assert_eq!(https_url(Some("https://exa mple.test/v")), "");
        for value in [
            Some("https://user:pass@images.example.test/a.jpg"),
            Some("https://user@images.example.test/a.jpg"),
            Some("http://images.example.test/a.jpg"),
            Some("not an address"),
            None,
        ] {
            assert_eq!(https_url(value), "", "{value:?}");
        }
    }

    #[test]
    fn reads_only_pages_of_the_site_on_its_default_port() {
        let hosts = ["example.test", "www.example.test"];
        assert_eq!(
            site_url(Some(" https://WWW.Example.test:443/name "), &hosts, false)
                .unwrap()
                .pathname,
            "/name"
        );
        assert_eq!(
            site_url(Some("http://example.test/name"), &hosts, false)
                .unwrap()
                .pathname,
            "/name"
        );
        assert_eq!(
            site_url(Some("example.test/name"), &hosts, true)
                .unwrap()
                .pathname,
            "/name"
        );
        assert_eq!(site_url(Some("example.test/name"), &hosts, false), None);
        for input in [
            "https://example.test:8443/name",
            "https://user:pass@example.test/name",
            "ftp://example.test/name",
            "https://example.test.other.test/name",
        ] {
            assert_eq!(site_url(Some(input), &hosts, true), None, "{input}");
        }
        assert_eq!(
            site_url_with(
                Some("https://any.example.test/name"),
                |hostname| hostname.ends_with(".example.test"),
                false
            )
            .unwrap()
            .hostname,
            "any.example.test"
        );
    }

    #[test]
    fn decodes_character_references_and_removes_tags_that_removing_others_joins() {
        assert_eq!(
            decode_entities("Tom &amp; Jerry &#39;&#x1F600;&apos; &copy; & &#xD800;"),
            "Tom & Jerry '\u{1f600}' &copy; & &#xD800;"
        );
        // A long ampersand run stays literal without rescanning
        // for ';' once per '&'.
        assert_eq!(decode_entities(&"&".repeat(100_000)), "&".repeat(100_000));
        // One global pass of /<(script)\b[\s\S]*?<\/\1\s*>/gi
        let remove_script = |value: &str| {
            let lower = value.to_ascii_lowercase();
            let mut out = String::new();
            let mut rest = value;
            let mut rest_lower = lower.as_str();
            while let Some(start) = rest_lower.find("<script") {
                let after_open = start + "<script".len();
                let boundary = rest_lower[after_open..]
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_');
                if boundary {
                    if let Some(close) = rest_lower[after_open..].find("</script") {
                        let close_end = after_open + close + "</script".len();
                        let tail = &rest_lower[close_end..];
                        let skipped = tail.len() - tail.trim_start().len();
                        if tail[skipped..].starts_with('>') {
                            out.push_str(&rest[..start]);
                            rest = &rest[close_end + skipped + 1..];
                            rest_lower = &rest_lower[close_end + skipped + 1..];
                            continue;
                        }
                    }
                }
                out.push_str(&rest[..after_open]);
                rest = &rest[after_open..];
                rest_lower = &rest_lower[after_open..];
            }
            out.push_str(rest);
            out
        };
        assert_eq!(
            remove_all(
                "<scr<script></script>ipt>alert(1)</script>ok",
                remove_script
            ),
            "ok"
        );
    }

    #[test]
    fn scalar_helpers_and_sorting() {
        assert_eq!(text(Some("  hi ")), "hi");
        assert_eq!(text(None), "");
        assert_eq!(count(Some(0.0)), Some(0.0));
        assert_eq!(count(Some(-1.0)), None);
        assert_eq!(count(Some(f64::INFINITY)), None);
        assert_eq!(count(None), None);
        assert_eq!(date_timestamp(Some("1970-01-01T00:00:00Z")), Some(0));
        assert_eq!(date_timestamp(Some("1970-01-02")), Some(86_400_000));
        assert_eq!(
            date_timestamp(Some("2026-01-10T02:00:00+02:00")),
            date_timestamp(Some("2026-01-10T00:00:00Z"))
        );
        assert_eq!(date_timestamp(Some("not a date")), None);
        assert_eq!(date_timestamp(None), None);
        assert_eq!(unix_timestamp(Some(2.5)), Some(2500.0));
        assert_eq!(unix_timestamp(Some(0.0)), None);
        let page: PlatformPage<String> = empty_page();
        assert_eq!(page.results.len(), 0);
        assert_eq!(page.continuation, None);
        let mut items = vec![("a", Some(1.0)), ("b", None), ("c", Some(3.0))];
        sort_newest_first(&mut items, |item| item.1);
        assert_eq!(
            items.iter().map(|item| item.0).collect::<Vec<_>>(),
            ["c", "a", "b"]
        );
    }
}
