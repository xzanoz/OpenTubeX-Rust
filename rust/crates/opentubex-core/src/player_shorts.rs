//! Shorts playback helpers, ported from
//! `src/renderer/helpers/player/shorts.js`.
//!
//! Caller boundary: loading metadata, creating and revoking frame
//! object URLs, the subscription feed predicates from
//! `subscription-channels.js` (`isSubscriptionFeedTypeEnabled`,
//! `isMembersOnlySubscriptionVideoVisible`, and the
//! `applySubscriptionVideoLimit` the built feed passes through), and
//! extracting the Reel overlay's buttons from a raw response stay with
//! the caller; this module owns the window, cache, completion,
//! classification, and feed-ordering decisions. The cache is
//! synchronous here where the JavaScript caches promises, so a failed
//! load is simply not cached. No JavaScript unit test covers these
//! helpers directly, so the tests below are derived from the branches
//! of the source.

const MAX_SHORT_DURATION_SECONDS: f64 = 3.0 * 60.0;
const MAX_CHANNEL_SHORTS_CONTEXTS: usize = 20;
const SHORTS_COMPLETION_END_MARGIN_SECONDS: f64 = 0.5;
const SHORTS_COMPLETION_MAX_PLAYBACK_TICK_SECONDS: f64 = 2.0;
const SHORTS_COMPLETION_MIN_PLAYBACK_AFTER_SEEK_SECONDS: f64 = 1.0;
pub const SHORTS_PREVIOUS_COUNT: usize = 3;
pub const SHORTS_NEXT_COUNT: usize = 3;
// As many as the watch page retains Short players. The current Short's
// frame is replaced when the viewer leaves it again.
const MAX_SHORTS_FRAMES: usize = 4;

/// The nearby Shorts kept in the playback window, by video ID.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShortsPlaybackWindow {
    pub previous: Vec<String>,
    pub next: Vec<String>,
}

/// Keep only nearby Shorts in the playback window.
pub fn get_shorts_playback_window(
    feed_video_ids: &[&str],
    current_video_id: &str,
) -> ShortsPlaybackWindow {
    let Some(index) = feed_video_ids
        .iter()
        .position(|video_id| *video_id == current_video_id)
    else {
        return ShortsPlaybackWindow::default();
    };
    ShortsPlaybackWindow {
        previous: feed_video_ids[index.saturating_sub(SHORTS_PREVIOUS_COUNT)..index]
            .iter()
            .map(|video_id| video_id.to_string())
            .collect(),
        next: feed_video_ids[index + 1..(index + 1 + SHORTS_NEXT_COUNT).min(feed_video_ids.len())]
            .iter()
            .map(|video_id| video_id.to_string())
            .collect(),
    }
}

/// Shares nearby Shorts metadata and playback positions between
/// navigation and preloading. Signed stream URLs are short lived, so
/// stale metadata is fetched again even when its Short remains in the
/// window. Times are the caller's clock in milliseconds, as
/// `Date.now()` reports them.
#[derive(Debug, Clone, PartialEq)]
pub struct ShortsPlaybackCache<V> {
    ttl_ms: f64,
    entries: Vec<(String, f64, V)>,
    /// Counts the removed entries, so a load that ran outside the cache
    /// doesn't restore one.
    pub invalidations: u64,
    positions: Vec<(String, f64)>,
    /// Object URLs of the frames left Shorts stopped at, which the
    /// caller revokes when this cache hands them back.
    frames: Vec<(String, String)>,
}

impl<V: Clone> ShortsPlaybackCache<V> {
    pub fn new(ttl_ms: f64) -> Self {
        Self {
            ttl_ms,
            entries: Vec::new(),
            invalidations: 0,
            positions: Vec::new(),
            frames: Vec::new(),
        }
    }

    /// The cached value, loading and caching it when absent or stale.
    /// A failed load leaves nothing cached, so the next call retries.
    pub fn get_or_load<E>(
        &mut self,
        key: &str,
        now_ms: f64,
        load: impl FnOnce() -> Result<V, E>,
    ) -> Result<V, E> {
        if let Some((_, expires_at, value)) = self.entries.iter().find(|(name, _, _)| name == key) {
            if *expires_at > now_ms {
                return Ok(value.clone());
            }
        }
        let value = load()?;
        self.set(key, value.clone(), now_ms);
        Ok(value)
    }

