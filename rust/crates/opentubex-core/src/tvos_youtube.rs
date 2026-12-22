//! Port of the pure decisions in `src/tvos/youtube.js`, the YouTube part
//! of the Apple TV app's core API.
//!
//! Caller boundary: the local API calls (`getLocal*`, playlist/watch-next
//! parsing), the store (thumbnail preference, history, profile, settings),
//! i18n view-count text, relative-time formatting, and thumbnail URL
//! building stay with the caller. This module carries the continuation
//! token store, value coercion, list-item classification, caption and
//! chapter shaping, playability errors, and resume decisions. There is
//! no JavaScript unit test for this file; tests follow the source.

use std::collections::VecDeque;

/// Continuations kept alive; older lists are evicted first.
pub const MAX_CONTINUATIONS: usize = 50;
/// A finished (or nearly finished) video starts over.
pub const RESUME_END_MARGIN_SECONDS: f64 = 10.0;
/// Extra pages `channelMore` scans past already-shown videos.
pub const CHANNEL_MORE_MAX_EXTRA_PAGES: usize = 4;

/// One remembered continuation. `data` is the caller's opaque
/// youtubei.js object; `offset` is set for playlist continuations.
#[derive(Clone, Debug, PartialEq)]
pub struct Continuation<T> {
    pub kind: String,
    pub data: T,
    pub offset: Option<usize>,
}

/// Token store for continuations, mirroring the module-level `Map`.
/// Tokens are `kind:n` with `n` counting up from 1, and inserting past
/// [`MAX_CONTINUATIONS`] evicts the oldest entries.
#[derive(Debug)]
pub struct Continuations<T> {
    entries: VecDeque<(String, Continuation<T>)>,
    next: u64,
}

impl<T> Default for Continuations<T> {
    fn default() -> Self {
        Self {
            entries: VecDeque::new(),
            next: 1,
        }
    }
}

impl<T> Continuations<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// `rememberContinuation`: falsy data (the caller passes `None`)
    /// yields no token; otherwise the token is minted and the store is
    /// trimmed to [`MAX_CONTINUATIONS`], oldest first.
    pub fn remember(
        &mut self,
        kind: &str,
        data: Option<T>,
        offset: Option<usize>,
    ) -> Option<String> {
        let data = data?;
        let token = format!("{kind}:{}", self.next);
        self.next += 1;
        self.entries.push_back((
            token.clone(),
            Continuation {
                kind: kind.to_string(),
                data,
                offset,
            },
        ));
        while self.entries.len() > MAX_CONTINUATIONS {
            self.entries.pop_front();
        }
        Some(token)
    }

    /// The `continueList` lookup: the continuation only counts when it
    /// exists and its kind matches. It is not removed here, so a failed
    /// load can be retried; call [`Continuations::finish`] after success.
    pub fn get(&self, token: &str, kind: &str) -> Option<&Continuation<T>> {
        self.entries
            .iter()
            .find(|(key, _)| key == token)
            .map(|(_, value)| value)
            .filter(|value| value.kind == kind)
    }

    /// Removes a continuation after its page loaded (`continueList`
    /// deletes only on success).
    pub fn finish(&mut self, token: &str) {
        self.entries.retain(|(key, _)| key != token);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Error thrown when a list can no longer be continued.
pub const CONTINUATION_ERROR: &str = "This list can no longer be continued";

/// `httpsUrl`: empty or missing URLs stay missing; protocol-relative
/// URLs gain `https:`.
pub fn https_url(url: Option<&str>) -> Option<String> {
    match url {
        None | Some("") => None,
        Some(url) if url.starts_with("//") => Some(format!("https:{url}")),
        Some(url) => Some(url.to_string()),
    }
}

/// A raw JSON-ish value for [`number_or_undefined`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RawValue<'a> {
    Text(&'a str),
    Number(f64),
    Other,
}

/// `numberOrUndefined`: non-empty strings go through JS `Number(...)`
/// (so surrounding whitespace is fine and junk becomes `NaN`), other
/// values pass through; only finite numbers survive.
pub fn number_or_undefined(value: RawValue<'_>) -> Option<f64> {
    let number = match value {
        RawValue::Text("") => return None,
        RawValue::Text(text) => parse_js_number(text),
        RawValue::Number(number) => number,
        RawValue::Other => return None,
    };
    number.is_finite().then_some(number)
}

/// The subset of JS `Number(string)` the counts here need: trimmed
/// decimal, `Infinity`, and hex/octal/binary literals; anything else is
/// `NaN`. An all-whitespace string is `0` in JS.
fn parse_js_number(text: &str) -> f64 {
    let text = text.trim();
    if text.is_empty() {
        return 0.0;
    }
    match text {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    for (prefix, radix) in [
        ("0x", 16),
        ("0X", 16),
        ("0o", 8),
        ("0O", 8),
        ("0b", 2),
        ("0B", 2),
    ] {
        if let Some(digits) = text.strip_prefix(prefix) {
            return i64::from_str_radix(digits, radix).map_or(f64::NAN, |n| n as f64);
        }
    }
    text.parse::<f64>().unwrap_or(f64::NAN)
}

/// Playlist `videoCount`: the number itself, else the digits of its
/// string form (`"1,234 videos"` counts as 1234).
pub fn playlist_video_count(raw: RawValue<'_>, raw_text: Option<&str>) -> Option<f64> {
    number_or_undefined(raw).or_else(|| {
        let digits: String = raw_text?.chars().filter(char::is_ascii_digit).collect();
        number_or_undefined(RawValue::Text(&digits))
    })
}

/// What `toListItem` makes of an entry. Shorts and entries without the
/// ID their kind needs are dropped (`null`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListItemKind {
    Video,
    Channel,
    Playlist,
    Dropped,
}

/// Classifies one parsed list entry by its `type` and ID presence.
/// `is_short` only matters for videos.
pub fn list_item_kind(item_type: Option<&str>, has_id: bool, is_short: bool) -> ListItemKind {
    match item_type {
        Some("video") if has_id && !is_short => ListItemKind::Video,
        Some("channel") if has_id => ListItemKind::Channel,
        Some("playlist") if has_id => ListItemKind::Playlist,
        _ => ListItemKind::Dropped,
    }
}

/// `searchSuggestions` skips the lookup for a blank query.
pub fn should_search_suggestions(query: &str) -> bool {
    !query.trim().is_empty()
}

/// `isSubscribed`: any subscription with the channel's ID; no profile
/// or no subscriptions means false.
pub fn is_subscribed<'a>(
    subscription_ids: Option<impl IntoIterator<Item = &'a str>>,
    channel_id: &str,
) -> bool {
    subscription_ids.is_some_and(|ids| ids.into_iter().any(|id| id == channel_id))
}

