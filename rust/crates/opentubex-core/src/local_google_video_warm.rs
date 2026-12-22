//! Warming the googlevideo connection ahead of playback, ported from
//! `warmGoogleVideoConnection`, `setMediaIntent`, and
//! `prefetchLocalVideoStreams` in `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: the media prefix prefetch itself (ported in
//! `media_prefix_prefetch`), the one-byte fetch, the store, and the
//! unreachable-host rewrite stay with the caller, which supplies the
//! format facts, settings, and history entry these decisions read and
//! performs the plan they name. `now_ms` is `Date.now()`. No
//! JavaScript unit test covers this warming directly, so the tests
//! follow the source branches.

/// Browsers close a connection that nothing used after about ten
/// seconds, so a host is warmed at most this often.
pub const GOOGLE_VIDEO_WARM_INTERVAL_MS: i64 = 5000;

/// Which predicted video a warm is for: the one the viewer most
/// recently pressed or opened, or the one expected to play next, such
/// as the next Short.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WarmKind {
    #[default]
    Intent,
    Upcoming,
}

/// The video the viewer most recently pressed or opened and the one
/// expected to play next, whose media the prefix cache fetches ahead.
/// Opening a video also stops prefetching the one they left, which
/// the caller does with its prefix cache when the intent changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaIntent {
    pub intent_video_id: Option<String>,
    pub upcoming_video_id: Option<String>,
}

impl MediaIntent {
    /// Records the video the viewer opens.
    pub fn set_intent(&mut self, video_id: &str) {
        self.intent_video_id = Some(video_id.to_owned());
    }

    /// Records the video expected to play next.
    pub fn set_upcoming(&mut self, video_id: &str) {
        self.upcoming_video_id = Some(video_id.to_owned());
    }

    fn current(&self, kind: WarmKind) -> Option<&str> {
        match kind {
            WarmKind::Intent => self.intent_video_id.as_deref(),
            WarmKind::Upcoming => self.upcoming_video_id.as_deref(),
        }
    }
}

/// One adaptive format, reduced to what warming reads: whether its
/// URL is a string, whether it is an audio format, and
/// `Number(format.indexRange?.end)`, NaN when there is no range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarmFormat<'a> {
    pub url: Option<&'a str>,
    pub is_audio: bool,
    pub index_range_end: f64,
}

/// The history entry of the video, reduced to what warming reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WarmHistoryEntry {
    pub is_watched: bool,
    /// `Number(historyEntry.watchProgress)`, NaN when unreadable.
    pub watch_progress: f64,
}

/// Everything `warmGoogleVideoConnection` reads besides the formats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarmInputs<'a> {
    pub video_id: &'a str,
    pub kind: WarmKind,
    /// Only open the connection, for loads that will not play right
    /// away. It also lets an intent warm through for a video the
    /// viewer has since left.
    pub connection_only: bool,
    /// Where playback starts, when the caller knows; `None` falls
    /// back to the history position.
    pub start_time: Option<f64>,
    /// Whether only the index is prefetched; `None` decides from the
    /// kind and the data-saving settings.
    pub index_only: Option<bool>,
    pub remember_history: bool,
    pub history_entry: Option<WarmHistoryEntry>,
    /// `store.getters.getBufferAhead`, in seconds.
    pub buffer_ahead: f64,
    /// `navigator.connection.saveData`.
    pub save_data: bool,
    pub is_electron: bool,
    pub is_android: bool,
}

/// What warming does.
#[derive(Clone, Debug, PartialEq)]
pub enum WarmPlan {
    /// Nothing: a late response for a video the viewer has left, a
    /// platform that does not warm connections, no usable format URL,
    /// or a host warmed within the interval.
    Skip,
    /// Prefetch the predicted starting tracks' initial bytes through
    /// the media prefix cache, starting where playback will.
    Prefetch {
        start_time: f64,
        /// The start time was given, not taken from history.
        exact_start: bool,
        index_only: bool,
    },
    /// Open the connection with a one-byte range request to this URL,
    /// whose `range` parameter is already set, and remember the host
    /// as warmed now.
    WarmConnection { url: String, host: String },
}

