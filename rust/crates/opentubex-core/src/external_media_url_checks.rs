//! Port of `src/renderer/helpers/externalMediaUrlChecks.js`, with its two
//! small helpers inlined: `isYtDlpMediaUrl` from `src/ytDlpMediaUrl.js` and
//! `isYouTubeHostname` from `src/youTubeHostname.js`.
//! The unit tests below mirror the check cases in
//! `tests/unit/external-media-url.test.mjs` (the platform channel route in
//! `externalMediaUrl.js` is not part of this module).

/// The parts of a parsed URL these checks read. Parsing is deliberately the
/// small subset of the WHATWG URL parser the checks rely on: an `http:` or
/// `https:` scheme, an authority without credentials, and a path.
struct ParsedUrl<'a> {
    protocol: &'a str,
    hostname: String,
    /// Empty when absent or the scheme's default port, as `URL.port` is.
    port: &'a str,
    pathname: &'a str,
}

fn parse_url(value: &str) -> Option<ParsedUrl<'_>> {
    let (protocol, rest) = value.split_once(':')?;
    if protocol != "http" && protocol != "https" {
        return None;
    }
    let rest = rest.strip_prefix("//").unwrap_or(rest);
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let (hostname, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            (host, port)
        }
        _ => (authority, ""),
    };
    if hostname.is_empty() {
        return None;
    }
    let default_port = if protocol == "https" { "443" } else { "80" };
    let pathname = if tail.starts_with('/') {
        &tail[..tail.find(['?', '#']).unwrap_or(tail.len())]
    } else {
        "/"
    };
    Some(ParsedUrl {
        protocol,
        hostname: hostname.to_ascii_lowercase(),
        port: if port == default_port { "" } else { port },
        pathname,
    })
}

/// Whether a URL hostname belongs to YouTube.
fn is_youtube_hostname(hostname: &str) -> bool {
    let hostname = hostname.to_ascii_lowercase();
    let hostname = hostname.strip_suffix('.').unwrap_or(&hostname);
    hostname == "youtu.be"
        || hostname == "youtube.com"
        || hostname.ends_with(".youtube.com")
        || hostname == "youtube-nocookie.com"
        || hostname.ends_with(".youtube-nocookie.com")
}

/// URLs entered in the search bar may be handed to yt-dlp for media
/// extraction. Keep this limited to web URLs, with no embedded credentials.
pub fn is_external_media_url(value: &str) -> bool {
    // JavaScript measures `length` in UTF-16 code units.
    if value.encode_utf16().count() > 8192 || value.chars().any(char::is_whitespace) {
        return false;
    }
    parse_url(value).is_some()
}

pub fn is_youtube_media_url(value: &str) -> bool {
    if !is_external_media_url(value) {
        return false;
    }
    parse_url(value).is_some_and(|url| is_youtube_hostname(&url.hostname))
}

/// Keep YouTube and the selected Invidious instance on their existing routes.
/// Other sites go straight to yt-dlp before the YouTube path parser can
/// mistake e.g. `vimeo.com/12345` for a channel.
pub fn should_open_external_media_url(value: &str, invidious_instance_url: &str) -> bool {
    if !is_external_media_url(value) {
        return false;
    }
    let Some(url) = parse_url(value) else {
        return false;
    };
    let hostname = url.hostname.strip_suffix('.').unwrap_or(&url.hostname);
    if is_youtube_hostname(hostname) || hostname == "redirect.invidious.io" {
        return false;
    }

    // No configured instance parses to `None` and is skipped, as the
    // JavaScript `try`/`catch` around `new URL` does.
    if let Some(instance) = parse_url(invidious_instance_url) {
        let instance_host = instance
            .hostname
            .strip_suffix('.')
            .unwrap_or(&instance.hostname)
            .to_owned();
        let instance_path = instance
            .pathname
            .strip_suffix('/')
            .unwrap_or(instance.pathname);
        if url.protocol == instance.protocol
            && hostname == instance_host
            && url.port == instance.port
            && (url.pathname == instance_path
                || url
                    .pathname
                    .strip_prefix(instance_path)
                    .is_some_and(|rest| rest.starts_with('/')))
        {
            return false;
        }
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/external-media-url.test.mjs.
    #[test]
    fn accepts_only_web_media_urls_without_embedded_credentials() {
        assert!(is_external_media_url("https://example.org/video"));
        assert!(is_external_media_url("http://example.org/video"));
        assert!(!is_external_media_url("file:///tmp/video.mp4"));
        assert!(!is_external_media_url(
            "https://user:secret@example.org/video"
        ));
        assert!(!is_external_media_url("a search query"));
    }

    #[test]
    fn sends_external_video_paths_to_yt_dlp_before_youtube_channel_parsing() {
        assert!(should_open_external_media_url(
            "https://vimeo.com/12345",
            ""
        ));
        assert!(!should_open_external_media_url(
            "https://www.youtube.com/watch?v=abcdefghijk",
            ""
        ));
        assert!(!should_open_external_media_url(
            "https://www.youtube.com./watch?v=abcdefghijk",
            ""
        ));
        assert!(!should_open_external_media_url(
            "https://invidious.example/watch?v=abcdefghijk",
            "https://invidious.example"
        ));
        assert!(should_open_external_media_url(
            "https://invidious.example/other/video",
            "https://invidious.example/base"
        ));
        assert!(!should_open_external_media_url(
            "https://invidious.example/base/video",
            "https://invidious.example/base"
        ));
        assert!(should_open_external_media_url(
            "https://invidious.example:8443/base/video",
            "https://invidious.example/base"
        ));
    }

    #[test]
    fn identifies_youtube_download_urls_without_matching_unrelated_hosts() {
        assert!(is_youtube_media_url(
            "https://www.youtube.com/watch?v=abcdefghijk"
        ));
        assert!(is_youtube_media_url("https://youtu.be/abcdefghijk"));
        assert!(!is_youtube_media_url(
            "https://youtube.com.evil.test/watch?v=abcdefghijk"
        ));
        assert!(!is_youtube_media_url("https://vimeo.com/12345"));
    }
}
