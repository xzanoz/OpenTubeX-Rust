//! Port of `src/renderer/helpers/player/ytDlpPlaybackCache.js`. The
//! in-memory tests of `tests/unit/yt-dlp-playback-cache.test.mjs` are
//! mirrored below (its persistent-cache tests cover the separate
//! `src/main/ytDlpPlaybackCache.js`); the remaining branches are
//! covered from the source.
//!
//! The caller owns the playback sources themselves, the clock, and
//! URL parsing beyond what expiry extraction needs: a source is a
//! payload with the fields this module reads, `now` is passed in
//! milliseconds since the epoch (the JS `Date.now()` / `getTime()`),
//! and a missing or invalid expiry date is `None`. URLs are read as
//! absolute URLs with a scheme and `//` authority, which covers the
//! http(s) stream URLs yt-dlp returns; the JS `URL` parser also
//! accepts other shapes, whose expiries this port does not find.

const DEFAULT_EXPIRY_MARGIN_MS: f64 = 2.0 * 60.0 * 1000.0;
const DEFAULT_MAX_ENTRIES: usize = 50;

/// The fields of a yt-dlp playback source this cache reads, with the
/// source itself as `payload`.
#[derive(Debug, Clone, PartialEq)]
pub struct YtDlpPlaybackSource<T> {
    pub payload: T,
    /// The expiry date in milliseconds since the epoch.
    pub expiry_time_ms: Option<f64>,
    pub is_live: bool,
    pub incomplete: bool,
    pub subtitles_included: bool,
}

/// Whether a source can be reused until its expiry, less the margin.
pub fn is_yt_dlp_playback_source_cacheable<T>(
    source: &YtDlpPlaybackSource<T>,
    now_ms: f64,
    expiry_margin_ms: f64,
) -> bool {
    !source.is_live
        && !source.incomplete
        && source
            .expiry_time_ms
            .is_some_and(|expiry| expiry.is_finite() && now_ms < expiry - expiry_margin_ms)
}

/// The earliest expiry of the format URLs, in milliseconds since the
/// epoch (the JS returns a `Date`), or `None` when none expires.
pub fn get_earliest_yt_dlp_format_expiry(urls: &[&str]) -> Option<f64> {
    let mut earliest = f64::INFINITY;
    for url in urls {
        if let Some(expire) = get_yt_dlp_url_expiry(url) {
            earliest = earliest.min(expire);
        }
    }
    earliest.is_finite().then_some(earliest * 1000.0)
}

/// One format's URLs, as the external-media expiry reads them.
#[derive(Debug, Clone, Copy, Default)]
pub struct ExternalFormat<'a> {
    pub url: Option<&'a str>,
    pub manifest_url: Option<&'a str>,
}

/// The URLs of external media whose expiry bounds its metadata.
#[derive(Debug, Clone, Copy, Default)]
pub struct ExternalPlaybackInfo<'a> {
    pub hls_manifest_url: Option<&'a str>,
    pub formats: &'a [ExternalFormat<'a>],
    pub captions: Option<&'a [Option<&'a str>]>,
    pub caption_translations: Option<&'a [Option<&'a str>]>,
    /// Each stream request's fragment URLs, such as the storyboard's
    /// sprite sheets; `None` fragments are a request without any.
    pub stream_request_fragments: Option<&'a [Option<&'a [Option<&'a str>]>]>,
}

/// When yt-dlp's playback metadata of external media stops being
/// safely reusable, in milliseconds since the epoch.
pub fn get_external_yt_dlp_playback_info_expiry(info: &ExternalPlaybackInfo<'_>) -> Option<f64> {
    let mut urls: Vec<&str> = Vec::new();
    urls.extend(info.hls_manifest_url);
    for format in info.formats {
        urls.extend(format.url);
        urls.extend(format.manifest_url);
    }
    for caption in info
        .captions
        .unwrap_or(&[])
        .iter()
        .chain(info.caption_translations.unwrap_or(&[]))
    {
        urls.extend(*caption);
    }
    for fragments in info.stream_request_fragments.unwrap_or(&[]) {
        for fragment in fragments.unwrap_or(&[]) {
            urls.extend(*fragment);
        }
    }
    get_earliest_yt_dlp_format_expiry(&urls)
}