/// Hosts warmed recently, with when, as the source's map.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WarmedHosts {
    entries: Vec<(String, i64)>,
}

impl WarmedHosts {
    pub fn new() -> Self {
        Self::default()
    }

    fn last_warmed(&self, host: &str) -> Option<i64> {
        self.entries
            .iter()
            .find(|(name, _)| name == host)
            .map(|(_, at)| *at)
    }

    fn record(&mut self, host: &str, now_ms: i64) {
        match self.entries.iter_mut().find(|(name, _)| name == host) {
            Some(entry) => entry.1 = now_ms,
            None => self.entries.push((host.to_owned(), now_ms)),
        }
    }
}

/// `warmGoogleVideoConnection`: starts streaming the initial bytes
/// of a visionOS response's predicted starting tracks when the
/// formats carry byte ranges, and falls back to a one-byte
/// connection warm when they do not. `warm_url` is the chosen
/// format's URL after the caller's unreachable-host rewrite, already
/// parsed and normalized as `new URL` leaves it; the audio format is
/// preferred for the connection warm, as in the source. The chosen
/// format is reported through [`connection_warm_format`] so the
/// caller rewrites the right URL.
pub fn warm_google_video_connection(
    intent: &MediaIntent,
    warmed: &mut WarmedHosts,
    formats: &[WarmFormat<'_>],
    inputs: &WarmInputs<'_>,
    warm_url: Option<&str>,
    now_ms: i64,
) -> WarmPlan {
    // A late response for a video the viewer has since left must not
    // replace the current one's prefetch, nor may one for a video
    // that is no longer next replace the newer upcoming prefetch. A
    // connection-only intent warm is exempt: it replaces nothing.
    let current = intent.current(inputs.kind);
    match inputs.kind {
        WarmKind::Intent if !inputs.connection_only && current != Some(inputs.video_id) => {
            return WarmPlan::Skip;
        }
        WarmKind::Upcoming if current != Some(inputs.video_id) => {
            return WarmPlan::Skip;
        }
        _ => {}
    }

    let has_byte_ranges = formats
        .iter()
        .any(|format| format.url.is_some() && format.index_range_end > 0.0);
    if has_byte_ranges && !inputs.connection_only {
        // Shorts start where the viewer left them in the feed, not at
        // their history position, so a given start time wins. History
        // counts only when it is remembered, no start was given, the
        // video is unwatched, and more than two seconds were watched.
        let history_start_time = match inputs.history_entry {
            Some(entry)
                if !inputs.video_id.is_empty()
                    && inputs.remember_history
                    && inputs.start_time.is_none()
                    && !entry.is_watched
                    && entry.watch_progress > 2.0 =>
            {
                entry.watch_progress
            }
            _ => 0.0,
        };
        let save_data = inputs.buffer_ahead <= 15.0 || inputs.save_data;
        return WarmPlan::Prefetch {
            start_time: inputs.start_time.unwrap_or(history_start_time),
            exact_start: inputs.start_time.is_some(),
            index_only: inputs
                .index_only
                .unwrap_or(inputs.kind == WarmKind::Upcoming && save_data),
        };
    }

    if !inputs.is_electron && !inputs.is_android {
        return WarmPlan::Skip;
    }
    let Some(warm_url) = warm_url else {
        return WarmPlan::Skip;
    };
    let Some(host) = url_host(warm_url) else {
        return WarmPlan::Skip;
    };
    if let Some(last_warmed) = warmed.last_warmed(&host) {
        if now_ms - last_warmed < GOOGLE_VIDEO_WARM_INTERVAL_MS {
            return WarmPlan::Skip;
        }
    }
    warmed.record(&host, now_ms);
    WarmPlan::WarmConnection {
        url: with_range_parameter(warm_url),
        host,
    }
}

/// The format whose URL the connection warm opens: the first audio
/// format, or the first format when there is none. Its URL may still
/// be missing, which the warm then skips.
pub fn connection_warm_format<'a>(formats: &[WarmFormat<'a>]) -> Option<WarmFormat<'a>> {
    formats
        .iter()
        .find(|format| format.is_audio)
        .or_else(|| formats.first())
        .copied()
}

