//! Port of the pure decisions in
//! `src/renderer/helpers/player/ytDlpPlaybackPreload.js`: the cache
//! key, the count/concurrency normalizers, which videos preload, and
//! how a finished attempt is counted or retried. Tests mirror
//! `tests/unit/yt-dlp-playback-preload.test.mjs` where the decision
//! is pure.
//!
//! Caller boundary: the shared pending-task queue, promises, timers
//! for the retry delays, progress callbacks, and loading a source
//! (network / yt-dlp) stay with the caller, as does deciding whether
//! a source is cacheable (`yt_dlp_playback_cache`). It feeds the
//! queue head's concurrency and each attempt's outcome in here.
//! Preserved quirks: the queue is head-of-line blocking (a later
//! task with a higher limit never jumps a blocked head), a video
//! queued for retry is reported in progress but not counted
//! completed, and proxy settings never enter the cache key.

use std::collections::HashSet;

/// Most videos one preload selection returns.
pub const MAX_YT_DLP_PRELOAD_COUNT: u32 = 10;
/// Concurrency when the configured value is not a positive integer.
pub const DEFAULT_YT_DLP_PRELOAD_CONCURRENCY: u32 = 2;
/// Highest concurrency a configuration can raise the queue to.
pub const MAX_YT_DLP_PRELOAD_CONCURRENCY: u32 = 32;
/// Waits before the first and second retry batch, in milliseconds.
pub const PRELOAD_RETRY_DELAYS_MS: [u32; 2] = [1000, 2000];
/// Errors that mean retrying cannot help: yt-dlp itself is missing.
pub const NON_RETRYABLE_PRELOAD_ERRORS: [&str; 2] =
    ["yt-dlp is not available", "yt-dlp could not be found"];

/// The settings that require fresh yt-dlp stream URLs, in cache-key
/// order. `None` is a JS `null`/`undefined` getter value, which
/// `JSON.stringify` writes as `null` inside an array.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlaybackCacheKeyGetters<'a> {
    pub source: Option<&'a str>,
    pub channel: Option<&'a str>,
    pub path: Option<&'a str>,
    pub auth_mode: Option<&'a str>,
    pub cookies_path: Option<&'a str>,
    pub cookies_browser: Option<&'a str>,
    pub cookies_browser_profile: Option<&'a str>,
}

fn push_json_string(out: &mut String, value: &str) {
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// `buildYtDlpPlaybackCacheKey`: `JSON.stringify` of the fixed
/// `captions-v6` marker plus the seven getters, in that order.
pub fn build_yt_dlp_playback_cache_key(getters: PlaybackCacheKeyGetters<'_>) -> String {
    let values = [
        Some("captions-v6"),
        getters.source,
        getters.channel,
        getters.path,
        getters.auth_mode,
        getters.cookies_path,
        getters.cookies_browser,
        getters.cookies_browser_profile,
    ];
    let mut key = String::from("[");
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            key.push(',');
        }
        match value {
            Some(value) => push_json_string(&mut key, value),
            None => key.push_str("null"),
        }
    }
    key.push(']');
    key
}

/// `normalizeYtDlpPreloadCount` on the JS `Number(value)`: only a
/// positive integer counts, capped at [`MAX_YT_DLP_PRELOAD_COUNT`];
/// anything else (fraction, `NaN`, infinity, zero, negative) is 0.
pub fn normalize_yt_dlp_preload_count(value: f64) -> u32 {
    if !value.is_finite() || value.fract() != 0.0 || value <= 0.0 {
        return 0;
    }
    (value as u32).min(MAX_YT_DLP_PRELOAD_COUNT)
}

/// `normalizeYtDlpPreloadConcurrency`: a positive integer capped at
/// [`MAX_YT_DLP_PRELOAD_CONCURRENCY`], else the default.
pub fn normalize_yt_dlp_preload_concurrency(value: f64) -> u32 {
    if !value.is_finite() || value.fract() != 0.0 || value <= 0.0 {
        return DEFAULT_YT_DLP_PRELOAD_CONCURRENCY;
    }
    (value as u32).min(MAX_YT_DLP_PRELOAD_CONCURRENCY)
}

