//! Platform response normalization, ported from `src/platforms/normalize.js`.
//!
//! Caller boundary: values that are not of the expected JavaScript type are
//! passed as `None`, `remove_all` takes the caller's pattern removal as a
//! closure (there is no regex engine here), and `date_timestamp` parses the
//! ISO 8601 forms platform responses use instead of the whole of
//! `Date.parse`; a date-time without an offset is read as UTC, where
//! JavaScript would read it as local time. URL parsing covers the
//! `http`/`https` addresses these helpers accept, with WHATWG normalization
//! of the scheme and host case, default ports, and spaces.
//! The `https_url`, `site_url`, `decode_entities`, and `remove_all` tests
//! mirror `tests/unit/platform-normalize.test.mjs`; the rest follow the
//! branches of the source.

/// The trimmed string, or empty for other values.
pub fn text(value: Option<&str>) -> &str {
    value.map_or("", str::trim)
}

/// The value if it is a finite number that isn't negative.
pub fn count(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite() && *value >= 0.0)
}

/// Milliseconds since 1970 for a date string, such as an ISO 8601 one.
pub fn date_timestamp(value: Option<&str>) -> Option<i64> {
    let value = value?.trim();
    let (date, time) = match value.split_once(['T', ' ']) {
        Some((date, time)) => (date, Some(time)),
        None => (value, None),
    };
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut ms = days_from_civil(year, month, day) * 86_400_000;
    if let Some(time) = time {
        let (time, offset_ms) = split_offset(time)?;
        let mut parts = time.split(':');
        let hour: i64 = parts.next()?.parse().ok()?;
        let minute: i64 = parts.next()?.parse().ok()?;
        let (second, fraction_ms) = match parts.next() {
            Some(second) => match second.split_once('.') {
                Some((second, fraction)) => {
                    let fraction: String = fraction.chars().chain("000".chars()).take(3).collect();
                    (second.parse().ok()?, fraction.parse::<i64>().ok()?)
                }
                None => (second.parse().ok()?, 0),
            },
            None => (0, 0),
        };
        if parts.next().is_some() || hour > 23 || minute > 59 || second > 59 {
            return None;
        }
        ms += ((hour * 60 + minute) * 60 + second) * 1000 + fraction_ms - offset_ms;
    }
    Some(ms)
}

/// Splits a trailing `Z` or `±HH:MM`/`±HHMM`/`±HH` offset off a time,
/// returning the time and the offset in milliseconds east of UTC.
fn split_offset(time: &str) -> Option<(&str, i64)> {
    if let Some(time) = time.strip_suffix(['Z', 'z']) {
        return Some((time, 0));
    }
    let sign_at = time.rfind(['+', '-'])?;
    let (time, offset) = time.split_at(sign_at);
    let sign = if offset.starts_with('-') { -1 } else { 1 };
    let digits: String = offset[1..].chars().filter(|c| *c != ':').collect();
    if digits.is_empty() || digits.len() > 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let padded = format!("{digits:0<4}");
    let hours: i64 = padded[..2].parse().ok()?;
    let minutes: i64 = padded[2..].parse().ok()?;
    Some((time, sign * (hours * 60 + minutes) * 60_000))
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Milliseconds since 1970 for seconds since 1970.
pub fn unix_timestamp(value: Option<f64>) -> Option<f64> {
    value
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| value * 1000.0)
}

/// One page of platform results, as `emptyPage` returns it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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

/// A parsed `http`/`https` address, normalized as `new URL` normalizes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub href: String,
    pub protocol: String,
    pub hostname: String,
    pub pathname: String,
    /// The non-default port, empty when absent or the scheme's default.
    pub port: String,
    pub username: String,
    pub password: String,
}

fn parse_url(value: &str) -> Option<Url> {
    // WHATWG URL parsing trims leading and trailing C0 controls and spaces
    // and removes every tab and newline.
    let cleaned: String = value
        .trim_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let (scheme, rest) = cleaned.split_once("://")?;
    let protocol = format!("{}:", scheme.to_ascii_lowercase());
    if protocol != "https:" && protocol != "http:" {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    let (userinfo, host_port) = match authority.rsplit_once('@') {
        Some((userinfo, host_port)) => (userinfo, host_port),
        None => ("", authority),
    };
    let (username, password) = match userinfo.split_once(':') {
        Some((username, password)) => (username, password),
        None => (userinfo, ""),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            (host, port)
        }
        _ => (host_port, ""),
    };
    let hostname = host.to_ascii_lowercase();
    if hostname.is_empty() || hostname.contains([' ', '#', '/', '?', '@', '[', ']']) {
        return None;
    }
    let default_port = if protocol == "https:" { "443" } else { "80" };
    let port = if port == default_port { "" } else { port };
    let (path, suffix) = match tail.find(['?', '#']) {
        Some(at) => tail.split_at(at),
        None => (tail, ""),
    };
    let pathname = if path.is_empty() { "/" } else { path };
    let encode = |part: &str| part.replace(' ', "%20");
    let userinfo_part = if userinfo.is_empty() {
        String::new()
    } else {
        format!("{userinfo}@")
    };
    let port_part = if port.is_empty() {
        String::new()
    } else {
        format!(":{port}")
    };
    let href = format!(
        "{protocol}//{userinfo_part}{hostname}{port_part}{}{}",
        encode(pathname),
        encode(suffix)
    );
    Some(Url {
        href,
        protocol,
        hostname,
        pathname: encode(pathname),
        port: port.to_string(),
        username: username.to_string(),
        password: password.to_string(),
    })
}