/// The expiry of one URL in seconds since the epoch, or `None` when
/// the URL has none: the `expire` query parameter, an `/expire/<n>/`
/// path segment, or the `expires` of Twitch's JSON access token in
/// the `token` (else `nauth`) query parameter.
fn get_yt_dlp_url_expiry(value: &str) -> Option<f64> {
    let (path, query) = split_url(value)?;
    if let Some(expire) = query_param(query, "expire").and_then(parse_js_int) {
        return Some(expire);
    }
    if let Some(expire) = path_expiry(path) {
        return Some(expire);
    }
    // Twitch's playlists carry a JSON access token. A present but
    // unreadable `token` does not fall through to `nauth`.
    let token = query_param(query, "token").or_else(|| query_param(query, "nauth"))?;
    json_number_field(&token, "expires")
}

/// Splits an absolute URL into path and query, like the JS `URL`
/// parser: a scheme, a `//` authority, then the path. `None` for
/// anything else, where `new URL` throws.
fn split_url(value: &str) -> Option<(&str, &str)> {
    let scheme_end = value.find(':')?;
    let scheme = &value[..scheme_end];
    let mut scheme_chars = scheme.chars();
    if !scheme_chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        || !scheme_chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let rest = value[scheme_end + 1..].strip_prefix("//")?;
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    if authority_end == 0 {
        return None;
    }
    let after_authority = &rest[authority_end..];
    let (path_and_query, _) = match after_authority.find('#') {
        Some(hash) => after_authority.split_at(hash),
        None => (after_authority, ""),
    };
    match path_and_query.find('?') {
        Some(question) => Some((&path_and_query[..question], &path_and_query[question + 1..])),
        None => Some((path_and_query, "")),
    }
}

/// The first value of a query parameter, percent-decoded like
/// `URLSearchParams.get`.
fn query_param(query: &str, name: &str) -> Option<String> {
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if percent_decode(key) == name {
            return Some(percent_decode(value));
        }
    }
    None
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => decoded.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| (byte as char).to_digit(16);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push((high * 16 + low) as u8);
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

/// The JS `parseInt` without a radix: leading whitespace and sign,
/// a `0x` hexadecimal prefix, then digits until the first other
/// character. `None` is `NaN`.
fn parse_js_int(value: String) -> Option<f64> {
    let value = value.trim_start();
    let (sign, rest) = match value.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, value.strip_prefix('+').unwrap_or(value)),
    };
    let (digits, radix) = match rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")) {
        Some(hex) => (hex, 16),
        None => (rest, 10),
    };
    let count = digits.chars().take_while(|c| c.is_digit(radix)).count();
    if count == 0 {
        return None;
    }
    let parsed: f64 = digits[..count].chars().fold(0.0, |total, c| {
        total * radix as f64 + c.to_digit(radix).expect("digit") as f64
    });
    Some(sign * parsed)
}

/// The JS `/\/expire\/(\d+)(?:\/|$)/` path match, parsed as an int.
fn path_expiry(path: &str) -> Option<f64> {
    let mut search_from = 0;
    while let Some(found) = path[search_from..].find("/expire/") {
        let digits_start = search_from + found + "/expire/".len();
        let digits = &path[digits_start..];
        let count = digits.bytes().take_while(u8::is_ascii_digit).count();
        if count > 0 && (digits.len() == count || digits.as_bytes()[count] == b'/') {
            return parse_js_int(digits[..count].to_string());
        }
        search_from = digits_start;
    }
    None
}

