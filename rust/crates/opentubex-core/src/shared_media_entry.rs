//! The playlist entry of media shared with the app, ported from
//! `src/renderer/helpers/sharedMediaEntry.js`.
//!
//! The caller owns the lookups and side effects: the RSS feed cache,
//! the history store, yt-dlp, abort signals, and building the entry
//! (`externalMediaPlaylistEntry`). This module ports the pure
//! decisions: which source wins, the URL/date normalization, and
//! the field fallbacks for each source. `web_url` reproduces the
//! common `new URL(value).href` normalization for http(s) URLs
//! (lowercased scheme/host, default port dropped, `/` for an empty
//! path); exotic URL spellings remain the caller's URL parser. There
//! is no JavaScript test file for this module, so the tests below
//! follow the branches of the source.

/// `webUrl`: the normalized href for http(s) URLs, empty otherwise.
pub fn web_url(value: Option<&str>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    let Some((scheme, rest)) = value.split_once("://") else {
        return String::new();
    };
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return String::new();
    }
    if rest.is_empty() || rest.contains(char::is_whitespace) {
        return String::new();
    }
    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, ""),
    };
    if authority.is_empty() {
        return String::new();
    }
    // Split a trailing :port; drop it when it is the scheme default.
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            (host, Some(port))
        }
        _ => (authority, None),
    };
    if host.is_empty() {
        return String::new();
    }
    let is_default_port = matches!(
        (scheme.as_str(), port),
        ("https", Some("443")) | ("http", Some("80"))
    );
    let authority = if is_default_port {
        host.to_ascii_lowercase()
    } else if let Some(port) = port {
        format!("{}:{port}", host.to_ascii_lowercase())
    } else {
        host.to_ascii_lowercase()
    };
    let tail = if tail.is_empty() {
        "/".to_string()
    } else if tail.starts_with('?') || tail.starts_with('#') {
        format!("/{tail}")
    } else {
        tail.to_string()
    };
    format!("{scheme}://{authority}{tail}")
}

/// Days since the Unix epoch for a civil date (Howard Hinnant's
/// algorithm), with the day allowed to overflow the month the way
/// `Date.parse` rolls 2023-02-30 over to March 2.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468 + (day - 1)
}

/// yt-dlp's `YYYYMMDD` date as epoch milliseconds at UTC midnight,
/// or `None` when it is not eight digits or not a real month/day
/// (`Date.parse` rejects month 00/13 and day 00/32, rolls day
/// overflow within 1..=31 into the next month).
pub fn yt_dlp_date(value: Option<&str>) -> Option<i64> {
    let value = value?;
    if value.len() != 8 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year: i64 = value[..4].parse().ok()?;
    let month: i64 = value[4..6].parse().ok()?;
    let day: i64 = value[6..].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400_000)
}

/// Whether the feed lookup takes only media files, not feed item
/// pages: shares only take media files, unless `feed_pages` is set
/// and the URL is not a platform channel.
pub fn feed_lookup_only_media_files(feed_pages: bool, is_platform_channel: bool) -> bool {
    !feed_pages || is_platform_channel
}

/// A history record counts when it has a title of its own (records
/// of positions saved before the history had titles take the address
/// as their title) and is not live.
pub fn history_record_usable(title: Option<&str>, video_id: &str, is_live: bool) -> bool {
    matches!(title, Some(title) if !title.is_empty() && title != video_id) && !is_live
}

/// The fields the caller hands `externalMediaPlaylistEntry`, already
/// resolved per source.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedMediaEntryFields {
    pub url: String,
    pub title: String,
    pub author: String,
    pub platform: Option<String>,
    pub channel_id: Option<String>,
    pub thumbnail: String,
    pub published: Option<i64>,
    pub duration: f64,
    pub view_count: Option<f64>,
    pub is_live: bool,
}

/// From a feed item: the feed's title wins over the item's author
/// when the feed has one.
pub fn entry_from_feed_item(
    url: &str,
    item_title: &str,
    feed_title: Option<&str>,
    item_author: &str,
    item_thumbnail: Option<&str>,
    item_published: Option<i64>,
    item_duration: f64,
) -> SharedMediaEntryFields {
    SharedMediaEntryFields {
        url: url.to_string(),
        title: item_title.to_string(),
        author: feed_title
            .filter(|title| !title.is_empty())
            .unwrap_or(item_author)
            .to_string(),
        platform: None,
        channel_id: None,
        thumbnail: web_url(item_thumbnail),
        published: item_published,
        duration: item_duration,
        view_count: None,
        is_live: false,
    }
}