/// Images and pages that platforms link to. Credentials in them would reach
/// other sites, so such addresses are left out like other invalid ones.
/// Returns the normalized address, or empty for other values.
pub fn https_url(value: Option<&str>) -> String {
    match value.and_then(parse_url) {
        Some(url)
            if url.protocol == "https:" && url.username.is_empty() && url.password.is_empty() =>
        {
            url.href
        }
        _ => String::new(),
    }
}

/// A page of a platform's site that a user entered. Other ports and addresses
/// with credentials aren't the platform's pages. `is_site_host` says whether
/// a lowercase hostname is one of the site's; `bare_host` also takes
/// addresses without a scheme, such as `example.com/name`.
pub fn site_url(
    input: Option<&str>,
    is_site_host: impl Fn(&str) -> bool,
    bare_host: bool,
) -> Option<Url> {
    let value = input?.trim();
    let has_scheme = {
        let mut chars = value.chars();
        chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && value.split("://").next().is_some_and(|scheme| {
                value[scheme.len()..].starts_with("://")
                    && scheme
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            })
    };
    let value = if bare_host && !has_scheme {
        format!("https://{value}")
    } else {
        value.to_string()
    };
    let url = parse_url(&value)?;
    (url.port.is_empty()
        && url.username.is_empty()
        && url.password.is_empty()
        && is_site_host(&url.hostname))
    .then_some(url)
}

/// `site_url` with the site's hostnames in lowercase.
pub fn site_url_in_hosts(input: Option<&str>, hosts: &[&str], bare_host: bool) -> Option<Url> {
    site_url(input, |hostname| hosts.contains(&hostname), bare_host)
}

const NAMED_ENTITIES: [(&str, &str); 6] = [
    ("amp", "&"),
    ("lt", "<"),
    ("gt", ">"),
    ("quot", "\""),
    ("apos", "'"),
    ("nbsp", "\u{a0}"),
];

/// Decodes the character references of HTML text. Text that only looks like
/// one, such as a lone `&`, stays as it is.
pub fn decode_entities(value: &str) -> String {
    let mut decoded = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        decoded.push_str(&rest[..at]);
        let entity = &rest[at..];
        match decode_entity(entity) {
            Some((replacement, length)) => {
                decoded.push_str(&replacement);
                rest = &entity[length..];
            }
            None => {
                decoded.push('&');
                rest = &entity[1..];
            }
        }
    }
    decoded.push_str(rest);
    decoded
}

/// One `&...;` reference at the start of `entity`, as its replacement and
/// byte length, following `&(?:#(\d{1,7})|#x([\da-f]{1,6})|([a-z]{2,6}));`.
fn decode_entity(entity: &str) -> Option<(String, usize)> {
    let body = entity.strip_prefix('&')?;
    let (reference, length) = if let Some(numeric) = body.strip_prefix('#') {
        let (digits, radix, max) = match numeric.strip_prefix(['x', 'X']) {
            Some(hex) => (hex, 16, 6),
            None => (numeric, 10, 7),
        };
        let count = digits
            .chars()
            .take_while(|c| c.is_digit(radix))
            .take(max)
            .count();
        if count == 0 || !digits[count..].starts_with(';') {
            return None;
        }
        let code = u32::from_str_radix(&digits[..count], radix).ok()?;
        let replacement = (code > 0)
            .then(|| char::from_u32(code))
            .flatten()
            .map_or_else(
                || entity[..entity.len() - digits[count..].len() + 1].to_string(),
                |c| c.to_string(),
            );
        (replacement, entity.len() - digits[count..].len() + 1)
    } else {
        let count = body
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .take(6)
            .count();
        if count < 2 || !body[count..].starts_with(';') {
            return None;
        }
        let name = &body[..count];
        let replacement = NAMED_ENTITIES
            .iter()
            .find(|(named, _)| *named == name)
            .map_or_else(
                || entity[..count + 2].to_string(),
                |(_, value)| value.to_string(),
            );
        (replacement, count + 2)
    };
    Some((reference, length))
}