/// One caption track as `captionsOf` shapes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caption {
    pub url: String,
    pub label: String,
    pub language_code: String,
    pub is_automatic: bool,
}

/// A raw youtubei.js caption track.
#[derive(Clone, Copy, Debug)]
pub struct CaptionTrack<'a> {
    pub base_url: &'a str,
    pub name: Option<&'a str>,
    pub language_code: &'a str,
    pub kind: Option<&'a str>,
}

/// `captionsOf`: forces `fmt=vtt` (appending it when no `fmt=` is
/// present, replacing the first one otherwise), labels fall back to
/// the language code, and automatic (`asr`) tracks sort last, stably.
pub fn captions_of(tracks: Option<&[CaptionTrack<'_>]>) -> Vec<Caption> {
    let mut captions: Vec<Caption> = tracks
        .unwrap_or_default()
        .iter()
        .map(|track| {
            let with_fmt = if track.base_url.contains("fmt=") {
                track.base_url.to_string()
            } else {
                format!("{}&fmt=vtt", track.base_url)
            };
            Caption {
                url: replace_first_fmt(&with_fmt),
                label: track.name.unwrap_or(track.language_code).to_string(),
                language_code: track.language_code.to_string(),
                is_automatic: track.kind == Some("asr"),
            }
        })
        .collect();
    captions.sort_by_key(|caption| caption.is_automatic);
    captions
}

/// The JS `.replace(/([?&])fmt=[^&]*/, '$1fmt=vtt')` step.
fn replace_first_fmt(url: &str) -> String {
    let bytes = url.as_bytes();
    for index in 0..bytes.len().saturating_sub(4) {
        if (bytes[index] == b'?' || bytes[index] == b'&') && &url[index + 1..index + 5] == "fmt=" {
            let value_end = url[index + 5..]
                .find('&')
                .map_or(url.len(), |end| index + 5 + end);
            return format!("{}fmt=vtt{}", &url[..=index], &url[value_end..]);
        }
    }
    url.to_string()
}

/// One chapter as `chaptersOf` shapes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    pub title: String,
    pub start_seconds: f64,
}

/// A raw markers-map entry: its key and, when present, its chapters as
/// `(title, time_range_start_millis)` pairs.
pub struct Marker<'a> {
    pub key: &'a str,
    pub chapters: Option<&'a [(Option<&'a str>, f64)]>,
}