    pub fn has(&self, key: &str, now_ms: f64) -> bool {
        self.entries
            .iter()
            .find(|(name, _, _)| name == key)
            .is_some_and(|(_, expires_at, _)| *expires_at > now_ms)
    }

    pub fn set(&mut self, key: &str, value: V, now_ms: f64) {
        let entry = (key.to_string(), now_ms + self.ttl_ms, value);
        match self.entries.iter_mut().find(|(name, _, _)| name == key) {
            Some(existing) => *existing = entry,
            None => self.entries.push(entry),
        }
    }

    pub fn delete(&mut self, key: &str) {
        let before = self.entries.len();
        self.entries.retain(|(name, _, _)| name != key);
        if self.entries.len() != before {
            self.invalidations += 1;
        }
    }

    /// Drops the metadata and streams, but keeps the playback
    /// positions.
    pub fn clear_entries(&mut self) {
        self.entries.clear();
        self.invalidations += 1;
    }

    /// Keeps only the given entries, positions, and frames, handing
    /// back the frame object URLs to revoke.
    pub fn retain(&mut self, keys: &[&str], video_ids: &[&str]) -> Vec<String> {
        // A load that ran outside the cache, such as a playback reload,
        // can be for a Short that is no longer kept, even when its
        // entry was already gone.
        self.invalidations += 1;
        let removed: Vec<String> = self
            .entries
            .iter()
            .map(|(name, _, _)| name.clone())
            .filter(|name| !keys.contains(&name.as_str()))
            .collect();
        for key in removed {
            self.delete(&key);
        }
        self.positions
            .retain(|(video_id, _)| video_ids.contains(&video_id.as_str()));
        let stale_frames: Vec<String> = self
            .frames
            .iter()
            .map(|(video_id, _)| video_id.clone())
            .filter(|video_id| !video_ids.contains(&video_id.as_str()))
            .collect();
        stale_frames
            .iter()
            .filter_map(|video_id| self.delete_frame(video_id))
            .collect()
    }

    /// Remembers the frame the viewer left a Short at, which its
    /// retained player shows again when they return. Hands back the
    /// object URLs to revoke: the replaced frame and the oldest
    /// player's, which is no longer retained.
    pub fn save_frame(&mut self, video_id: &str, object_url: String) -> Vec<String> {
        let mut revoked: Vec<String> = self.delete_frame(video_id).into_iter().collect();
        self.frames.push((video_id.to_string(), object_url));
        while self.frames.len() > MAX_SHORTS_FRAMES {
            let oldest = self.frames[0].0.clone();
            if let Some(url) = self.delete_frame(&oldest) {
                revoked.push(url);
            }
        }
        revoked
    }

    pub fn get_frame(&self, video_id: &str) -> Option<&str> {
        self.frames
            .iter()
            .find(|(name, _)| name == video_id)
            .map(|(_, url)| url.as_str())
    }

    /// Forgets a frame, handing back its object URL to revoke.
    pub fn delete_frame(&mut self, video_id: &str) -> Option<String> {
        let position = self.frames.iter().position(|(name, _)| name == video_id)?;
        Some(self.frames.remove(position).1)
    }

    pub fn save_position(&mut self, video_id: &str, seconds: f64) {
        if !video_id.is_empty() && seconds.is_finite() && seconds >= 0.0 {
            match self.positions.iter_mut().find(|(name, _)| name == video_id) {
                Some(existing) => existing.1 = seconds,
                None => self.positions.push((video_id.to_string(), seconds)),
            }
        }
    }

    pub fn get_position(&self, video_id: &str) -> f64 {
        self.positions
            .iter()
            .find(|(name, _)| name == video_id)
            .map_or(0.0, |(_, seconds)| *seconds)
    }

    pub fn has_position(&self, video_id: &str) -> bool {
        self.positions.iter().any(|(name, _)| name == video_id)
    }
}

impl<V: Clone> Default for ShortsPlaybackCache<V> {
    fn default() -> Self {
        Self::new(5.0 * 60_000.0)
    }
}