/// Removes the matches of the caller's pattern until none is left, since
/// removing one can join the parts of another, as with `<scr<script>ipt>`.
pub fn remove_all(value: &str, remove_pattern: impl Fn(&str) -> String) -> String {
    let mut content = value.to_string();
    loop {
        let previous = content.clone();
        content = remove_pattern(&content);
        if content == previous {
            return content;
        }
    }
}

/// Sorts items newest first, in place, the undated ones last. `published`
/// reads an item's publication time in milliseconds since 1970.
pub fn sort_newest_first<T>(items: &mut [T], published: impl Fn(&T) -> Option<f64>) {
    items.sort_by(|a, b| {
        let a = published(a).unwrap_or(f64::NEG_INFINITY);
        let b = published(b).unwrap_or(f64::NEG_INFINITY);
        // A NaN difference, as between two undated items, counts as equal.
        b.partial_cmp(&a).unwrap_or(std::cmp::Ordering::Equal)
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
            site_url_in_hosts(Some(" https://WWW.Example.test:443/name "), &hosts, false)
                .map(|url| url.pathname),
            Some("/name".to_string())
        );
        assert_eq!(
            site_url_in_hosts(Some("http://example.test/name"), &hosts, false)
                .map(|url| url.pathname),
            Some("/name".to_string())
        );
        assert_eq!(
            site_url_in_hosts(Some("example.test/name"), &hosts, true).map(|url| url.pathname),
            Some("/name".to_string())
        );
        assert_eq!(
            site_url_in_hosts(Some("example.test/name"), &hosts, false),
            None
        );
        for input in [
            "https://example.test:8443/name",
            "https://user:pass@example.test/name",
            "ftp://example.test/name",
            "https://example.test.other.test/name",
        ] {
            assert_eq!(
                site_url_in_hosts(Some(input), &hosts, true),
                None,
                "{input}"
            );
        }
        assert_eq!(
            site_url(
                Some("https://any.example.test/name"),
                |hostname| hostname.ends_with(".example.test"),
                false
            )
            .map(|url| url.hostname),
            Some("any.example.test".to_string())
        );
    }

    #[test]
    fn decodes_character_references_and_removes_joined_tags() {
        assert_eq!(
            decode_entities("Tom &amp; Jerry &#39;&#x1F600;&apos; &copy; & &#xD800;"),
            "Tom & Jerry '\u{1f600}' &copy; & &#xD800;"
        );
        // The JavaScript test's /<(script)\b[\s\S]*?<\/\1\s*>/gi removal.
        let remove_script = |value: &str| {
            let lower = value.to_ascii_lowercase();
            match (lower.find("<script"), lower.find("</script>")) {
                (Some(start), Some(end)) if end > start => {
                    format!("{}{}", &value[..start], &value[end + "</script>".len()..])
                }
                _ => value.to_string(),
            }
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
    fn reads_plain_values_and_leaves_other_types_out() {
        assert_eq!(text(Some("  name ")), "name");
        assert_eq!(text(None), "");
        assert_eq!(count(Some(3.0)), Some(3.0));
        assert_eq!(count(Some(0.0)), Some(0.0));
        assert_eq!(count(Some(-1.0)), None);
        assert_eq!(count(Some(f64::INFINITY)), None);
        assert_eq!(count(None), None);
        assert_eq!(unix_timestamp(Some(2.0)), Some(2000.0));
        assert_eq!(unix_timestamp(Some(0.0)), None);
        assert_eq!(unix_timestamp(None), None);
        assert_eq!(empty_page::<u8>().results, Vec::<u8>::new());
        assert_eq!(empty_page::<u8>().continuation, None);
    }

    #[test]
    fn parses_iso_dates_to_milliseconds() {
        assert_eq!(date_timestamp(Some("1970-01-01")), Some(0));
        assert_eq!(
            date_timestamp(Some("1970-01-02T00:00:00Z")),
            Some(86_400_000)
        );
        assert_eq!(date_timestamp(Some("1970-01-01T01:00:00+01:00")), Some(0));
        assert_eq!(date_timestamp(Some("1970-01-01T00:00:00.500Z")), Some(500));
        assert_eq!(date_timestamp(Some("not a date")), None);
        assert_eq!(date_timestamp(None), None);
    }

    #[test]
    fn sorts_newest_first_with_undated_last() {
        let mut items = vec![("old", Some(1.0)), ("undated", None), ("new", Some(3.0))];
        sort_newest_first(&mut items, |item| item.1);
        assert_eq!(
            items.iter().map(|item| item.0).collect::<Vec<_>>(),
            ["new", "old", "undated"]
        );
    }
}