/// From a history record, with the creator parsed from its author
/// id by the caller.
#[allow(clippy::too_many_arguments)] // mirrors the history record's fields
pub fn entry_from_history_record(
    url: &str,
    title: &str,
    author: &str,
    creator: Option<(String, String)>,
    thumbnail: Option<&str>,
    published: Option<i64>,
    length_seconds: f64,
    view_count: Option<f64>,
) -> SharedMediaEntryFields {
    let (platform, channel_id) = match creator {
        Some((platform, id)) => (Some(platform), Some(id)),
        None => (None, None),
    };
    SharedMediaEntryFields {
        url: url.to_string(),
        title: title.to_string(),
        author: author.to_string(),
        platform,
        channel_id,
        thumbnail: web_url(thumbnail),
        published,
        duration: length_seconds,
        view_count,
        is_live: false,
    }
}

/// What yt-dlp found, as the caller reports it. `timestamp` is
/// `info.externalMetadata?.timestamp` in seconds.
#[derive(Debug, Clone, Default)]
pub struct YtDlpInfo {
    pub title: String,
    pub channel: Option<String>,
    pub uploader: Option<String>,
    pub channel_url: Option<String>,
    pub uploader_url: Option<String>,
    pub thumbnail: Option<String>,
    pub timestamp: Option<f64>,
    pub upload_date: Option<String>,
    pub duration: Option<f64>,
    pub view_count: Option<f64>,
    pub is_live: bool,
    pub live_status: Option<String>,
}

/// The URL whose platform channel the caller looks up:
/// `info.channel ? info.channelUrl : info.uploaderUrl`, normalized.
pub fn yt_dlp_channel_lookup_url(info: &YtDlpInfo) -> String {
    let raw = if info.channel.as_deref().is_some_and(|c| !c.is_empty()) {
        info.channel_url.as_deref()
    } else {
        info.uploader_url.as_deref()
    };
    web_url(raw)
}