/// The completion state a playback tick reports.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShortsCompletionState {
    pub blocked_by_seek: bool,
    pub playback_after_seek_seconds: f64,
    pub reached_end: bool,
}

/// The inputs of one completion check.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShortsCompletionInput {
    pub blocked_by_seek: bool,
    pub playback_after_seek_seconds: f64,
    pub elapsed_seconds: f64,
    pub current_seconds: f64,
    pub duration_seconds: f64,
}

/// Keeps seek jumps from completing a Short. After a seek, only
/// continuous forward playback can re-enable completion detection.
pub fn get_shorts_completion_state(input: ShortsCompletionInput) -> ShortsCompletionState {
    let mut played_seconds = input.playback_after_seek_seconds;
    let mut blocked = input.blocked_by_seek;

    if blocked
        && input.elapsed_seconds > 0.0
        && input.elapsed_seconds <= SHORTS_COMPLETION_MAX_PLAYBACK_TICK_SECONDS
    {
        played_seconds += input.elapsed_seconds;
        blocked = played_seconds < SHORTS_COMPLETION_MIN_PLAYBACK_AFTER_SEEK_SECONDS;
    }

    ShortsCompletionState {
        blocked_by_seek: blocked,
        playback_after_seek_seconds: played_seconds,
        reached_end: !blocked
            && input.duration_seconds > 0.0
            && input.current_seconds
                >= input.duration_seconds - SHORTS_COMPLETION_END_MARGIN_SECONDS,
    }
}

/// Prefers YouTube's selected portrait thumbnail only when the user has
/// not explicitly chosen another frame. `thumbnail_preference` is the
/// setting's value: `""`, `"hidden"`, `"start"`, `"middle"`, or
/// `"end"`.
pub fn get_preferred_short_thumbnail_url<'a>(
    thumbnail_url: Option<&'a str>,
    thumbnail_preference: &str,
    fallback_url: Option<&'a str>,
) -> Option<&'a str> {
    if thumbnail_preference.is_empty() {
        if let Some(url) = thumbnail_url {
            if !url.is_empty() {
                return Some(url);
            }
        }
    }
    fallback_url
}

/// Keeps a channel page's visible Shorts sequence available while its
/// Watch route replaces the channel component in the same tab.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelShortsNavigationContexts<V> {
    contexts: Vec<(String, Vec<V>)>,
}

impl<V: Clone> ChannelShortsNavigationContexts<V> {
    pub fn new() -> Self {
        Self {
            contexts: Vec::new(),
        }
    }

    pub fn set(&mut self, channel_id: &str, videos: Vec<V>) {
        if channel_id.is_empty() {
            return;
        }
        self.contexts.retain(|(name, _)| name != channel_id);
        self.contexts.push((channel_id.to_string(), videos));
        if self.contexts.len() > MAX_CHANNEL_SHORTS_CONTEXTS {
            self.contexts.remove(0);
        }
    }

    pub fn get(&self, channel_id: &str) -> Vec<V> {
        self.contexts
            .iter()
            .find(|(name, _)| name == channel_id)
            .map(|(_, videos)| videos.clone())
            .unwrap_or_default()
    }
}

/// A stream format's dimensions, as far as classification reads them.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ShortsFormat<'a> {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub size: Option<&'a str>,
}

fn format_aspect_ratio(format: &ShortsFormat<'_>) -> Option<f64> {
    let width = format.width.unwrap_or(f64::NAN);
    let height = format.height.unwrap_or(f64::NAN);
    if width > 0.0 && height > 0.0 {
        return Some(width / height);
    }
    let size = format.size?;
    let (width, height) = size.split_once('x')?;
    if width.is_empty()
        || height.is_empty()
        || !width.chars().all(|c| c.is_ascii_digit())
        || !height.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    // A zero height divides to infinity, as in the JavaScript.
    Some(width.parse::<f64>().ok()? / height.parse::<f64>().ok()?)
}

