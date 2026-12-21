//! Port of `src/renderer/views/Channel/channel-about-links.js`.
//! The unit tests mirror `tests/unit/channel-about-links.test.mjs`.
//!
//! Without a URL dependency this carries a small parser for the
//! WHATWG URL behavior the module relies on: scheme and host
//! lowercasing, default-port removal, and an empty path becoming
//! `/`. It does not do IDNA/punycode, credentials, dot segments, or
//! percent-encoding of the path; channel About links are ordinary
//! `http(s)` URLs, where it matches the original.
//!
//! The caller resolves the original's fallbacks before calling:
//! `primary_links ?? metadata.links`, each link's
//! `endpoint ?? link.endpoint` (whose `toURL()` result is
//! `endpoint_url`), `title.text`, and `icon ?? favicon`.

/// One channel About link as far as this module reads it. `None`
/// mirrors a missing title, endpoint, or icon URL.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChannelAboutLinkInput<'a> {
    pub title: Option<&'a str>,
    pub endpoint_url: Option<&'a str>,
    pub icons: &'a [ChannelAboutIcon<'a>],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChannelAboutIcon<'a> {
    pub width: u32,
    pub url: Option<&'a str>,
}

/// A channel About link that survived validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelAboutLink {
    pub title: String,
    pub url: String,
    pub icon_url: Option<String>,
}

pub fn get_channel_about_links(links: &[ChannelAboutLinkInput]) -> Vec<ChannelAboutLink> {
    links
        .iter()
        .filter_map(|link| {
            let url = external_url(link.endpoint_url)?;
            let title = link.title.filter(|title| !title.is_empty())?;
            Some(ChannelAboutLink {
                title: title.to_string(),
                url,
                icon_url: proxied_favicon_url(link.icons),
            })
        })
        .collect()
}

fn external_url(raw_url: Option<&str>) -> Option<String> {
    let raw_url = raw_url.filter(|url| !url.is_empty())?;
    let mut url = parse_url(raw_url)?;

    if (url.host == "youtube.com" || url.host == "www.youtube.com") && url.path == "/redirect" {
        let target = query_parameter(url.query.as_deref(), "q")?;
        // YouTube redirects can point to a bare domain, such as `example.org/shop`
        let target = if is_schemeless_domain_url(&target) {
            format!("https://{}", target.trim_start_matches("//"))
        } else {
            target
        };
        url = parse_url(&target)?;
    }

    (url.scheme == "http" || url.scheme == "https").then(|| url.href())
}

fn proxied_favicon_url(icons: &[ChannelAboutIcon]) -> Option<String> {
    let raw_url = icons
        .iter()
        .find(|icon| icon.width >= 32)
        .or_else(|| icons.last())?
        .url
        .filter(|url| !url.is_empty())?;
    let url = parse_url(raw_url)?;
    let host_digits = url
        .host
        .strip_prefix("encrypted-tbn")?
        .strip_suffix(".gstatic.com")?;
    if url.scheme != "https"
        || host_digits.is_empty()
        || !host_digits.bytes().all(|byte| byte.is_ascii_digit())
        || url.path != "/favicon-tbn"
    {
        return None;
    }
    Some(url.href())
}

/// `^(?:\/\/)?[^./?#:@\s]+(?:\.[^./?#:@\s]+)+(?::\d+)?(?:[/?#]|$)`
fn is_schemeless_domain_url(target: &str) -> bool {
    let rest = target.strip_prefix("//").unwrap_or(target);
    let host_end = rest.find(['/', '?', '#', ':']).unwrap_or(rest.len());
    let (host, after_host) = rest.split_at(host_end);
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2
        || labels.iter().any(|label| {
            label.is_empty()
                || label
                    .chars()
                    .any(|c| matches!(c, '/' | '?' | '#' | ':' | '@') || c.is_whitespace())
        })
    {
        return false;
    }
    if let Some(port) = after_host.strip_prefix(':') {
        let port_end = port.find(['/', '?', '#']).unwrap_or(port.len());
        let (port, _) = port.split_at(port_end);
        return !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit());
    }
    true
}