/// From yt-dlp info, with the platform channel the caller found for
/// `yt_dlp_channel_lookup_url`. A null entry for live streams is the
/// caller's `externalMediaPlaylistEntry` decision; `is_live` here
/// follows `info.isLive === true || liveStatus is is_live/is_upcoming`.
pub fn entry_from_yt_dlp(
    url: &str,
    info: &YtDlpInfo,
    channel: Option<(String, String)>,
) -> SharedMediaEntryFields {
    let (platform, channel_id) = match channel {
        Some((platform, id)) => (Some(platform), Some(id)),
        None => (None, None),
    };
    let published = match info.timestamp {
        Some(timestamp) if timestamp.is_finite() => Some((timestamp * 1000.0) as i64),
        _ => yt_dlp_date(info.upload_date.as_deref()),
    };
    SharedMediaEntryFields {
        url: url.to_string(),
        title: info.title.clone(),
        author: info
            .channel
            .clone()
            .filter(|channel| !channel.is_empty())
            .or_else(|| {
                info.uploader
                    .clone()
                    .filter(|uploader| !uploader.is_empty())
            })
            .unwrap_or_default(),
        platform,
        channel_id,
        thumbnail: web_url(info.thumbnail.as_deref()),
        published,
        duration: info.duration.unwrap_or(0.0),
        view_count: info.view_count,
        is_live: info.is_live
            || matches!(
                info.live_status.as_deref(),
                Some("is_live") | Some("is_upcoming")
            ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_url_normalizes_and_rejects() {
        assert_eq!(web_url(Some("HTTPS://Example.COM")), "https://example.com/");
        assert_eq!(
            web_url(Some("https://example.com:443/x")),
            "https://example.com/x"
        );
        assert_eq!(
            web_url(Some("http://example.com:80")),
            "http://example.com/"
        );
        assert_eq!(
            web_url(Some("https://example.com:8443/x?y=1")),
            "https://example.com:8443/x?y=1"
        );
        assert_eq!(
            web_url(Some("https://example.com?q=1")),
            "https://example.com/?q=1"
        );
        assert_eq!(web_url(Some("ftp://example.com/x")), "");
        assert_eq!(web_url(Some("not a url")), "");
        assert_eq!(web_url(Some("")), "");
        assert_eq!(web_url(None), "");
    }

    #[test]
    fn yt_dlp_dates() {
        assert_eq!(yt_dlp_date(Some("19700101")), Some(0));
        assert_eq!(yt_dlp_date(Some("20240115")), Some(1_705_276_800_000));
        // Day overflow rolls over, as Date.parse does.
        assert_eq!(yt_dlp_date(Some("20230230")), yt_dlp_date(Some("20230302")));
        assert_eq!(yt_dlp_date(Some("20231301")), None);
        assert_eq!(yt_dlp_date(Some("20230010")), None);
        assert_eq!(yt_dlp_date(Some("20230100")), None);
        assert_eq!(yt_dlp_date(Some("20230132")), None);
        assert_eq!(yt_dlp_date(Some("2023-01-01")), None);
        assert_eq!(yt_dlp_date(Some("2023011")), None);
        assert_eq!(yt_dlp_date(None), None);
    }

    #[test]
    fn feed_lookup_scope() {
        assert!(feed_lookup_only_media_files(false, false));
        assert!(feed_lookup_only_media_files(false, true));
        assert!(!feed_lookup_only_media_files(true, false));
        assert!(feed_lookup_only_media_files(true, true));
    }

    #[test]
    fn history_record_rules() {
        assert!(history_record_usable(Some("Title"), "vid", false));
        assert!(!history_record_usable(Some("vid"), "vid", false));
        assert!(!history_record_usable(Some(""), "vid", false));
        assert!(!history_record_usable(None, "vid", false));
        assert!(!history_record_usable(Some("Title"), "vid", true));
    }

    #[test]
    fn feed_entry_author_fallback() {
        let entry = entry_from_feed_item(
            "https://example.com/v",
            "Item",
            Some("Feed"),
            "Author",
            Some("https://img.example/t.jpg"),
            Some(123),
            60.0,
        );
        assert_eq!(entry.author, "Feed");
        assert_eq!(entry.thumbnail, "https://img.example/t.jpg");
        let entry = entry_from_feed_item("u", "Item", Some(""), "Author", None, None, 0.0);
        assert_eq!(entry.author, "Author");
        assert_eq!(entry.thumbnail, "");
        let entry = entry_from_feed_item("u", "Item", None, "Author", None, None, 0.0);
        assert_eq!(entry.author, "Author");
    }

    #[test]
    fn yt_dlp_entry_fallbacks() {
        let info = YtDlpInfo {
            title: "Video".to_string(),
            uploader: Some("Uploader".to_string()),
            uploader_url: Some("https://example.com/@up".to_string()),
            upload_date: Some("20240115".to_string()),
            live_status: Some("is_upcoming".to_string()),
            ..YtDlpInfo::default()
        };
        assert_eq!(yt_dlp_channel_lookup_url(&info), "https://example.com/@up");
        let entry = entry_from_yt_dlp("https://example.com/v", &info, None);
        assert_eq!(entry.author, "Uploader");
        assert_eq!(entry.published, Some(1_705_276_800_000));
        assert_eq!(entry.duration, 0.0);
        assert!(entry.is_live);

        let info = YtDlpInfo {
            title: "Video".to_string(),
            channel: Some("Channel".to_string()),
            channel_url: Some("https://example.com/@ch".to_string()),
            timestamp: Some(1_705_276_800.0),
            duration: Some(42.0),
            view_count: Some(7.0),
            ..YtDlpInfo::default()
        };
        assert_eq!(yt_dlp_channel_lookup_url(&info), "https://example.com/@ch");
        let entry = entry_from_yt_dlp(
            "u",
            &info,
            Some(("peertube".to_string(), "chan".to_string())),
        );
        assert_eq!(entry.author, "Channel");
        assert_eq!(entry.published, Some(1_705_276_800_000));
        assert_eq!(entry.platform.as_deref(), Some("peertube"));
        assert!(!entry.is_live);

        // A non-finite timestamp falls back to the upload date.
        let info = YtDlpInfo {
            timestamp: Some(f64::NAN),
            upload_date: Some("19700102".to_string()),
            ..YtDlpInfo::default()
        };
        assert_eq!(
            entry_from_yt_dlp("u", &info, None).published,
            Some(86_400_000)
        );
        assert_eq!(entry_from_yt_dlp("u", &info, None).author, "");
    }
}