/// One preload candidate. `route` is `None` when the candidate has
/// no route object; `Some(None)` is a route whose `path` is missing,
/// which the JS skips like any non-`/watch/` route.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PreloadCandidate<'a> {
    pub video_id: Option<&'a str>,
    pub route_path: Option<Option<&'a str>>,
}

/// `selectYtDlpPreloadVideoIds`: the watch queue takes precedence
/// over a playlist, which takes precedence over recommendations. An
/// empty playlist still wins over recommendations (`Some(&[])` is
/// not `None`), the current video and duplicates are skipped, and
/// queued media routed outside `/watch/` never preloads.
pub fn select_yt_dlp_preload_video_ids<'a>(
    current_video_id: &str,
    limit: f64,
    queued_videos: &[PreloadCandidate<'a>],
    playlist_videos: Option<&[PreloadCandidate<'a>]>,
    recommended_videos: &[PreloadCandidate<'a>],
) -> Vec<&'a str> {
    let limit = normalize_yt_dlp_preload_count(limit) as usize;
    if limit == 0 {
        return Vec::new();
    }
    let candidates = if !queued_videos.is_empty() {
        queued_videos
    } else if let Some(playlist_videos) = playlist_videos {
        playlist_videos
    } else {
        recommended_videos
    };
    let mut seen: HashSet<&str> = HashSet::from([current_video_id]);
    let mut video_ids = Vec::new();
    for candidate in candidates {
        let Some(video_id) = candidate.video_id else {
            continue;
        };
        if video_id.is_empty() || seen.contains(video_id) {
            continue;
        }
        if let Some(route_path) = candidate.route_path {
            if !route_path.is_some_and(|path| path.starts_with("/watch/")) {
                continue;
            }
        }
        seen.insert(video_id);
        video_ids.push(video_id);
        if video_ids.len() == limit {
            break;
        }
    }
    video_ids
}

/// The ids a preload run actually requests: non-empty strings,
/// deduplicated in first-seen order.
pub fn unique_preload_video_ids<'a>(video_ids: &[Option<&'a str>]) -> Vec<&'a str> {
    let mut seen = HashSet::new();
    video_ids
        .iter()
        .filter_map(|video_id| *video_id)
        .filter(|video_id| !video_id.is_empty() && seen.insert(*video_id))
        .collect()
}

/// Whether the pending queue's head task may start: only while fewer
/// tasks are active than the head's own concurrency. A later task
/// is never considered, however high its limit.
pub fn can_start_pending_preload(active_tasks: u32, head_concurrency: u32) -> bool {
    active_tasks < head_concurrency
}

/// Workers one batch runs: the smaller of its size and concurrency.
pub fn preload_worker_count(batch_len: usize, concurrency: u32) -> usize {
    batch_len.min(concurrency as usize)
}

/// How one finished attempt counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreloadOutcome {
    Preloaded,
    /// Queued for another attempt; not counted completed yet.
    Retry,
    Failed,
}

/// The fields of a loaded source the counting reads. `cacheable` is
/// the caller's `isYtDlpPlaybackSourceCacheable` verdict.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PreloadSource {
    pub cacheable: bool,
    pub incomplete: bool,
    pub is_live: bool,
}

/// Counting a resolved load: a cacheable source preloads; an
/// incomplete non-live one retries while a retry queue remains;
/// everything else (including a `null` source) fails. The cacheable
/// branch wins even over `incomplete`, as in the JS branch order.
pub fn classify_preload_source(
    source: Option<PreloadSource>,
    retry_allowed: bool,
) -> PreloadOutcome {
    match source {
        Some(source) if source.cacheable => PreloadOutcome::Preloaded,
        Some(source) if source.incomplete && !source.is_live && retry_allowed => {
            PreloadOutcome::Retry
        }
        _ => PreloadOutcome::Failed,
    }
}

