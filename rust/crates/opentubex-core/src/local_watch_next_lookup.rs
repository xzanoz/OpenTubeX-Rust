//! The cached watch-next lookups of
//! `src/renderer/helpers/api/local.js`: `createWatchNextLookup`
//! with its channel, description, and summary instances,
//! `getLocalRelatedVideos`, and `getLocalShortLinkedVideo`.
//!
//! Caller boundary: creating the Innertube session, the `/next`
//! request with its watch-page fallback, and parsing the answer
//! stay with the caller, which runs them under the lookup's
//! deadline and reports success or failure back. In-flight
//! lookups are opaque IDs the caller assigns, as the source
//! caches promises. Each of the three lookups the source creates
//! has its own cache, so the caller keeps one
//! [`WatchNextLookupCache`] per lookup.

/// How many lookups a cache holds before the oldest is dropped:
/// `WATCH_NEXT_LOOKUP_CACHE_SIZE`.
pub const WATCH_NEXT_LOOKUP_CACHE_SIZE: usize = 100;

/// The deadline for a whole lookup, leaving time for a refused
/// `/next`, which YouTube takes up to 10 s to refuse, and the
/// watch page that replaces it: `WATCH_NEXT_LOOKUP_TIMEOUT_MS`.
pub const WATCH_NEXT_LOOKUP_TIMEOUT_MS: u64 = 25_000;

/// The cache key of a lookup: the video ID, with the requested
/// language appended after a newline when one is given. An empty
/// language is the source's falsy one and keys like none, and an
/// ID containing a newline can collide with another ID and
/// language pair, as it does in the source.
pub fn watch_next_lookup_key(id: &str, language: Option<&str>) -> String {
    match language.filter(|language| !language.is_empty()) {
        Some(language) => format!("{id}\n{language}"),
        None => id.to_string(),
    }
}

/// What a lookup call should do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookupOutcome {
    /// This request is already running or done; share it.
    Cached(u64),
    /// Start the lookup under the ID the caller proposed.
    Start(u64),
}

/// One lookup's cache, in insertion order. A hit does not move
/// an entry, so eviction drops the oldest inserted lookup, not
/// the least recently used one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WatchNextLookupCache {
    entries: Vec<(String, u64)>,
}

impl WatchNextLookupCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Look `id` up, proposing `new_request` as the ID to start
    /// under when nothing is cached. Starting inserts the entry
    /// at once, so concurrent calls share it, and drops the
    /// oldest entry when the cache grows past its size, as the
    /// source does after inserting.
    pub fn lookup(&mut self, id: &str, language: Option<&str>, new_request: u64) -> LookupOutcome {
        let key = watch_next_lookup_key(id, language);
        if let Some((_, request)) = self.entries.iter().find(|(entry, _)| *entry == key) {
            return LookupOutcome::Cached(*request);
        }
        self.entries.push((key, new_request));
        if self.entries.len() > WATCH_NEXT_LOOKUP_CACHE_SIZE {
            self.entries.remove(0);
        }
        LookupOutcome::Start(new_request)
    }

    /// A lookup failed: drop its entry so the next call retries,
    /// but only when the cache still holds that very request, as
    /// the source compares promise identity. A lookup evicted
    /// meanwhile, or replaced, leaves the cache untouched.
    pub fn request_failed(&mut self, id: &str, language: Option<&str>, request: u64) {
        let key = watch_next_lookup_key(id, language);
        if let Some(index) = self
            .entries
            .iter()
            .position(|(entry, cached)| *entry == key && *cached == request)
        {
            self.entries.remove(index);
        }
    }
}

/// Which description `getLocalVideoDescription` returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DescriptionSource {
    /// The secondary info's description.
    SecondaryInfo,
    /// The structured description panel's body, which YouTube
    /// keeps when it omits the main watch panels.
    StructuredPanel,
    None,
}

/// The description choice: the secondary info's text wins when
/// it has non-whitespace content; otherwise the structured
/// panel's body, when the caller found one, is used even if it
/// is blank, as the source returns it unchecked.
pub fn description_source(
    secondary_text: Option<&str>,
    structured_body_present: bool,
) -> DescriptionSource {
    if secondary_text.is_some_and(|text| !text.trim().is_empty()) {
        DescriptionSource::SecondaryInfo
    } else if structured_body_present {
        DescriptionSource::StructuredPanel
    } else {
        DescriptionSource::None
    }
}

/// The engagement panel the structured description lives in.
pub const STRUCTURED_DESCRIPTION_PANEL_ID: &str = "engagement-panel-structured-description";

/// A node of the related-videos answer, reduced to the type the
/// source filters on. Anything else the memo holds is `Other`
/// and never reaches the filter, as the source asks the memo
/// for these three types only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelatedNodeKind {
    CompactVideo,
    CompactMovie,
    LockupView,
    Other,
}