/// The most representative video aspect ratio in a list of stream
/// formats. Audio-only formats and formats without dimensions are
/// ignored.
pub fn get_video_aspect_ratio(formats: &[ShortsFormat<'_>]) -> Option<f64> {
    formats.iter().find_map(format_aspect_ratio)
}

/// Portrait media up to three minutes long is a useful fallback when no
/// content classification exists. Square media is ambiguous, so only
/// explicit navigation metadata classifies it as a Short. Explicit
/// metadata also wins over the geometry fallback.
pub fn is_youtube_short(
    explicit: Option<bool>,
    duration: Option<f64>,
    formats: &[ShortsFormat<'_>],
) -> bool {
    if let Some(explicit) = explicit {
        return explicit;
    }
    let duration = duration.unwrap_or(f64::NAN);
    duration > 0.0
        && duration <= MAX_SHORT_DURATION_SECONDS
        && get_video_aspect_ratio(formats).is_some_and(|ratio| ratio < 1.0)
}

/// One button of the Reel overlay's metapanel, as the caller extracts
/// it from the response.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShortLinkedButton<'a> {
    pub video_id: Option<&'a str>,
    pub title_formatted: Option<&'a str>,
    pub accessibility_text: Option<&'a str>,
}

/// The long-form video a Short promotes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortLinkedVideo {
    pub video_id: String,
    pub title: String,
}

/// Extracts the optional long-form video promoted by a Short's Reel
/// response, from its metapanel buttons in order. A button the
/// response lacks the carousel shape for is `None` in its row.
pub fn parse_local_short_linked_video(
    rows: &[Vec<Option<ShortLinkedButton<'_>>>],
) -> Option<ShortLinkedVideo> {
    for row in rows {
        for button in row.iter().flatten() {
            // `titleFormatted.content` wins over the accessibility
            // text, even when it is empty.
            let title = button.title_formatted.or(button.accessibility_text);
            if let (Some(video_id), Some(title)) = (button.video_id, title) {
                if !video_id.is_empty() && !title.is_empty() {
                    return Some(ShortLinkedVideo {
                        video_id: video_id.to_string(),
                        title: title.to_string(),
                    });
                }
            }
        }
    }
    None
}

/// One video of a subscriptions Shorts feed, with the caller's
/// predicate results attached.
#[derive(Debug, Clone, PartialEq)]
pub struct SubscriptionShort<V> {
    pub video_id: String,
    pub published: Option<f64>,
    /// Whether the members-only rule shows it to this subscription.
    pub members_visible: bool,
    pub hidden: bool,
    pub watched: bool,
    pub value: V,
}

/// One subscribed channel's cached Shorts.
#[derive(Debug, Clone, PartialEq)]
pub struct SubscriptionShortsChannel<V> {
    /// Whether the channel's Shorts feed type is enabled.
    pub shorts_enabled: bool,
    pub videos: Vec<SubscriptionShort<V>>,
}

/// The feed options the caller sets.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SubscriptionShortsFeedOptions<'a> {
    pub hide_watched: bool,
    pub current_video_id: &'a str,
}