/// Counting a rejected load: it retries while a retry queue remains,
/// unless the error message is exactly a missing-yt-dlp one. A
/// missing message (`error?.message` undefined) retries.
pub fn classify_preload_error(message: Option<&str>, retry_allowed: bool) -> PreloadOutcome {
    if retry_allowed
        && !message.is_some_and(|message| NON_RETRYABLE_PRELOAD_ERRORS.contains(&message))
    {
        PreloadOutcome::Retry
    } else {
        PreloadOutcome::Failed
    }
}

/// The retry batches' concurrency: half the run's, at least 1, so
/// recovery does not contend like the bulk preload did.
pub fn preload_retry_concurrency(concurrency: u32) -> u32 {
    (concurrency / 2).max(1)
}

/// One retry step: the wait before it and whether its failures may
/// queue for a further retry. Only the last step has no retry queue
/// behind it. `None` once the delays run out.
pub fn preload_retry_step(retry_index: usize) -> Option<(u32, bool)> {
    PRELOAD_RETRY_DELAYS_MS
        .get(retry_index)
        .map(|delay| (*delay, retry_index + 1 < PRELOAD_RETRY_DELAYS_MS.len()))
}

/// A progress report: `completed` counts only final outcomes, so a
/// video waiting to retry leaves it short of `requested`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreloadProgress {
    pub requested: usize,
    pub completed: usize,
    pub preloaded: usize,
    pub failed: usize,
}