struct ParsedUrl {
    scheme: String,
    host: String,
    port: Option<u16>,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

impl ParsedUrl {
    fn href(&self) -> String {
        let mut href = format!("{}://{}", self.scheme, self.host);
        if let Some(port) = self.port {
            href.push_str(&format!(":{port}"));
        }
        href.push_str(&self.path);
        if let Some(query) = &self.query {
            href.push('?');
            href.push_str(query);
        }
        if let Some(fragment) = &self.fragment {
            href.push('#');
            href.push_str(fragment);
        }
        href
    }
}

fn parse_url(raw: &str) -> Option<ParsedUrl> {
    let raw = raw.trim();
    if raw.is_empty() || raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (scheme, rest) = raw.split_once(':')?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    // Only authority URLs carry a host and path here; anything else
    // (mailto:, javascript:, ...) is rejected by the callers anyway.
    let rest = rest.strip_prefix("//")?;
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => {
            let port: u16 = port.parse().ok()?;
            let is_default = (scheme == "http" && port == 80) || (scheme == "https" && port == 443);
            (host, (!is_default).then_some(port))
        }
        None => (authority, None),
    };
    if host.is_empty() {
        return None;
    }

    let (tail, fragment) = match tail.split_once('#') {
        Some((tail, fragment)) => (tail, Some(fragment.to_string())),
        None => (tail, None),
    };
    let (path, query) = match tail.split_once('?') {
        Some((path, query)) => (path, Some(query.to_string())),
        None => (tail, None),
    };

    Some(ParsedUrl {
        scheme,
        host: host.to_ascii_lowercase(),
        port,
        path: if path.is_empty() {
            "/".into()
        } else {
            path.into()
        },
        query,
        fragment,
    })
}

/// `URLSearchParams.get`: the first value for `name`, percent-decoded
/// with `+` as a space.
fn query_parameter(query: Option<&str>, name: &str) -> Option<String> {
    query?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (percent_decode(key) == name).then(|| percent_decode(value))
    })
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => decoded.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| (byte as char).to_digit(16).map(|digit| digit as u8);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push(high * 16 + low);
                        index += 2;
                    }
                    _ => decoded.push(b'%'),
                }
            }
            byte => decoded.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link<'a>(
        title: &'a str,
        url: &'a str,
        icons: &'a [ChannelAboutIcon<'a>],
    ) -> ChannelAboutLinkInput<'a> {
        ChannelAboutLinkInput {
            title: Some(title),
            endpoint_url: Some(url),
            icons,
        }
    }

    fn expected(title: &str, url: &str, icon_url: Option<&str>) -> ChannelAboutLink {
        ChannelAboutLink {
            title: title.into(),
            url: url.into(),
            icon_url: icon_url.map(Into::into),
        }
    }

    // Mirrors tests/unit/channel-about-links.test.mjs.
    #[test]
    fn channel_about_links_use_their_destination_instead_of_the_youtube_redirect() {
        let icons = [
            ChannelAboutIcon {
                width: 16,
                url: Some("https://encrypted-tbn1.gstatic.com/favicon-tbn?q=small"),
            },
            ChannelAboutIcon {
                width: 32,
                url: Some("https://encrypted-tbn1.gstatic.com/favicon-tbn?q=icon"),
            },
        ];
        let direct_icon = [ChannelAboutIcon {
            width: 32,
            url: Some("https://example.org/favicon.ico"),
        }];
        let links = [
            link(
                "Website",
                "https://www.youtube.com/redirect?event=channel_description&q=https%3A%2F%2Fexample.org%2F",
                &icons,
            ),
            link("Direct icon", "https://example.org/icon", &direct_icon),
            link("Email", "mailto:hello@example.org", &[]),
            link(
                "Broken",
                "https://www.youtube.com/redirect?event=channel_description",
                &[],
            ),
        ];

        assert_eq!(
            get_channel_about_links(&links),
            [
                expected(
                    "Website",
                    "https://example.org/",
                    Some("https://encrypted-tbn1.gstatic.com/favicon-tbn?q=icon"),
                ),
                expected("Direct icon", "https://example.org/icon", None),
            ]
        );
    }

    #[test]
    fn channel_about_links_support_the_full_metadata_response() {
        let icons = [ChannelAboutIcon {
            width: 24,
            url: Some("https://encrypted-tbn2.gstatic.com/favicon-tbn?q=community"),
        }];
        let links = [link("Community", "https://example.org/community", &icons)];

        assert_eq!(
            get_channel_about_links(&links),
            [expected(
                "Community",
                "https://example.org/community",
                Some("https://encrypted-tbn2.gstatic.com/favicon-tbn?q=community"),
            )]
        );
    }

    #[test]
    fn channel_about_links_accept_redirect_destinations_without_a_scheme() {
        let links = [
            link(
                "Shop",
                "https://www.youtube.com/redirect?event=channel_description&q=example.org%2Fshop",
                &[],
            ),
            link(
                "Relative",
                "https://www.youtube.com/redirect?event=channel_description&q=%2Fshop",
                &[],
            ),
        ];

        assert_eq!(
            get_channel_about_links(&links),
            [expected("Shop", "https://example.org/shop", None)]
        );
    }
}