/// The numeric `field` of a JSON object, like `JSON.parse(token)?.expires`
/// kept only when it is a number. This reads the flat token objects
/// Twitch sends; a token that is not a JSON object has no expiry.
fn json_number_field(json: &str, field: &str) -> Option<f64> {
    let json = json.trim();
    if !json.starts_with('{') || !json.ends_with('}') {
        return None;
    }
    let key = format!("\"{field}\"");
    let at = json.find(&key)? + key.len();
    let rest = json[at..].trim_start().strip_prefix(':')?.trim_start();
    let count = rest
        .bytes()
        .take_while(|byte| {
            byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E')
        })
        .count();
    rest[..count].parse().ok()
}

#[derive(Debug)]
struct Entry<T> {
    cache_key: String,
    source: YtDlpPlaybackSource<T>,
}

/// The session cache of yt-dlp playback sources, least recently used
/// first. The caller passes `now_ms` to each operation instead of
/// the JS `now` callback.
#[derive(Debug)]
pub struct YtDlpPlaybackSourceCache<T> {
    expiry_margin_ms: f64,
    max_entries: usize,
    sources: Vec<(String, Entry<T>)>,
    // When the earliest cached source stops being usable. Removing entries
    // can leave it early, which only causes an extra sweep.
    next_expiry: f64,
    /// Counts the clears, so an extraction can tell whether one
    /// happened since it started.
    pub generation: u64,
}

impl<T> Default for YtDlpPlaybackSourceCache<T> {
    fn default() -> Self {
        Self::new(DEFAULT_EXPIRY_MARGIN_MS, DEFAULT_MAX_ENTRIES)
    }
}

impl<T> YtDlpPlaybackSourceCache<T> {
    pub fn new(expiry_margin_ms: f64, max_entries: usize) -> Self {
        Self {
            expiry_margin_ms,
            max_entries,
            sources: Vec::new(),
            next_expiry: f64::INFINITY,
            generation: 0,
        }
    }

    /// The cached source of a video, refreshing its position so the
    /// size limit evicts the least recently used source.
    pub fn get(
        &mut self,
        video_id: &str,
        cache_key: &str,
        now_ms: f64,
    ) -> Option<&YtDlpPlaybackSource<T>> {
        let index = self.usable_index(video_id, cache_key, now_ms)?;
        let entry = self.sources.remove(index);
        self.sources.push(entry);
        self.sources.last().map(|(_, entry)| &entry.source)
    }

    /// Caches a source; whether it was cached. A `max_entries` of 0
    /// keeps the one source just set, where the JS eviction loop
    /// would not terminate.
    pub fn set(
        &mut self,
        video_id: &str,
        cache_key: &str,
        source: YtDlpPlaybackSource<T>,
        now_ms: f64,
    ) -> bool {
        if !is_yt_dlp_playback_source_cacheable(&source, now_ms, self.expiry_margin_ms) {
            return false;
        }
        self.sources.retain(|(id, _)| id != video_id);
        // Reading a source drops it once expired, but a large playlist preload
        // would otherwise keep every unread one in memory for the session. Sweep
        // only once a source may have expired, so writes stay cheap.
        if now_ms >= self.next_expiry {
            self.next_expiry = f64::INFINITY;
            let margin = self.expiry_margin_ms;
            let mut next_expiry = f64::INFINITY;
            self.sources.retain(|(_, entry)| {
                if is_yt_dlp_playback_source_cacheable(&entry.source, now_ms, margin) {
                    let usable_until = entry.source.expiry_time_ms.expect("cacheable") - margin;
                    next_expiry = next_expiry.min(usable_until);
                    true
                } else {
                    false
                }
            });
            self.next_expiry = next_expiry;
        }
        while self.sources.len() >= self.max_entries && !self.sources.is_empty() {
            self.sources.remove(0);
        }
        let usable_until = source.expiry_time_ms.expect("cacheable") - self.expiry_margin_ms;
        self.next_expiry = self.next_expiry.min(usable_until);
        self.sources.push((
            video_id.to_string(),
            Entry {
                cache_key: cache_key.to_string(),
                source,
            },
        ));
        true
    }

