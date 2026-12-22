//! Port of `src/renderer/helpers/api/background-feed-parser.js`.
//!
//! Caller boundary: the actual parsing (RSS, local, and Invidious
//! parsers, ported separately), fetching watch pages, abort signals,
//! and the concurrency-limited map stay with the caller. This module
//! only decides which parser a payload goes to, which entries get
//! marked or enriched, and the watch-page URL enrichment reads. The
//! caller computes `premiere_candidate` with
//! `is_rss_upcoming_premiere_candidate` from the `premiere` port.
//! Tests mirror the `parseBackgroundFeed` / `parseAndEnrichBackgroundFeed`
//! cases in `tests/unit/subscription-background.test.mjs` that this
//! decision layer decides; the parsers' own output is tested there
//! against their own ports.

/// The language local API responses are in unless the caller says
/// otherwise: the source's `language = 'en'` default.
pub const DEFAULT_LANGUAGE: &str = "en";

/// The local parsers are created with `shouldHideMembersOnly` always
/// false here: entries are preserved, and the receiving UI applies
/// its current authentication policy.
pub const LOCAL_SHOULD_HIDE_MEMBERS_ONLY: bool = false;

/// How many RSS entries enrichment looks up at once:
/// `mapConcurrently(entries, 3, ...)`.
pub const RSS_ENRICHMENT_CONCURRENCY: usize = 3;

/// Which parser `parseBackgroundFeed` hands a payload to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundFeedParser {
    Rss,
    Local,
    Invidious,
}

/// The parser for a payload's `backgroundFormat`: exactly `rss` is
/// RSS, anything starting with `local` (such as `localPlaylist`) is
/// the local API, and everything else, including a missing format,
/// is Invidious.
pub fn background_feed_parser(background_format: Option<&str>) -> BackgroundFeedParser {
    match background_format {
        Some("rss") => BackgroundFeedParser::Rss,
        Some(format) if format.starts_with("local") => BackgroundFeedParser::Local,
        _ => BackgroundFeedParser::Invidious,
    }
}

/// Whether parsed entries are marked `isShort = true`: only the
/// `shorts` feed type.
pub fn marks_entries_as_shorts(feed_type: &str) -> bool {
    feed_type == "shorts"
}

/// Whether Shorts entries get their publication dates enriched from
/// watch pages: local Shorts only, because the app replaces its
/// saved Shorts with these entries and the worker's own dates are
/// lost on restart, so every entry is dated, not only new ones.
pub fn enriches_short_publication_dates(feed_type: &str, background_format: Option<&str>) -> bool {
    feed_type == "shorts" && background_format.is_some_and(|format| format.starts_with("local"))
}

/// The fields of an entry the RSS enrichment decision reads.
/// `is_upcoming` is `None` where the JavaScript value is missing or
/// not a boolean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RssEntryState {
    pub is_rss: bool,
    pub premiere_candidate: bool,
    pub is_upcoming: Option<bool>,
}

/// Whether a failed watch-page lookup left an RSS entry that could
/// still be an upcoming premiere or a live stream rather than an
/// upload, so it stays eligible for enrichment when the app reopens.
pub fn is_unresolved_rss_entry(entry: &RssEntryState) -> bool {
    entry.is_rss && entry.premiere_candidate && entry.is_upcoming.is_none()
}

/// Whether an entry goes through the RSS premiere lookup at all:
/// RSS entries that could be an upcoming premiere. Every other
/// entry passes through unchanged, and a failed lookup also leaves
/// the entry unchanged.
pub fn enriches_rss_entry(entry: &RssEntryState) -> bool {
    entry.is_rss && entry.premiere_candidate
}

/// The watch page enrichment reads for a video, with the ID escaped
/// as `encodeURIComponent` escapes it. No credentials go with the
/// request; that stays the caller's part of the bargain.
pub fn watch_page_url(video_id: &str) -> String {
    let mut url = String::from("https://www.youtube.com/watch?v=");
    for byte in video_id.bytes() {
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
            | b')' => url.push(byte as char),
            _ => url.push_str(&format!("%{byte:02X}")),
        }
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(is_rss: bool, premiere_candidate: bool, is_upcoming: Option<bool>) -> RssEntryState {
        RssEntryState {
            is_rss,
            premiere_candidate,
            is_upcoming,
        }
    }

    #[test]
    fn routes_payloads_by_background_format() {
        assert_eq!(
            background_feed_parser(Some("rss")),
            BackgroundFeedParser::Rss
        );
        assert_eq!(
            background_feed_parser(Some("local")),
            BackgroundFeedParser::Local
        );
        assert_eq!(
            background_feed_parser(Some("localPlaylist")),
            BackgroundFeedParser::Local
        );
        assert_eq!(
            background_feed_parser(Some("invidious")),
            BackgroundFeedParser::Invidious
        );
        assert_eq!(
            background_feed_parser(None),
            BackgroundFeedParser::Invidious
        );
        // Only an exact "rss" is RSS; a prefixed variant is not.
        assert_eq!(
            background_feed_parser(Some("rss2")),
            BackgroundFeedParser::Invidious
        );
    }

    #[test]
    fn only_shorts_entries_are_marked() {
        assert!(marks_entries_as_shorts("shorts"));
        assert!(!marks_entries_as_shorts("videos"));
        assert!(!marks_entries_as_shorts("live"));
    }

    #[test]
    fn only_local_shorts_get_date_enrichment() {
        assert!(enriches_short_publication_dates("shorts", Some("local")));
        assert!(enriches_short_publication_dates(
            "shorts",
            Some("localPlaylist")
        ));
        assert!(!enriches_short_publication_dates("shorts", Some("rss")));
        assert!(!enriches_short_publication_dates("videos", Some("local")));
        assert!(!enriches_short_publication_dates("shorts", None));
    }

    #[test]
    fn failed_lookup_leaves_an_unresolved_rss_entry() {
        // The subscription-background test's offline lookup: an RSS
        // entry with no views and no verdict yet.
        assert!(is_unresolved_rss_entry(&entry(true, true, None)));
        // A verdict either way resolves it.
        assert!(!is_unresolved_rss_entry(&entry(true, true, Some(false))));
        assert!(!is_unresolved_rss_entry(&entry(true, true, Some(true))));
        // Ordinary uploads and non-RSS entries are never unresolved.
        assert!(!is_unresolved_rss_entry(&entry(true, false, None)));
        assert!(!is_unresolved_rss_entry(&entry(false, true, None)));
    }

    #[test]
    fn rss_enrichment_only_touches_premiere_candidates() {
        assert!(enriches_rss_entry(&entry(true, true, None)));
        assert!(!enriches_rss_entry(&entry(true, false, None)));
        assert!(!enriches_rss_entry(&entry(false, true, None)));
        assert_eq!(RSS_ENRICHMENT_CONCURRENCY, 3);
        assert!(!std::hint::black_box(LOCAL_SHOULD_HIDE_MEMBERS_ONLY));
    }

    #[test]
    fn watch_page_url_escapes_the_video_id() {
        assert_eq!(
            watch_page_url("short"),
            "https://www.youtube.com/watch?v=short"
        );
        assert_eq!(
            watch_page_url("a b&c=d"),
            "https://www.youtube.com/watch?v=a%20b%26c%3Dd"
        );
        // encodeURIComponent leaves these unescaped.
        assert_eq!(
            watch_page_url("-_.!~*'()"),
            "https://www.youtube.com/watch?v=-_.!~*'()"
        );
    }
}
