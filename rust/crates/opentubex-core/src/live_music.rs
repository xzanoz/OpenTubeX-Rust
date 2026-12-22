//! Live-music detection, ported from `src/renderer/helpers/liveMusic.js`.
//!
//! Caller boundary: fetching a video's category, the lookup and wait
//! timers, running lookups three at a time, and warning on failure
//! stay with the caller. It starts a category lookup only when
//! [`LiveMusicLookups::begin`] says so, reports the category or the
//! failure back, and collects the music IDs that finished within
//! [`WAIT_TIMEOUT_MS`]; a lookup that finishes later still updates
//! the cache here, as the JS promise does. `findLiveMusic` is only
//! exercised through the home feed in
//! `tests/unit/home-recommendation-feed.test.mjs`, with no direct
//! cases; the tests below cover the branches of its source.

/// How many video lookups are remembered.
pub const CACHE_SIZE: usize = 500;
/// A category lookup is abandoned after this long.
pub const LOOKUP_TIMEOUT_MS: u64 = 15_000;
/// The feeds wait for the lookups before showing their cards, at most
/// this long.
pub const WAIT_TIMEOUT_MS: u64 = 5_000;
/// Category lookups run this many at a time.
pub const LOOKUP_CONCURRENCY: usize = 3;

/// YouTube marks music in lists with an icon on the duration, so live
/// streams and upcoming ones, which show a badge there instead, are
/// never marked. The caller passes each flag as `=== true`.
pub fn may_be_unmarked_music(live_now: bool, is_upcoming: bool, is_music: bool) -> bool {
    (live_now || is_upcoming) && !is_music
}

/// The videos worth a category lookup, in list order. Each item is
/// `(video_id, live_now, is_upcoming, is_music)`.
pub fn unmarked_music_candidates<'a>(
    videos: impl IntoIterator<Item = (&'a str, bool, bool, bool)>,
) -> Vec<&'a str> {
    videos
        .into_iter()
        .filter(|(_, live_now, is_upcoming, is_music)| {
            may_be_unmarked_music(*live_now, *is_upcoming, *is_music)
        })
        .map(|(video_id, _, _, _)| video_id)
        .collect()
}

/// What beginning a lookup for a video means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeginLookup {
    /// No lookup is cached: start one and report it back.
    Start,
    /// A lookup is already running: wait for that one.
    Join,
    /// The answer is already known.
    Known(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LookupState {
    Pending,
    Known(bool),
}

/// The lookup cache, oldest first, as the JS `Map` keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveMusicLookups {
    entries: Vec<(String, LookupState)>,
}

impl LiveMusicLookups {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Starts remembering a lookup for `video_id`, evicting the
    /// oldest entry past [`CACHE_SIZE`], or reports the cached one.
    /// A cached entry keeps its position, as in the JS `Map`.
    pub fn begin(&mut self, video_id: &str) -> BeginLookup {
        if let Some((_, state)) = self.entries.iter().find(|(known, _)| known == video_id) {
            return match state {
                LookupState::Pending => BeginLookup::Join,
                LookupState::Known(is_music) => BeginLookup::Known(*is_music),
            };
        }
        self.entries
            .push((video_id.to_string(), LookupState::Pending));
        if self.entries.len() > CACHE_SIZE {
            self.entries.remove(0);
        }
        BeginLookup::Start
    }

    /// A lookup answered with the video's category. Returns whether
    /// it is music; the answer is cached unless the entry was evicted
    /// meanwhile, matching the JS promise resolving off-cache.
    pub fn complete(&mut self, video_id: &str, category: &str) -> bool {
        let is_music = category == "Music";
        if let Some((_, state)) = self.entries.iter_mut().find(|(known, _)| known == video_id) {
            *state = LookupState::Known(is_music);
        }
        is_music
    }

    /// A lookup failed: an unknown video stays visible, and the next
    /// feed asks again, so the entry is dropped. Returns `false`,
    /// the value the JS catch resolves with.
    pub fn fail(&mut self, video_id: &str) -> bool {
        self.entries.retain(|(known, _)| known != video_id);
        false
    }
}

/// The music video IDs among lookup results `(video_id, is_music)` in
/// completion order, each once, as the JS `Set` collects them.
pub fn music_video_ids(results: impl IntoIterator<Item = (String, bool)>) -> Vec<String> {
    let mut music: Vec<String> = Vec::new();
    for (video_id, is_music) in results {
        if is_music && !music.contains(&video_id) {
            music.push(video_id);
        }
    }
    music
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unmarked_live_and_upcoming_are_candidates() {
        assert!(may_be_unmarked_music(true, false, false));
        assert!(may_be_unmarked_music(false, true, false));
        assert!(!may_be_unmarked_music(true, true, true));
        assert!(!may_be_unmarked_music(false, false, false));

        let candidates = unmarked_music_candidates([
            ("live", true, false, false),
            ("marked", true, false, true),
            ("plain", false, false, false),
            ("soon", false, true, false),
        ]);
        assert_eq!(candidates, vec!["live", "soon"]);
    }

    #[test]
    fn lookup_lifecycle_caches_answers_and_drops_failures() {
        let mut lookups = LiveMusicLookups::new();
        assert!(lookups.is_empty());
        assert_eq!(lookups.begin("a"), BeginLookup::Start);
        assert_eq!(lookups.begin("a"), BeginLookup::Join);
        assert!(lookups.complete("a", "Music"));
        assert_eq!(lookups.begin("a"), BeginLookup::Known(true));

        assert_eq!(lookups.begin("b"), BeginLookup::Start);
        assert!(!lookups.complete("b", "Gaming"));
        assert_eq!(lookups.begin("b"), BeginLookup::Known(false));

        assert_eq!(lookups.begin("c"), BeginLookup::Start);
        assert!(!lookups.fail("c"));
        // The next feed asks again.
        assert_eq!(lookups.begin("c"), BeginLookup::Start);
        assert_eq!(lookups.len(), 3);
    }

    #[test]
    fn cache_evicts_the_oldest_past_its_size() {
        let mut lookups = LiveMusicLookups::new();
        for index in 0..=CACHE_SIZE {
            assert_eq!(lookups.begin(&format!("video-{index}")), BeginLookup::Start);
        }
        assert_eq!(lookups.len(), CACHE_SIZE);
        // The oldest was evicted, so it starts over; the newest joins.
        assert_eq!(lookups.begin("video-0"), BeginLookup::Start);
        assert_eq!(
            lookups.begin(&format!("video-{CACHE_SIZE}")),
            BeginLookup::Join
        );
        // Completing an evicted lookup still answers, uncached.
        assert!(lookups.complete("evicted", "Music"));
        assert_eq!(lookups.begin("evicted"), BeginLookup::Start);
    }

    #[test]
    fn music_ids_are_collected_once_in_completion_order() {
        let music = music_video_ids([
            ("b".to_string(), true),
            ("a".to_string(), false),
            ("b".to_string(), true),
            ("c".to_string(), true),
        ]);
        assert_eq!(music, vec!["b", "c"]);
        assert_eq!(LOOKUP_TIMEOUT_MS, 15_000);
        assert_eq!(WAIT_TIMEOUT_MS, 5_000);
        assert_eq!(LOOKUP_CONCURRENCY, 3);
    }
}