/// Whether `prefetchLocalVideoStreams` goes on to request the streams
/// after recording the intent: the local API must be supported and
/// preferred, playback must not be yt-dlp's, and the visionOS streams
/// must be wanted for the video. Recording the intent happens either
/// way, so the prefetch of the video left behind stops.
pub fn prefetch_requested(
    supports_local_api: bool,
    backend_is_local: bool,
    yt_dlp_engine: bool,
    wants_visionos_streams: bool,
) -> bool {
    supports_local_api && backend_is_local && !yt_dlp_engine && wants_visionos_streams
}

/// The host of an absolute URL, lowercased as `URL.hostname` leaves
/// it, without port or credentials.
fn url_host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit('@').next()?;
    let host = if let Some(end) = authority.find(']') {
        &authority[..=end]
    } else {
        authority.split(':').next()?
    };
    if host.is_empty() {
        None
    } else {
        Some(host.to_lowercase())
    }
}

/// `url.searchParams.set('range', '0-0')` on an already normalized
/// URL: an existing `range` keeps its place and loses its duplicates,
/// otherwise the parameter is appended. The fragment stays last.
fn with_range_parameter(url: &str) -> String {
    let (before_fragment, fragment) = match url.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (url, None),
    };
    let (base, query) = match before_fragment.split_once('?') {
        Some((base, query)) => (base, query),
        None => (before_fragment, ""),
    };
    let mut replaced = false;
    let mut pairs: Vec<String> = Vec::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let name = pair.split('=').next().unwrap_or("");
        if name == "range" {
            if replaced {
                continue;
            }
            replaced = true;
            pairs.push("range=0-0".to_owned());
        } else {
            pairs.push(pair.to_owned());
        }
    }
    if !replaced {
        pairs.push("range=0-0".to_owned());
    }
    let mut result = format!("{base}?{}", pairs.join("&"));
    if let Some(fragment) = fragment {
        result.push('#');
        result.push_str(fragment);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(video_id: &str) -> WarmInputs<'_> {
        WarmInputs {
            video_id,
            kind: WarmKind::Intent,
            connection_only: false,
            start_time: None,
            index_only: None,
            remember_history: true,
            history_entry: None,
            buffer_ahead: 30.0,
            save_data: false,
            is_electron: true,
            is_android: false,
        }
    }

    fn ranged(url: &str) -> WarmFormat<'_> {
        WarmFormat {
            url: Some(url),
            is_audio: false,
            index_range_end: 100.0,
        }
    }

    #[test]
    fn a_late_response_for_a_left_video_does_not_replace_the_prefetch() {
        let mut intent = MediaIntent::default();
        intent.set_intent("current");
        intent.set_upcoming("next");
        let mut warmed = WarmedHosts::new();
        let formats = [ranged("https://host.example/videoplayback")];

        assert_eq!(
            warm_google_video_connection(&intent, &mut warmed, &formats, &inputs("left"), None, 0),
            WarmPlan::Skip
        );
        // A connection-only warm replaces nothing, so it may proceed
        // to the connection fallback even for a left video.
        let mut connection_only = inputs("left");
        connection_only.connection_only = true;
        assert!(matches!(
            warm_google_video_connection(
                &intent,
                &mut warmed,
                &formats,
                &connection_only,
                Some("https://host.example/videoplayback"),
                0
            ),
            WarmPlan::WarmConnection { .. }
        ));
        // Upcoming warms have no such exemption.
        let mut upcoming = inputs("not-next");
        upcoming.kind = WarmKind::Upcoming;
        upcoming.connection_only = true;
        assert_eq!(
            warm_google_video_connection(
                &intent,
                &mut warmed,
                &formats,
                &upcoming,
                Some("https://host.example/videoplayback"),
                0
            ),
            WarmPlan::Skip
        );
    }

    #[test]
    fn byte_ranges_prefetch_from_the_history_position() {
        let mut intent = MediaIntent::default();
        intent.set_intent("video1");
        let mut warmed = WarmedHosts::new();
        let formats = [ranged("https://host.example/videoplayback")];

        let mut with_history = inputs("video1");
        with_history.history_entry = Some(WarmHistoryEntry {
            is_watched: false,
            watch_progress: 42.0,
        });
        assert_eq!(
            warm_google_video_connection(&intent, &mut warmed, &formats, &with_history, None, 0),
            WarmPlan::Prefetch {
                start_time: 42.0,
                exact_start: false,
                index_only: false
            }
        );
        // Watched, barely started, unremembered, and unreadable
        // progress all start from the beginning.
        for entry in [
            WarmHistoryEntry {
                is_watched: true,
                watch_progress: 42.0,
            },
            WarmHistoryEntry {
                is_watched: false,
                watch_progress: 2.0,
            },
            WarmHistoryEntry {
                is_watched: false,
                watch_progress: f64::NAN,
            },
        ] {
            let mut attempt = inputs("video1");
            attempt.history_entry = Some(entry);
            assert_eq!(
                warm_google_video_connection(&intent, &mut warmed, &formats, &attempt, None, 0),
                WarmPlan::Prefetch {
                    start_time: 0.0,
                    exact_start: false,
                    index_only: false
                }
            );
        }
        let mut unremembered = with_history;
        unremembered.remember_history = false;
        assert_eq!(
            warm_google_video_connection(&intent, &mut warmed, &formats, &unremembered, None, 0),
            WarmPlan::Prefetch {
                start_time: 0.0,
                exact_start: false,
                index_only: false
            }
        );
        // A given start time, such as a Short's feed position, wins.
        let mut exact = with_history;
        exact.start_time = Some(7.5);
        assert_eq!(
            warm_google_video_connection(&intent, &mut warmed, &formats, &exact, None, 0),
            WarmPlan::Prefetch {
                start_time: 7.5,
                exact_start: true,
                index_only: false
            }
        );
    }

    #[test]
    fn upcoming_prefetch_is_index_only_when_saving_data() {
        let mut intent = MediaIntent::default();
        intent.set_upcoming("next");
        let mut warmed = WarmedHosts::new();
        let formats = [ranged("https://host.example/videoplayback")];
        let mut upcoming = inputs("next");
        upcoming.kind = WarmKind::Upcoming;

        for (buffer_ahead, save_data, index_only) in [
            (30.0, false, false),
            (15.0, false, true),
            (30.0, true, true),
        ] {
            let mut attempt = upcoming;
            attempt.buffer_ahead = buffer_ahead;
            attempt.save_data = save_data;
            assert_eq!(
                warm_google_video_connection(&intent, &mut warmed, &formats, &attempt, None, 0),
                WarmPlan::Prefetch {
                    start_time: 0.0,
                    exact_start: false,
                    index_only
                }
            );
        }
        // An explicit index-only choice wins over the settings.
        let mut explicit = upcoming;
        explicit.save_data = true;
        explicit.index_only = Some(false);
        assert_eq!(
            warm_google_video_connection(&intent, &mut warmed, &formats, &explicit, None, 0),
            WarmPlan::Prefetch {
                start_time: 0.0,
                exact_start: false,
                index_only: false
            }
        );
    }

    #[test]
    fn without_byte_ranges_the_connection_is_warmed_once_per_interval() {
        let mut intent = MediaIntent::default();
        intent.set_intent("video1");
        let mut warmed = WarmedHosts::new();
        // No index range, or a range ending at zero, is no byte range.
        let formats = [
            WarmFormat {
                url: Some("https://rr1.example/videoplayback?id=1"),
                is_audio: false,
                index_range_end: f64::NAN,
            },
            WarmFormat {
                url: Some("https://rr1.example/videoplayback?id=2"),
                is_audio: true,
                index_range_end: 0.0,
            },
        ];
        // The audio format's URL is the one warmed.
        assert_eq!(
            connection_warm_format(&formats).and_then(|format| format.url),
            Some("https://rr1.example/videoplayback?id=2")
        );
        assert_eq!(
            warm_google_video_connection(
                &intent,
                &mut warmed,
                &formats,
                &inputs("video1"),
                Some("https://rr1.example/videoplayback?id=2"),
                1_000
            ),
            WarmPlan::WarmConnection {
                url: "https://rr1.example/videoplayback?id=2&range=0-0".to_owned(),
                host: "rr1.example".to_owned()
            }
        );
        // Within the interval the same host is not warmed again; at
        // the interval it is.
        assert_eq!(
            warm_google_video_connection(
                &intent,
                &mut warmed,
                &formats,
                &inputs("video1"),
                Some("https://rr1.example/videoplayback?id=2"),
                1_000 + GOOGLE_VIDEO_WARM_INTERVAL_MS - 1
            ),
            WarmPlan::Skip
        );
        assert!(matches!(
            warm_google_video_connection(
                &intent,
                &mut warmed,
                &formats,
                &inputs("video1"),
                Some("https://rr1.example/videoplayback?id=2"),
                1_000 + GOOGLE_VIDEO_WARM_INTERVAL_MS
            ),
            WarmPlan::WarmConnection { .. }
        ));
        // Another host warms independently.
        assert!(matches!(
            warm_google_video_connection(
                &intent,
                &mut warmed,
                &formats,
                &inputs("video1"),
                Some("https://rr2.example/videoplayback"),
                1_000
            ),
            WarmPlan::WarmConnection { .. }
        ));
    }

    #[test]
    fn the_connection_warm_needs_a_native_platform_and_a_url() {
        let mut intent = MediaIntent::default();
        intent.set_intent("video1");
        let mut warmed = WarmedHosts::new();
        let formats = [WarmFormat {
            url: None,
            is_audio: true,
            index_range_end: f64::NAN,
        }];
        let mut web = inputs("video1");
        web.is_electron = false;
        assert_eq!(
            warm_google_video_connection(
                &intent,
                &mut warmed,
                &formats,
                &web,
                Some("https://rr1.example/videoplayback"),
                0
            ),
            WarmPlan::Skip
        );
        // Android warms too, but not without a format URL.
        let mut android = inputs("video1");
        android.is_electron = false;
        android.is_android = true;
        assert_eq!(
            warm_google_video_connection(&intent, &mut warmed, &formats, &android, None, 0),
            WarmPlan::Skip
        );
        assert_eq!(connection_warm_format(&[]), None);
    }

    #[test]
    fn an_existing_range_parameter_is_replaced_in_place() {
        let mut intent = MediaIntent::default();
        intent.set_intent("video1");
        let mut warmed = WarmedHosts::new();
        let formats = [WarmFormat {
            url: Some("https://rr1.example/videoplayback"),
            is_audio: true,
            index_range_end: f64::NAN,
        }];
        assert_eq!(
            warm_google_video_connection(
                &intent,
                &mut warmed,
                &formats,
                &inputs("video1"),
                Some("https://rr1.example/videoplayback?range=10-20&id=1&range=30-40#frag"),
                0
            ),
            WarmPlan::WarmConnection {
                url: "https://rr1.example/videoplayback?range=0-0&id=1#frag".to_owned(),
                host: "rr1.example".to_owned()
            }
        );
    }

    #[test]
    fn prefetching_needs_the_local_backend_and_wanted_streams() {
        assert!(prefetch_requested(true, true, false, true));
        assert!(!prefetch_requested(false, true, false, true));
        assert!(!prefetch_requested(true, false, false, true));
        assert!(!prefetch_requested(true, true, true, true));
        assert!(!prefetch_requested(true, true, false, false));
    }
}