pub fn preload_progress(requested: usize, preloaded: usize, failed: usize) -> PreloadProgress {
    PreloadProgress {
        requested,
        completed: preloaded + failed,
        preloaded,
        failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(video_id: &'static str) -> PreloadCandidate<'static> {
        PreloadCandidate {
            video_id: Some(video_id),
            route_path: None,
        }
    }

    #[test]
    fn cache_key_is_the_json_array_of_the_seven_getters() {
        let getters = PlaybackCacheKeyGetters {
            source: Some("system"),
            channel: Some("stable"),
            path: Some("/usr/bin/yt-dlp"),
            auth_mode: Some("browser"),
            cookies_path: Some(""),
            cookies_browser: Some("firefox"),
            cookies_browser_profile: Some("default"),
        };
        assert_eq!(
            build_yt_dlp_playback_cache_key(getters),
            "[\"captions-v6\",\"system\",\"stable\",\"/usr/bin/yt-dlp\",\"browser\",\"\",\"firefox\",\"default\"]"
        );
        // A changed getter changes the key; a missing one is null.
        let changed = PlaybackCacheKeyGetters {
            channel: Some("nightly"),
            ..getters
        };
        assert_ne!(
            build_yt_dlp_playback_cache_key(getters),
            build_yt_dlp_playback_cache_key(changed)
        );
        assert_eq!(
            build_yt_dlp_playback_cache_key(PlaybackCacheKeyGetters::default()),
            "[\"captions-v6\",null,null,null,null,null,null,null]"
        );
    }

    #[test]
    fn normalizers_reject_non_positive_integers_and_cap() {
        assert_eq!(normalize_yt_dlp_preload_count(3.0), 3);
        assert_eq!(normalize_yt_dlp_preload_count(99.0), 10);
        assert_eq!(normalize_yt_dlp_preload_count(0.0), 0);
        assert_eq!(normalize_yt_dlp_preload_count(2.5), 0);
        assert_eq!(normalize_yt_dlp_preload_count(f64::NAN), 0);
        assert_eq!(normalize_yt_dlp_preload_concurrency(32.0), 32);
        assert_eq!(normalize_yt_dlp_preload_concurrency(99.0), 32);
        assert_eq!(normalize_yt_dlp_preload_concurrency(0.0), 2);
        assert_eq!(normalize_yt_dlp_preload_concurrency(-1.0), 2);
        assert_eq!(normalize_yt_dlp_preload_concurrency(f64::INFINITY), 2);
    }

    #[test]
    fn queued_videos_win_and_external_routes_are_skipped() {
        let queued = [
            video("queue000001"),
            PreloadCandidate {
                video_id: Some("https://example.com/episode.mp3"),
                route_path: Some(Some("/external-media")),
            },
            video("queue000002"),
            video("queue000003"),
            video("queue000004"),
        ];
        assert_eq!(
            select_yt_dlp_preload_video_ids(
                "current00001",
                3.0,
                &queued,
                Some(&[video("list0000001")]),
                &[video("recommend01")],
            ),
            ["queue000001", "queue000002", "queue000003"]
        );
    }

    #[test]
    fn playlist_then_recommendations_with_dedup() {
        let playlist = [
            video("current00001"),
            video("list0000001"),
            video("list0000001"),
            PreloadCandidate::default(),
            video("list0000002"),
        ];
        assert_eq!(
            select_yt_dlp_preload_video_ids(
                "current00001",
                4.0,
                &[],
                Some(&playlist),
                &[video("recommend01")],
            ),
            ["list0000001", "list0000002"]
        );
        // An empty playlist does not fall back to recommendations.
        assert_eq!(
            select_yt_dlp_preload_video_ids(
                "current00001",
                2.0,
                &[],
                Some(&[]),
                &[video("recommend01")],
            ),
            Vec::<&str>::new()
        );
        assert_eq!(
            select_yt_dlp_preload_video_ids(
                "current00001",
                2.0,
                &[],
                None,
                &[
                    video("current00001"),
                    video("recommend01"),
                    video("recommend02")
                ],
            ),
            ["recommend01", "recommend02"]
        );
        assert_eq!(
            select_yt_dlp_preload_video_ids("current00001", 0.0, &[], None, &[video("a")]),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn unique_ids_keep_first_seen_order() {
        assert_eq!(
            unique_preload_video_ids(&[
                Some("video000001"),
                Some("video000002"),
                Some("video000001"),
                Some(""),
                None,
            ]),
            ["video000001", "video000002"]
        );
    }

    #[test]
    fn queue_head_and_worker_bounds() {
        assert!(can_start_pending_preload(1, 2));
        assert!(!can_start_pending_preload(2, 2));
        assert_eq!(preload_worker_count(3, 2), 2);
        assert_eq!(preload_worker_count(1, 32), 1);
        assert_eq!(preload_retry_concurrency(32), 16);
        assert_eq!(preload_retry_concurrency(2), 1);
        assert_eq!(preload_retry_concurrency(1), 1);
        assert_eq!(preload_retry_step(0), Some((1000, true)));
        assert_eq!(preload_retry_step(1), Some((2000, false)));
        assert_eq!(preload_retry_step(2), None);
    }

    #[test]
    fn source_and_error_classification() {
        let cacheable = PreloadSource {
            cacheable: true,
            ..Default::default()
        };
        let incomplete = PreloadSource {
            incomplete: true,
            ..Default::default()
        };
        assert_eq!(
            classify_preload_source(Some(cacheable), true),
            PreloadOutcome::Preloaded
        );
        assert_eq!(
            classify_preload_source(Some(incomplete), true),
            PreloadOutcome::Retry
        );
        assert_eq!(
            classify_preload_source(Some(incomplete), false),
            PreloadOutcome::Failed
        );
        assert_eq!(
            classify_preload_source(
                Some(PreloadSource {
                    incomplete: true,
                    is_live: true,
                    ..Default::default()
                }),
                true
            ),
            PreloadOutcome::Failed
        );
        assert_eq!(classify_preload_source(None, true), PreloadOutcome::Failed);
        assert_eq!(
            classify_preload_error(Some("yt-dlp extraction timed out"), true),
            PreloadOutcome::Retry
        );
        assert_eq!(
            classify_preload_error(Some("yt-dlp could not be found"), true),
            PreloadOutcome::Failed
        );
        assert_eq!(
            classify_preload_error(Some("yt-dlp is not available"), true),
            PreloadOutcome::Failed
        );
        assert_eq!(classify_preload_error(None, true), PreloadOutcome::Retry);
        assert_eq!(
            classify_preload_error(Some("unavailable"), false),
            PreloadOutcome::Failed
        );
    }

    #[test]
    fn progress_counts_only_final_outcomes() {
        assert_eq!(
            preload_progress(3, 2, 1),
            PreloadProgress {
                requested: 3,
                completed: 3,
                preloaded: 2,
                failed: 1
            }
        );
        assert_eq!(preload_progress(3, 1, 0).completed, 1);
    }
}