    /// When a cached source stops being safely reusable, without
    /// changing its LRU position.
    pub fn get_usable_until(
        &mut self,
        video_id: &str,
        cache_key: &str,
        require_subtitles: bool,
        now_ms: f64,
    ) -> Option<f64> {
        let index = self.usable_index(video_id, cache_key, now_ms)?;
        let source = &self.sources[index].1.source;
        if require_subtitles && !source.subtitles_included {
            return None;
        }
        source
            .expiry_time_ms
            .map(|expiry| expiry - self.expiry_margin_ms)
    }

    /// The index of the entry while it can still be reused, dropping
    /// it otherwise.
    fn usable_index(&mut self, video_id: &str, cache_key: &str, now_ms: f64) -> Option<usize> {
        let index = self.sources.iter().position(|(id, _)| id == video_id)?;
        let entry = &self.sources[index].1;
        let usable = entry.cache_key == cache_key
            && !entry.source.incomplete
            && entry.source.expiry_time_ms.is_some_and(|expiry| {
                expiry.is_finite() && now_ms < expiry - self.expiry_margin_ms
            });
        if usable {
            Some(index)
        } else {
            self.sources.remove(index);
            None
        }
    }

    /// Expands the session cache for an explicit playlist preload.
    /// Automatic preloading remains within the normal entry limit.
    /// A non-integer count is ignored, like the JS `Number.isInteger`.
    pub fn ensure_capacity(&mut self, entries: f64) {
        if entries.fract() == 0.0 && entries > self.max_entries as f64 {
            self.max_entries = entries as usize;
        }
    }

    /// Whether a source was removed.
    pub fn delete(&mut self, video_id: &str) -> bool {
        let before = self.sources.len();
        self.sources.retain(|(id, _)| id != video_id);
        self.sources.len() != before
    }

    /// Also keeps extractions that started before from being cached,
    /// see `generation`. Whether any sources were removed.
    pub fn clear(&mut self) -> bool {
        let changed = !self.sources.is_empty();
        self.sources.clear();
        self.generation += 1;
        changed
    }