/// Builds the same newest-first sequence shown by the subscriptions
/// Shorts tab, then hands it to the caller's per-channel limit.
/// Keeping this pure makes feed navigation deterministic while the
/// watch route is reused for each Short.
pub fn build_subscription_shorts_feed<V: Clone>(
    channels: &[SubscriptionShortsChannel<V>],
    options: SubscriptionShortsFeedOptions<'_>,
    apply_limit: impl FnOnce(Vec<V>) -> Vec<V>,
) -> Vec<V> {
    let mut videos: Vec<&SubscriptionShort<V>> = channels
        .iter()
        .filter(|channel| channel.shorts_enabled)
        .flat_map(|channel| channel.videos.iter())
        .filter(|video| video.members_visible)
        .filter(|video| !video.video_id.is_empty() && !video.hidden)
        .filter(|video| {
            video.video_id == options.current_video_id || !options.hide_watched || !video.watched
        })
        .collect();
    // Newest first, stable for equal dates; a `NaN` date compares
    // equal to everything, as the JavaScript comparator leaves it.
    videos.sort_by(|a, b| {
        let difference = b.published.unwrap_or(0.0) - a.published.unwrap_or(0.0);
        difference
            .partial_cmp(&0.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut seen: Vec<&str> = Vec::new();
    let unique: Vec<V> = videos
        .into_iter()
        .filter(|video| {
            if seen.contains(&video.video_id.as_str()) {
                false
            } else {
                seen.push(video.video_id.as_str());
                true
            }
        })
        .map(|video| video.value.clone())
        .collect();
    apply_limit(unique)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_window_keeps_three_each_way() {
        let feed = ["a", "b", "c", "d", "e", "f", "g", "h"];
        assert_eq!(
            get_shorts_playback_window(&feed, "e"),
            ShortsPlaybackWindow {
                previous: vec!["b".into(), "c".into(), "d".into()],
                next: vec!["f".into(), "g".into(), "h".into()],
            }
        );
        assert_eq!(
            get_shorts_playback_window(&feed, "a"),
            ShortsPlaybackWindow {
                previous: vec![],
                next: vec!["b".into(), "c".into(), "d".into()],
            }
        );
        assert_eq!(
            get_shorts_playback_window(&feed, "h").next,
            Vec::<String>::new()
        );
        assert_eq!(
            get_shorts_playback_window(&feed, "missing"),
            ShortsPlaybackWindow::default()
        );
    }

    #[test]
    fn cache_expires_and_retries_failures() {
        let mut cache: ShortsPlaybackCache<i32> = ShortsPlaybackCache::new(1000.0);
        let mut loads = 0;
        let value = cache
            .get_or_load("a", 0.0, || {
                loads += 1;
                Ok::<_, ()>(1)
            })
            .unwrap();
        assert_eq!(value, 1);
        // Fresh entries load once, however often they are asked for.
        assert_eq!(cache.get_or_load("a", 999.0, || Ok::<_, ()>(2)).unwrap(), 1);
        assert!(cache.has("a", 999.0));
        assert!(!cache.has("a", 1000.0));
        // At the expiry instant the entry is stale and loads again.
        assert_eq!(
            cache.get_or_load("a", 1000.0, || Ok::<_, ()>(2)).unwrap(),
            2
        );
        // A failed load caches nothing.
        assert!(cache.get_or_load::<()>("b", 0.0, || Err(())).is_err());
        assert!(!cache.has("b", 0.0));
        assert_eq!(loads, 1);
    }

    #[test]
    fn cache_invalidations_count_removals() {
        let mut cache: ShortsPlaybackCache<i32> = ShortsPlaybackCache::default();
        cache.set("a", 1, 0.0);
        cache.set("b", 2, 0.0);
        cache.delete("a");
        cache.delete("a");
        assert_eq!(cache.invalidations, 1);
        cache.clear_entries();
        assert_eq!(cache.invalidations, 2);
        cache.set("a", 1, 0.0);
        cache.set("b", 2, 0.0);
        cache.save_position("a", 12.0);
        cache.save_position("b", 3.0);
        cache.save_frame("a", "blob:a".into());
        cache.save_frame("b", "blob:b".into());
        // Retaining counts itself, plus each entry it removes.
        let revoked = cache.retain(&["a"], &["a"]);
        assert_eq!(revoked, vec!["blob:b".to_string()]);
        assert_eq!(cache.invalidations, 4);
        assert!(cache.has("a", 0.0));
        assert!(!cache.has("b", 0.0));
        assert!(cache.has_position("a"));
        assert!(!cache.has_position("b"));
        assert_eq!(cache.get_frame("a"), Some("blob:a"));
    }

    #[test]
    fn frames_keep_only_the_newest_four() {
        let mut cache: ShortsPlaybackCache<i32> = ShortsPlaybackCache::default();
        for index in 0..4 {
            assert!(cache
                .save_frame(&format!("v{index}"), format!("blob:{index}"))
                .is_empty());
        }
        assert_eq!(
            cache.save_frame("v4", "blob:4".into()),
            vec!["blob:0".to_string()]
        );
        assert_eq!(cache.get_frame("v0"), None);
        // Replacing a frame revokes the old URL and makes it newest.
        assert_eq!(
            cache.save_frame("v1", "blob:1b".into()),
            vec!["blob:1".to_string()]
        );
        assert_eq!(
            cache.save_frame("v5", "blob:5".into()),
            vec!["blob:2".to_string()]
        );
        assert_eq!(cache.delete_frame("v5"), Some("blob:5".to_string()));
        assert_eq!(cache.delete_frame("v5"), None);
    }

    #[test]
    fn positions_reject_unusable_values() {
        let mut cache: ShortsPlaybackCache<i32> = ShortsPlaybackCache::default();
        cache.save_position("", 5.0);
        cache.save_position("a", -1.0);
        cache.save_position("a", f64::NAN);
        cache.save_position("a", f64::INFINITY);
        assert!(!cache.has_position("a"));
        assert_eq!(cache.get_position("a"), 0.0);
        cache.save_position("a", 0.0);
        assert!(cache.has_position("a"));
        cache.save_position("a", 7.5);
        assert_eq!(cache.get_position("a"), 7.5);
        // Clearing entries keeps positions.
        cache.clear_entries();
        assert_eq!(cache.get_position("a"), 7.5);
    }

    #[test]
    fn completion_needs_continuous_playback_after_a_seek() {
        let input = |blocked, played, elapsed, current, duration| ShortsCompletionInput {
            blocked_by_seek: blocked,
            playback_after_seek_seconds: played,
            elapsed_seconds: elapsed,
            current_seconds: current,
            duration_seconds: duration,
        };
        // Unblocked playback completes inside the end margin.
        assert!(get_shorts_completion_state(input(false, 0.0, 0.25, 59.6, 60.0)).reached_end);
        assert!(!get_shorts_completion_state(input(false, 0.0, 0.25, 59.4, 60.0)).reached_end);
        assert!(!get_shorts_completion_state(input(false, 0.0, 0.25, 0.0, 0.0)).reached_end);
        // A seek to the end stays blocked until a second plays through.
        let state = get_shorts_completion_state(input(true, 0.0, 0.25, 59.9, 60.0));
        assert!(state.blocked_by_seek && !state.reached_end);
        assert_eq!(state.playback_after_seek_seconds, 0.25);
        let state = get_shorts_completion_state(input(true, 0.75, 0.25, 59.9, 60.0));
        assert!(!state.blocked_by_seek && state.reached_end);
        // A long tick is another jump, not playback, and a paused tick
        // adds nothing.
        assert!(get_shorts_completion_state(input(true, 0.0, 5.0, 59.9, 60.0)).blocked_by_seek);
        assert_eq!(
            get_shorts_completion_state(input(true, 0.5, 0.0, 59.9, 60.0))
                .playback_after_seek_seconds,
            0.5
        );
        // Exactly the longest tick still counts.
        assert!(!get_shorts_completion_state(input(true, 0.0, 2.0, 59.9, 60.0)).blocked_by_seek);
    }

    #[test]
    fn preferred_thumbnail_only_without_a_choice() {
        assert_eq!(
            get_preferred_short_thumbnail_url(Some("portrait"), "", Some("fallback")),
            Some("portrait")
        );
        for preference in ["hidden", "start", "middle", "end"] {
            assert_eq!(
                get_preferred_short_thumbnail_url(Some("portrait"), preference, Some("fallback")),
                Some("fallback"),
                "{preference}"
            );
        }
        assert_eq!(
            get_preferred_short_thumbnail_url(None, "", Some("fallback")),
            Some("fallback")
        );
        assert_eq!(get_preferred_short_thumbnail_url(Some(""), "", None), None);
    }

    #[test]
    fn channel_contexts_evict_the_oldest() {
        let mut contexts: ChannelShortsNavigationContexts<i32> =
            ChannelShortsNavigationContexts::new();
        contexts.set("", vec![1]);
        assert!(contexts.get("").is_empty());
        for index in 0..21 {
            contexts.set(&format!("c{index}"), vec![index]);
        }
        assert!(contexts.get("c0").is_empty());
        assert_eq!(contexts.get("c20"), vec![20]);
        // Re-setting a channel makes it the newest.
        contexts.set("c1", vec![99]);
        contexts.set("c21", vec![21]);
        assert_eq!(contexts.get("c1"), vec![99]);
        assert!(contexts.get("c2").is_empty());
    }

    #[test]
    fn aspect_ratio_reads_dimensions_then_size() {
        let format = |width, height, size| ShortsFormat {
            width,
            height,
            size,
        };
        assert_eq!(
            get_video_aspect_ratio(&[format(Some(1080.0), Some(1920.0), None)]),
            Some(0.5625)
        );
        assert_eq!(
            get_video_aspect_ratio(&[
                format(None, None, None),
                format(Some(0.0), Some(10.0), Some("720x1280")),
            ]),
            Some(0.5625)
        );
        assert_eq!(
            get_video_aspect_ratio(&[format(None, None, Some("720p"))]),
            None
        );
        assert_eq!(
            get_video_aspect_ratio(&[format(None, None, Some("640x0"))]),
            Some(f64::INFINITY)
        );
        assert_eq!(get_video_aspect_ratio(&[]), None);
    }

    #[test]
    fn short_classification() {
        let portrait = [ShortsFormat {
            width: Some(1080.0),
            height: Some(1920.0),
            size: None,
        }];
        let square = [ShortsFormat {
            width: Some(1000.0),
            height: Some(1000.0),
            size: None,
        }];
        assert!(is_youtube_short(None, Some(60.0), &portrait));
        assert!(is_youtube_short(None, Some(180.0), &portrait));
        assert!(!is_youtube_short(None, Some(181.0), &portrait));
        assert!(!is_youtube_short(None, Some(60.0), &square));
        assert!(!is_youtube_short(None, Some(0.0), &portrait));
        assert!(!is_youtube_short(None, None, &portrait));
        assert!(!is_youtube_short(None, Some(60.0), &[]));
        // Explicit metadata wins both ways.
        assert!(is_youtube_short(Some(true), Some(3600.0), &square));
        assert!(!is_youtube_short(Some(false), Some(60.0), &portrait));
    }

    #[test]
    fn linked_video_takes_the_first_complete_button() {
        let button = |video_id, title_formatted, accessibility_text| {
            Some(ShortLinkedButton {
                video_id,
                title_formatted,
                accessibility_text,
            })
        };
        let rows = vec![
            vec![None, button(Some("abcdefghijk"), None, None)],
            vec![
                button(None, Some("No video"), None),
                button(Some("bcdefghijkl"), Some(""), Some("Shadowed")),
                button(Some("cdefghijklm"), None, Some("Watch the full video")),
            ],
        ];
        assert_eq!(
            parse_local_short_linked_video(&rows),
            Some(ShortLinkedVideo {
                video_id: "cdefghijklm".to_string(),
                title: "Watch the full video".to_string(),
            })
        );
        assert_eq!(parse_local_short_linked_video(&[]), None);
    }

    #[test]
    fn subscription_feed_orders_dedupes_and_filters() {
        let video = |id: &str, published, members_visible, hidden, watched| SubscriptionShort {
            video_id: id.to_string(),
            published,
            members_visible,
            hidden,
            watched,
            value: id.to_string(),
        };
        let channels = vec![
            SubscriptionShortsChannel {
                shorts_enabled: true,
                videos: vec![
                    video("old", Some(100.0), true, false, false),
                    video("new", Some(300.0), true, false, true),
                    video("hidden", Some(400.0), true, true, false),
                    video("members", Some(500.0), false, false, false),
                    video("", Some(600.0), true, false, false),
                ],
            },
            SubscriptionShortsChannel {
                shorts_enabled: false,
                videos: vec![video("disabled", Some(700.0), true, false, false)],
            },
            SubscriptionShortsChannel {
                shorts_enabled: true,
                videos: vec![
                    video("new", Some(300.0), true, false, false),
                    video("undated", None, true, false, false),
                ],
            },
        ];
        // Watched videos go, except the one playing.
        let feed = build_subscription_shorts_feed(
            &channels,
            SubscriptionShortsFeedOptions {
                hide_watched: true,
                current_video_id: "new",
            },
            |videos| videos,
        );
        assert_eq!(feed, vec!["new", "old", "undated"]);
        let feed = build_subscription_shorts_feed(
            &channels,
            SubscriptionShortsFeedOptions {
                hide_watched: true,
                current_video_id: "",
            },
            |videos| videos.into_iter().take(1).collect(),
        );
        // The unwatched copy of "new" from the other channel survives.
        assert_eq!(feed, vec!["new"]);
    }
}