/// `getLocalRelatedVideos`' filter: compact videos and movies
/// always count; a lockup counts only as a video, station, or
/// movie, so playlists and channels among the related lockups
/// are left out. Entries the parser then drops are the caller's
/// `filter(Boolean)`.
pub fn related_node_included(kind: RelatedNodeKind, content_type: Option<&str>) -> bool {
    match kind {
        RelatedNodeKind::CompactVideo | RelatedNodeKind::CompactMovie => true,
        RelatedNodeKind::LockupView => {
            matches!(content_type, Some("VIDEO" | "STATION" | "MOVIE"))
        }
        RelatedNodeKind::Other => false,
    }
}

/// The request `getLocalShortLinkedVideo` sends: the reel item
/// watch endpoint for the short, without a player response,
/// whose answer the caller parses for the linked video.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortLinkedVideoRequest {
    pub path: &'static str,
    pub video_id: String,
    pub disable_player_response: bool,
    pub parse: bool,
}

pub fn short_linked_video_request(id: &str) -> ShortLinkedVideoRequest {
    ShortLinkedVideoRequest {
        path: "/reel/reel_item_watch",
        video_id: id.to_string(),
        disable_player_response: true,
        parse: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_carry_the_language_only_when_given() {
        assert_eq!(watch_next_lookup_key("abc", None), "abc");
        assert_eq!(watch_next_lookup_key("abc", Some("")), "abc");
        assert_eq!(watch_next_lookup_key("abc", Some("id")), "abc\nid");
    }

    #[test]
    fn concurrent_lookups_share_one_request() {
        let mut cache = WatchNextLookupCache::new();
        assert_eq!(cache.lookup("abc", None, 1), LookupOutcome::Start(1));
        assert_eq!(cache.lookup("abc", None, 2), LookupOutcome::Cached(1));
        // Another language is another lookup.
        assert_eq!(cache.lookup("abc", Some("id"), 3), LookupOutcome::Start(3));
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn the_oldest_inserted_lookup_is_evicted_past_the_size() {
        let mut cache = WatchNextLookupCache::new();
        for index in 0..WATCH_NEXT_LOOKUP_CACHE_SIZE {
            let id = format!("video{index}");
            assert_eq!(
                cache.lookup(&id, None, index as u64),
                LookupOutcome::Start(index as u64)
            );
        }
        // A hit does not refresh the oldest entry.
        assert_eq!(cache.lookup("video0", None, 999), LookupOutcome::Cached(0));
        assert_eq!(cache.lookup("new", None, 1000), LookupOutcome::Start(1000));
        assert_eq!(cache.len(), WATCH_NEXT_LOOKUP_CACHE_SIZE);
        // video1 stayed; video0 was evicted, so it starts again,
        // evicting video1 in turn.
        assert_eq!(cache.lookup("video1", None, 1001), LookupOutcome::Cached(1));
        assert_eq!(
            cache.lookup("video0", None, 1002),
            LookupOutcome::Start(1002)
        );
        assert_eq!(
            cache.lookup("video1", None, 1003),
            LookupOutcome::Start(1003)
        );
    }

    #[test]
    fn a_failed_lookup_is_dropped_for_a_retry() {
        let mut cache = WatchNextLookupCache::new();
        assert_eq!(cache.lookup("abc", None, 1), LookupOutcome::Start(1));
        // A different request failing leaves the entry alone.
        cache.request_failed("abc", None, 2);
        assert_eq!(cache.lookup("abc", None, 3), LookupOutcome::Cached(1));
        cache.request_failed("abc", None, 1);
        assert!(cache.is_empty());
        assert_eq!(cache.lookup("abc", None, 4), LookupOutcome::Start(4));
    }

    #[test]
    fn the_secondary_description_wins_when_it_has_text() {
        assert_eq!(
            description_source(Some("  hello  "), true),
            DescriptionSource::SecondaryInfo
        );
        assert_eq!(
            description_source(Some("   "), true),
            DescriptionSource::StructuredPanel
        );
        assert_eq!(
            description_source(None, true),
            DescriptionSource::StructuredPanel
        );
        assert_eq!(description_source(Some(""), false), DescriptionSource::None);
        assert_eq!(description_source(None, false), DescriptionSource::None);
    }

    #[test]
    fn related_lockups_count_only_as_videos_stations_and_movies() {
        assert!(related_node_included(RelatedNodeKind::CompactVideo, None));
        assert!(related_node_included(RelatedNodeKind::CompactMovie, None));
        for content_type in ["VIDEO", "STATION", "MOVIE"] {
            assert!(related_node_included(
                RelatedNodeKind::LockupView,
                Some(content_type)
            ));
        }
        for content_type in [Some("PLAYLIST"), Some("CHANNEL"), Some("video"), None] {
            assert!(!related_node_included(
                RelatedNodeKind::LockupView,
                content_type
            ));
        }
        assert!(!related_node_included(
            RelatedNodeKind::Other,
            Some("VIDEO")
        ));
    }

    #[test]
    fn the_short_linked_request_asks_without_a_player_response() {
        let request = short_linked_video_request("abc");
        assert_eq!(request.path, "/reel/reel_item_watch");
        assert_eq!(request.video_id, "abc");
        assert!(request.disable_player_response);
        assert!(!request.parse);
    }
}