/// `chaptersOf`: the first description or auto chapters marker wins;
/// titles default to empty and millis become seconds.
pub fn chapters_of(markers: &[Marker<'_>]) -> Vec<Chapter> {
    let Some(chapters) = markers
        .iter()
        .find(|marker| matches!(marker.key, "DESCRIPTION_CHAPTERS" | "AUTO_CHAPTERS"))
        .and_then(|marker| marker.chapters)
    else {
        return Vec::new();
    };
    chapters
        .iter()
        .map(|(title, millis)| Chapter {
            title: title.unwrap_or_default().to_string(),
            start_seconds: millis / 1000.0,
        })
        .collect()
}

/// The `playback` playability gate: `OK` and `LIVE_STREAM_OFFLINE`
/// pass; anything else is an error message of reason, plus the
/// subreason after a colon when there is one. An empty reason falls
/// back to the generic message (JS `||`).
pub fn playability_error(
    status: Option<&str>,
    reason: Option<&str>,
    subreason: Option<&str>,
) -> Option<String> {
    if matches!(status, Some("OK" | "LIVE_STREAM_OFFLINE")) {
        return None;
    }
    let reason = reason
        .filter(|reason| !reason.is_empty())
        .unwrap_or("This video is unavailable");
    Some(match subreason.filter(|sub| !sub.is_empty()) {
        Some(subreason) => format!("{reason}: {subreason}"),
        None => reason.to_string(),
    })
}

/// `resumeSeconds`: only when there is history, a non-zero length, and
/// progress stops more than [`RESUME_END_MARGIN_SECONDS`] before the
/// end; a finished video starts over.
pub fn resume_seconds(watch_progress: Option<f64>, length_seconds: Option<f64>) -> Option<f64> {
    let (progress, length) = (watch_progress?, length_seconds?);
    (length != 0.0 && progress < length - RESUME_END_MARGIN_SECONDS).then_some(progress)
}

/// Whether `channelMore` must fetch another page: the current page
/// added nothing new, more pages exist, and the scan cap is not hit.
/// `pages` counts pages already examined starting at 0, as in the
/// source loop.
pub fn channel_more_needs_another_page(
    new_videos: usize,
    has_continuation: bool,
    pages: usize,
) -> bool {
    new_videos == 0 && has_continuation && pages != CHANNEL_MORE_MAX_EXTRA_PAGES
}

/// Whether `channel` offers an uploads continuation: the uploads
/// playlist's first page covers at least the shown videos, or it has
/// a continuation of its own.
pub fn channel_offers_continuation(
    shown_videos: usize,
    first_page_videos: usize,
    has_continuation: bool,
) -> bool {
    shown_videos > 0 && (first_page_videos >= shown_videos || has_continuation)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continuations_mint_tokens_and_evict_oldest() {
        let mut store: Continuations<i32> = Continuations::new();
        assert_eq!(store.remember("search", None, None), None);
        assert_eq!(
            store.remember("search", Some(1), None).as_deref(),
            Some("search:1")
        );
        assert_eq!(
            store.remember("playlist", Some(2), Some(30)).as_deref(),
            Some("playlist:2")
        );
        assert_eq!(
            store.get("playlist:2", "playlist").unwrap().offset,
            Some(30)
        );
        assert!(store.get("playlist:2", "search").is_none());
        assert!(store.get("search:99", "search").is_none());
        // A failed load keeps the token; finishing removes it.
        store.finish("search:1");
        assert!(store.get("search:1", "search").is_none());
        for value in 0..60 {
            store.remember("search", Some(value), None);
        }
        assert_eq!(store.len(), MAX_CONTINUATIONS);
        assert!(store.get("playlist:2", "playlist").is_none());
    }

    #[test]
    fn coercion_and_urls_follow_js() {
        assert_eq!(https_url(None), None);
        assert_eq!(https_url(Some("")), None);
        assert_eq!(
            https_url(Some("//i.ytimg.com/x.jpg")).as_deref(),
            Some("https://i.ytimg.com/x.jpg")
        );
        assert_eq!(
            https_url(Some("https://a/b")).as_deref(),
            Some("https://a/b")
        );
        assert_eq!(number_or_undefined(RawValue::Text(" 42 ")), Some(42.0));
        assert_eq!(number_or_undefined(RawValue::Text("")), None);
        assert_eq!(number_or_undefined(RawValue::Text("abc")), None);
        assert_eq!(number_or_undefined(RawValue::Text(" ")), Some(0.0));
        assert_eq!(number_or_undefined(RawValue::Number(f64::INFINITY)), None);
        assert_eq!(number_or_undefined(RawValue::Other), None);
        assert_eq!(
            playlist_video_count(RawValue::Text("1,234 videos"), Some("1,234 videos")),
            Some(1234.0)
        );
        assert_eq!(
            playlist_video_count(RawValue::Number(7.0), Some("7")),
            Some(7.0)
        );
        assert_eq!(playlist_video_count(RawValue::Other, None), None);
    }

    #[test]
    fn list_items_drop_shorts_and_id_less_entries() {
        assert_eq!(
            list_item_kind(Some("video"), true, false),
            ListItemKind::Video
        );
        assert_eq!(
            list_item_kind(Some("video"), true, true),
            ListItemKind::Dropped
        );
        assert_eq!(
            list_item_kind(Some("video"), false, false),
            ListItemKind::Dropped
        );
        assert_eq!(
            list_item_kind(Some("channel"), true, false),
            ListItemKind::Channel
        );
        assert_eq!(
            list_item_kind(Some("playlist"), false, false),
            ListItemKind::Dropped
        );
        assert_eq!(
            list_item_kind(Some("movie"), true, false),
            ListItemKind::Dropped
        );
        assert_eq!(list_item_kind(None, true, false), ListItemKind::Dropped);
        assert!(!should_search_suggestions("  "));
        assert!(should_search_suggestions(" lofi "));
        assert!(is_subscribed(Some(["UCa", "UCb"]), "UCb"));
        assert!(!is_subscribed(None::<[&str; 0]>, "UCb"));
    }

    #[test]
    fn captions_force_vtt_and_sort_automatic_last() {
        let tracks = [
            CaptionTrack {
                base_url: "https://x/timedtext?lang=en",
                name: None,
                language_code: "en",
                kind: Some("asr"),
            },
            CaptionTrack {
                base_url: "https://x/timedtext?fmt=srv3&lang=de",
                name: Some("Deutsch"),
                language_code: "de",
                kind: None,
            },
            CaptionTrack {
                base_url: "https://x/timedtext?lang=fr&fmt=json3",
                name: Some("Français"),
                language_code: "fr",
                kind: None,
            },
        ];
        let captions = captions_of(Some(&tracks));
        assert_eq!(captions[0].url, "https://x/timedtext?fmt=vtt&lang=de");
        assert_eq!(captions[1].url, "https://x/timedtext?lang=fr&fmt=vtt");
        assert_eq!(captions[2].url, "https://x/timedtext?lang=en&fmt=vtt");
        assert_eq!(captions[2].label, "en");
        assert!(captions[2].is_automatic);
        assert!(captions_of(None).is_empty());
    }

    #[test]
    fn chapters_playability_and_resume() {
        let markers = [
            Marker {
                key: "HEATSEEKER",
                chapters: Some(&[(Some("Hot"), 0.0)]),
            },
            Marker {
                key: "AUTO_CHAPTERS",
                chapters: Some(&[(Some("Intro"), 0.0), (None, 65_500.0)]),
            },
            Marker {
                key: "DESCRIPTION_CHAPTERS",
                chapters: Some(&[(Some("Later"), 1.0)]),
            },
        ];
        let chapters = chapters_of(&markers);
        assert_eq!(chapters.len(), 2);
        assert_eq!(
            chapters[1],
            Chapter {
                title: String::new(),
                start_seconds: 65.5
            }
        );
        assert!(chapters_of(&[]).is_empty());

        assert_eq!(playability_error(Some("OK"), None, None), None);
        assert_eq!(
            playability_error(Some("LIVE_STREAM_OFFLINE"), None, None),
            None
        );
        assert_eq!(
            playability_error(Some("LOGIN_REQUIRED"), Some("Sign in"), Some("Age")).as_deref(),
            Some("Sign in: Age")
        );
        assert_eq!(
            playability_error(None, Some(""), None).as_deref(),
            Some("This video is unavailable")
        );

        assert_eq!(resume_seconds(Some(30.0), Some(100.0)), Some(30.0));
        assert_eq!(resume_seconds(Some(90.0), Some(100.0)), None);
        assert_eq!(resume_seconds(Some(30.0), Some(0.0)), None);
        assert_eq!(resume_seconds(None, Some(100.0)), None);
    }

    #[test]
    fn channel_paging_decisions() {
        assert!(channel_more_needs_another_page(0, true, 0));
        assert!(!channel_more_needs_another_page(3, true, 0));
        assert!(!channel_more_needs_another_page(0, false, 0));
        assert!(!channel_more_needs_another_page(0, true, 4));
        assert!(channel_offers_continuation(10, 10, false));
        assert!(channel_offers_continuation(10, 3, true));
        assert!(!channel_offers_continuation(10, 3, false));
        assert!(!channel_offers_continuation(0, 0, true));
    }
}