    /// The cached video IDs, least recently used first.
    pub fn video_ids(&self) -> Vec<&str> {
        self.sources.iter().map(|(id, _)| id.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(expiry_time_ms: Option<f64>) -> YtDlpPlaybackSource<()> {
        YtDlpPlaybackSource {
            payload: (),
            expiry_time_ms,
            is_live: false,
            incomplete: false,
            subtitles_included: false,
        }
    }

    #[test]
    fn uses_the_earliest_expiry_from_the_yt_dlp_formats() {
        // Mirrors `tests/unit/yt-dlp-playback-cache.test.mjs`.
        assert_eq!(
            get_earliest_yt_dlp_format_expiry(&[
                "https://example.com/videoplayback?expire=2000",
                "https://example.com/videoplayback?expire=1000",
                "https://example.com/videoplayback",
            ]),
            Some(1000.0 * 1000.0)
        );
        assert_eq!(
            get_earliest_yt_dlp_format_expiry(&[
                "https://example.com/api/manifest/hls_playlist/expire/2000/master.m3u8",
            ]),
            Some(2000.0 * 1000.0)
        );
    }

    #[test]
    fn reads_external_expiry_from_stream_urls_and_twitch_tokens() {
        let token = |expires: u64| {
            format!("%7B%22channel%22%3A%22example%22%2C%22expires%22%3A{expires}%7D")
        };
        let hls = format!(
            "https://usher.example/api/channel/hls/example.m3u8?sig=abc&token={}",
            token(3000)
        );
        let manifest = format!("https://usher.example/vod/1.m3u8?nauth={}", token(2000));
        assert_eq!(
            get_external_yt_dlp_playback_info_expiry(&ExternalPlaybackInfo {
                hls_manifest_url: Some(&hls),
                formats: &[
                    ExternalFormat {
                        url: Some("https://playlist.example/v1/playlist/opaque.m3u8"),
                        manifest_url: Some(&manifest),
                    },
                    ExternalFormat {
                        url: Some("https://cdn.example/video.mp4?token=opaque"),
                        manifest_url: None,
                    },
                ],
                ..Default::default()
            }),
            Some(2000.0 * 1000.0)
        );
        let hls = format!(
            "https://usher.example/api/channel/hls/example.m3u8?token={}",
            token(3000)
        );
        assert_eq!(
            get_external_yt_dlp_playback_info_expiry(&ExternalPlaybackInfo {
                hls_manifest_url: Some(&hls),
                captions: Some(&[Some("https://captions.example/en.vtt?expire=1500")]),
                caption_translations: Some(&[]),
                ..Default::default()
            }),
            Some(1500.0 * 1000.0),
            "captions expire with the metadata too"
        );
        assert_eq!(
            get_external_yt_dlp_playback_info_expiry(&ExternalPlaybackInfo {
                formats: &[ExternalFormat {
                    url: Some("https://cdn.example/video.mp4?expire=3000"),
                    manifest_url: None,
                }],
                stream_request_fragments: Some(&[Some(&[Some(
                    "https://sprites.example/0.jpg?expire=1200"
                )])]),
                ..Default::default()
            }),
            Some(1200.0 * 1000.0),
            "so do the storyboard's sprite sheets"
        );
        assert_eq!(
            get_external_yt_dlp_playback_info_expiry(&ExternalPlaybackInfo {
                formats: &[ExternalFormat {
                    url: Some("https://cdn.example/video.mp4"),
                    manifest_url: None,
                }],
                ..Default::default()
            }),
            None,
            "media whose URLs do not expire is not cached, since it would never be refreshed"
        );
    }

    #[test]
    fn reuses_dash_sources_until_the_early_expiry_margin() {
        let mut now = 1_000_000.0;
        let mut cache = YtDlpPlaybackSourceCache::new(120_000.0, DEFAULT_MAX_ENTRIES);
        cache.set("video", "settings", source(Some(now + 300_000.0)), now);
        assert!(cache.get("video", "settings", now).is_some());

        now += 180_000.0;
        assert!(cache.get("video", "settings", now).is_none());
    }

    #[test]
    fn does_not_cache_sources_without_a_safely_usable_expiry() {
        let now = 1_000_000.0;
        let mut cache = YtDlpPlaybackSourceCache::new(120_000.0, DEFAULT_MAX_ENTRIES);
        cache.set("missing-expiry", "settings", source(None), now);
        cache.set("near-expiry", "settings", source(Some(now + 60_000.0)), now);
        assert!(cache.get("missing-expiry", "settings", now).is_none());
        assert!(cache.get("near-expiry", "settings", now).is_none());

        let mut live = source(Some(now + 300_000.0));
        live.is_live = true;
        assert!(!cache.set("live", "settings", live, now));
    }

    #[test]
    fn does_not_cache_a_playable_source_from_incomplete_extraction() {
        let mut cache = YtDlpPlaybackSourceCache::default();
        let mut partial = source(Some(1_000_000.0));
        partial.incomplete = true;
        assert!(!cache.set("partial", "settings", partial, 0.0));
        assert!(cache.get("partial", "settings", 0.0).is_none());
    }

    #[test]
    fn evicts_the_least_recently_used_source_at_the_size_limit() {
        let mut cache = YtDlpPlaybackSourceCache::new(DEFAULT_EXPIRY_MARGIN_MS, 2);
        cache.set("first", "settings", source(Some(1_000_000.0)), 0.0);
        cache.set("second", "settings", source(Some(1_000_000.0)), 0.0);
        assert!(cache.get("first", "settings", 0.0).is_some());
        cache.set("third", "settings", source(Some(1_000_000.0)), 0.0);

        assert!(cache.get("first", "settings", 0.0).is_some());
        assert!(cache.get("second", "settings", 0.0).is_none());
        assert!(cache.get("third", "settings", 0.0).is_some());
    }

    #[test]
    fn can_reserve_enough_entries_for_an_explicit_playlist_preload() {
        let mut cache = YtDlpPlaybackSourceCache::new(DEFAULT_EXPIRY_MARGIN_MS, 2);
        cache.ensure_capacity(3.0);
        cache.ensure_capacity(2.5);
        for id in ["first", "second", "third"] {
            cache.set(id, "settings", source(Some(1_000_000.0)), 0.0);
        }
        for id in ["first", "second", "third"] {
            assert_eq!(
                cache
                    .get(id, "settings", 0.0)
                    .and_then(|s| s.expiry_time_ms),
                Some(1_000_000.0)
            );
        }
    }

    #[test]
    fn reports_when_a_cached_source_stops_being_safely_reusable() {
        let mut now = 1_000_000.0;
        let mut cache = YtDlpPlaybackSourceCache::new(120_000.0, DEFAULT_MAX_ENTRIES);
        let mut cached = source(Some(now + 300_000.0));
        cached.subtitles_included = true;
        cache.set("video", "settings", cached, now);

        assert_eq!(
            cache.get_usable_until("video", "settings", true, now),
            Some(now + 180_000.0)
        );
        now += 180_000.0;
        assert_eq!(cache.get_usable_until("video", "settings", true, now), None);

        // A preloaded source reports its eviction the same way.
        let mut cache = YtDlpPlaybackSourceCache::new(DEFAULT_EXPIRY_MARGIN_MS, 1);
        cache.set("playlist-video", "settings", source(Some(1_000_000.0)), 0.0);
        assert_eq!(
            cache.get_usable_until("playlist-video", "settings", false, 0.0),
            Some(880_000.0)
        );
        cache.set("other-video", "settings", source(Some(1_000_000.0)), 0.0);
        assert_eq!(
            cache.get_usable_until("playlist-video", "settings", false, 0.0),
            None
        );
        // Subtitles are required only when asked.
        assert_eq!(
            cache.get_usable_until("other-video", "settings", true, 0.0),
            None
        );
    }

    #[test]
    fn settings_delete_and_clear_invalidate_sources() {
        let mut cache = YtDlpPlaybackSourceCache::default();
        cache.set("video", "old-settings", source(Some(1_000_000.0)), 0.0);
        assert!(cache.get("video", "new-settings", 0.0).is_none());

        cache.set("video", "settings", source(Some(1_000_000.0)), 0.0);
        assert!(cache.delete("video"));
        assert!(!cache.delete("video"));
        assert!(cache.get("video", "settings", 0.0).is_none());

        cache.set("first", "settings", source(Some(1_000_000.0)), 0.0);
        cache.set("second", "settings", source(Some(1_000_000.0)), 0.0);
        let generation = cache.generation;
        assert!(cache.clear());
        assert_eq!(cache.generation, generation + 1);
        assert!(cache.get("first", "settings", 0.0).is_none());
        assert!(cache.get("second", "settings", 0.0).is_none());
        assert!(!cache.clear());
    }

    #[test]
    fn drops_expired_sources_never_read_again_when_caching_another() {
        let mut now = 1_000_000.0;
        let mut cache = YtDlpPlaybackSourceCache::new(0.0, DEFAULT_MAX_ENTRIES);
        cache.ensure_capacity(100.0);
        for index in 0..100 {
            cache.set(
                &format!("preloaded-{index}"),
                "settings",
                source(Some(now + 1000.0)),
                now,
            );
        }
        now += 1000.0;
        cache.set("video", "settings", source(Some(now + 1000.0)), now);
        assert_eq!(cache.video_ids(), ["video"]);

        // Before the earliest expiry, writes do not sweep: an expired
        // entry with a later usable-until than the sweep point stays
        // until its own read drops it.
        let mut cache = YtDlpPlaybackSourceCache::new(0.0, DEFAULT_MAX_ENTRIES);
        cache.set("early", "settings", source(Some(1000.0)), 0.0);
        cache.set("late", "settings", source(Some(60_000.0)), 0.0);
        cache.set("video", "settings", source(Some(60_000.0)), 500.0);
        assert_eq!(cache.video_ids(), ["early", "late", "video"]);
        cache.set("other", "settings", source(Some(60_000.0)), 1000.0);
        assert_eq!(cache.video_ids(), ["late", "video", "other"]);
    }
}
