//! Port of the pure decision logic in
//! `src/renderer/composables/useThumbnailPlayback.js`.
//!
//! Caller boundary: Vue, the store, format fetching, the media element,
//! observers, timers, and URL rewriting (`getProxyUrl`,
//! `avoidUnreachableGoogleVideoHost`) stay with the caller. It passes
//! setting values and format metadata in and applies the decisions here.

pub const HOVER_DELAY_MS: u64 = 500;
/// Animated previews start sooner than video previews.
pub const ANIMATED_DELAY_MS: u64 = 250;
/// Prefer a low-resolution stream close to the size of the thumbnail.
pub const TARGET_PREVIEW_HEIGHT: f64 = 240.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewBackend {
    Local,
    Invidious,
    Other,
}

/// One format as the APIs name it; they name the MIME type and the
/// dimensions differently. `height` is JS `format.height`, so `0.0` and
/// `NaN` are falsy and fall through to the parsed size.
#[derive(Clone, Debug, Default)]
pub struct PreviewFormat {
    pub mime_type: Option<String>,
    pub format_type: Option<String>,
    pub height: Option<f64>,
    pub size: Option<String>,
    pub quality_label: Option<String>,
    pub resolution: Option<String>,
    pub url: String,
}

/// JavaScript `parseInt` without a radix: leading whitespace, an optional
/// sign, then decimal digits; `NaN` when there are none.
pub fn js_parse_int(value: &str) -> f64 {
    let trimmed = value.trim_start();
    let (sign, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let digit_count = digits.chars().take_while(char::is_ascii_digit).count();
    if digit_count == 0 {
        return f64::NAN;
    }
    let magnitude: f64 = digits[..digit_count].parse().unwrap_or(f64::INFINITY);
    sign * magnitude
}

fn format_height(format: &PreviewFormat) -> f64 {
    if let Some(height) = format.height {
        if height != 0.0 && !height.is_nan() {
            return height;
        }
    }
    // `format.size?.split('x')[1] || format.qualityLabel || format.resolution`
    let from_size = format
        .size
        .as_deref()
        .and_then(|size| size.split('x').nth(1))
        .filter(|part| !part.is_empty());
    let label = from_size
        .or_else(|| {
            format
                .quality_label
                .as_deref()
                .filter(|part| !part.is_empty())
        })
        .or_else(|| format.resolution.as_deref().filter(|part| !part.is_empty()));
    label.map_or(f64::NAN, js_parse_int)
}

/// Minimal URL split: `Some((protocol, hostname))` with the hostname
/// lower-cased like `URL` does, `None` for anything unparseable here.
fn split_url(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        || !scheme.chars().next()?.is_ascii_alphabetic()
    {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let host = host_port.split(':').next()?;
    if host.is_empty() || host.chars().any(char::is_whitespace) {
        return None;
    }
    Some((
        format!("{}:", scheme.to_ascii_lowercase()),
        host.to_ascii_lowercase(),
    ))
}

/// Picks the playable video format closest to the thumbnail height.
/// Only Google Video hosts and the API server's own URLs are trusted.
/// The first format wins a tie, and an unusable format never raises the
/// bar for later ones, matching the source's update order.
pub fn preview_source(
    formats: &[PreviewFormat],
    backend: PreviewBackend,
    api_server_url: Option<&str>,
    proxy_videos: bool,
    can_play_type: impl Fn(&str) -> bool,
    proxy_url: impl Fn(&str) -> String,
    avoid_unreachable_host: impl Fn(&str) -> String,
) -> Option<String> {
    let mut best: Option<String> = None;
    let mut best_score = f64::INFINITY;
    for format in formats {
        let Some(media_type) = format
            .mime_type
            .as_deref()
            .or(format.format_type.as_deref())
        else {
            continue;
        };
        if !media_type.starts_with("video/") || !can_play_type(media_type) {
            continue;
        }
        let score = (format_height(format) - TARGET_PREVIEW_HEIGHT).abs();
        if score >= best_score || !score.is_finite() {
            continue;
        }
        let Some((protocol, hostname)) = split_url(&format.url) else {
            continue;
        };
        let google_video = protocol == "https:" && hostname.ends_with(".googlevideo.com");
        let from_server = backend != PreviewBackend::Local
            && api_server_url.is_some_and(|server| {
                !server.is_empty() && format.url.starts_with(&format!("{server}/"))
            });
        if !google_video && !from_server {
            continue;
        }
        best = Some(if backend == PreviewBackend::Invidious && proxy_videos {
            proxy_url(&format.url)
        } else {
            avoid_unreachable_host(&format.url)
        });
        best_score = score;
    }
    best
}

/// The settings that gate thumbnail previews altogether.
#[derive(Clone, Copy, Debug)]
pub struct ThumbnailPreviewSettings {
    pub mode_off: bool,
    /// `None` when no tab context was injected.
    pub tab_presented: Option<bool>,
    pub browsing_suspended: bool,
    pub thumbnail_hidden: bool,
    pub blur_thumbnails: bool,
    pub data_saver_thumbnails: bool,
    pub family_friendly_only: bool,
    pub wellbeing_stops_autoplay: bool,
}

pub fn preview_enabled(settings: &ThumbnailPreviewSettings) -> bool {
    !settings.mode_off
        && settings.tab_presented != Some(false)
        && !settings.browsing_suspended
        && !settings.thumbnail_hidden
        && !settings.blur_thumbnails
        && !settings.data_saver_thumbnails
        && !settings.family_friendly_only
        && !settings.wellbeing_stops_autoplay
}

/// Everything the start guard reads about one hover.
#[derive(Clone, Copy, Debug)]
pub struct PreviewStart {
    pub pointer_is_mouse: bool,
    pub buttons_pressed: bool,
    pub enabled: bool,
    pub document_hidden: bool,
    pub offline: bool,
    pub valid_video_id: bool,
    pub is_live: bool,
    pub live_now: bool,
    pub is_upcoming: bool,
    pub premiere: bool,
    pub is_station: bool,
    pub has_fallback: bool,
    pub has_animated_url: bool,
    pub mode_is_video: bool,
    /// `None` when notes or notifications lack the metadata.
    pub is_short: Option<bool>,
    pub daily_limit_action_fit: bool,
    pub daily_watch_limit_positive: bool,
    pub daily_shorts_limit_positive: bool,
    /// JS `Number(video.lengthSeconds) > 0`.
    pub length_seconds_positive: bool,
    pub wellbeing_blocks_playback: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewPlan {
    Reject,
    /// Play the video preview after the hover delay.
    Video,
    /// Show the animated image after the shorter delay.
    Animated,
}

impl PreviewPlan {
    pub fn delay_ms(self) -> Option<u64> {
        match self {
            PreviewPlan::Reject => None,
            PreviewPlan::Video => Some(HOVER_DELAY_MS),
            PreviewPlan::Animated => Some(ANIMATED_DELAY_MS),
        }
    }
}

pub fn preview_plan(start: &PreviewStart) -> PreviewPlan {
    if !start.pointer_is_mouse
        || start.buttons_pressed
        || !start.enabled
        || start.document_hidden
        || start.offline
        || !start.valid_video_id
        || start.is_live
        || start.live_now
        || start.is_upcoming
        || start.premiere
        || start.is_station
    {
        return PreviewPlan::Reject;
    }
    let animated = !start.has_fallback && start.has_animated_url;
    // Notes and notifications can lack the metadata needed to enforce a limit.
    let needs_duration = start.daily_limit_action_fit
        && (start.daily_watch_limit_positive
            || (start.is_short == Some(true) && start.daily_shorts_limit_positive));
    let play_video = start.mode_is_video
        && !(start.daily_shorts_limit_positive && start.is_short.is_none())
        && (!needs_duration || start.length_seconds_positive)
        && !start.wellbeing_blocks_playback;
    if play_video {
        PreviewPlan::Video
    } else if animated {
        PreviewPlan::Animated
    } else {
        PreviewPlan::Reject
    }
}

/// Counts the media time actually played, including a partial second when
/// leaving the thumbnail. Previews play muted at normal speed, no seeking.
#[derive(Clone, Copy, Debug, Default)]
pub struct PreviewTimeCounter {
    counted: f64,
}

impl PreviewTimeCounter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records whole elapsed seconds on a time update.
    pub fn on_time_update(&mut self, current_time: f64) -> Option<f64> {
        if current_time - self.counted >= 1.0 {
            self.record(current_time)
        } else {
            None
        }
    }

    /// Flushes any partial second, e.g. when the preview stops.
    pub fn record(&mut self, current_time: f64) -> Option<f64> {
        let seconds = current_time - self.counted;
        if seconds <= 0.0 {
            return None;
        }
        self.counted = current_time;
        Some(seconds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(height: f64, url: &str) -> PreviewFormat {
        PreviewFormat {
            mime_type: Some("video/mp4".into()),
            height: Some(height),
            url: url.into(),
            ..PreviewFormat::default()
        }
    }

    fn pick(formats: &[PreviewFormat]) -> Option<String> {
        preview_source(
            formats,
            PreviewBackend::Local,
            None,
            false,
            |_| true,
            |url| format!("proxy:{url}"),
            |url| url.to_string(),
        )
    }

    #[test]
    fn parse_int_mirrors_js() {
        assert_eq!(js_parse_int("720p"), 720.0);
        assert_eq!(js_parse_int("  -12x"), -12.0);
        assert_eq!(js_parse_int("+360"), 360.0);
        assert!(js_parse_int("p720").is_nan());
        assert!(js_parse_int("").is_nan());
        assert!(js_parse_int("-").is_nan());
    }

    #[test]
    fn closest_height_wins_and_first_wins_ties() {
        let formats = [
            format(720.0, "https://a.googlevideo.com/v720"),
            format(360.0, "https://a.googlevideo.com/v360"),
            format(120.0, "https://a.googlevideo.com/v120"),
        ];
        // 360 and 120 are both 120 from the target; 360 came first.
        assert_eq!(
            pick(&formats).as_deref(),
            Some("https://a.googlevideo.com/v360")
        );
    }

    #[test]
    fn untrusted_or_unplayable_formats_never_raise_the_bar() {
        let mut audio = format(240.0, "https://a.googlevideo.com/audio");
        audio.mime_type = Some("audio/mp4".into());
        let formats = [
            audio,
            format(240.0, "https://evil.example.com/v"),
            format(240.0, "http://a.googlevideo.com/v"),
            format(240.0, "not a url"),
            format(480.0, "https://a.googlevideo.com/v480"),
        ];
        assert_eq!(
            pick(&formats).as_deref(),
            Some("https://a.googlevideo.com/v480")
        );
    }

    #[test]
    fn height_falls_back_to_size_then_labels() {
        let mut by_size = format(0.0, "https://a.googlevideo.com/size");
        by_size.size = Some("426x240".into());
        let mut by_label = format(f64::NAN, "https://a.googlevideo.com/label");
        by_label.quality_label = Some("360p".into());
        let mut empty_size_part = format(0.0, "https://a.googlevideo.com/res");
        empty_size_part.size = Some("426x".into());
        empty_size_part.resolution = Some("240p".into());
        assert_eq!(
            pick(&[by_label, by_size]).as_deref(),
            Some("https://a.googlevideo.com/size")
        );
        assert_eq!(
            pick(&[empty_size_part]).as_deref(),
            Some("https://a.googlevideo.com/res")
        );
    }

    #[test]
    fn server_urls_and_proxying() {
        let formats = [format(240.0, "https://inv.example.com/videoplayback?id=1")];
        let proxied = preview_source(
            &formats,
            PreviewBackend::Invidious,
            Some("https://inv.example.com"),
            true,
            |_| true,
            |url| format!("proxy:{url}"),
            |url| url.to_string(),
        );
        assert_eq!(
            proxied.as_deref(),
            Some("proxy:https://inv.example.com/videoplayback?id=1")
        );
        // The local backend does not trust server URLs, and a server URL
        // without the trailing slash boundary does not count.
        assert_eq!(pick(&formats), None);
        let lookalike = [format(240.0, "https://inv.example.com.evil.com/v")];
        assert_eq!(
            preview_source(
                &lookalike,
                PreviewBackend::Invidious,
                Some("https://inv.example.com"),
                false,
                |_| true,
                |url| url.to_string(),
                |url| url.to_string(),
            ),
            None
        );
    }

    fn settings() -> ThumbnailPreviewSettings {
        ThumbnailPreviewSettings {
            mode_off: false,
            tab_presented: None,
            browsing_suspended: false,
            thumbnail_hidden: false,
            blur_thumbnails: false,
            data_saver_thumbnails: false,
            family_friendly_only: false,
            wellbeing_stops_autoplay: false,
        }
    }

    #[test]
    fn enabled_requires_every_gate_open() {
        assert!(preview_enabled(&settings()));
        let mut hidden_tab = settings();
        hidden_tab.tab_presented = Some(false);
        assert!(!preview_enabled(&hidden_tab));
        let mut presented = settings();
        presented.tab_presented = Some(true);
        assert!(preview_enabled(&presented));
        let mut blurred = settings();
        blurred.blur_thumbnails = true;
        assert!(!preview_enabled(&blurred));
    }

    fn start() -> PreviewStart {
        PreviewStart {
            pointer_is_mouse: true,
            buttons_pressed: false,
            enabled: true,
            document_hidden: false,
            offline: false,
            valid_video_id: true,
            is_live: false,
            live_now: false,
            is_upcoming: false,
            premiere: false,
            is_station: false,
            has_fallback: false,
            has_animated_url: false,
            mode_is_video: true,
            is_short: Some(false),
            daily_limit_action_fit: false,
            daily_watch_limit_positive: false,
            daily_shorts_limit_positive: false,
            length_seconds_positive: true,
            wellbeing_blocks_playback: false,
        }
    }

    #[test]
    fn plan_guards_and_delays() {
        assert_eq!(preview_plan(&start()), PreviewPlan::Video);
        assert_eq!(preview_plan(&start()).delay_ms(), Some(500));
        let mut touch = start();
        touch.pointer_is_mouse = false;
        assert_eq!(preview_plan(&touch), PreviewPlan::Reject);
        let mut live = start();
        live.live_now = true;
        live.has_animated_url = true;
        assert_eq!(preview_plan(&live), PreviewPlan::Reject);
        let mut animated_only = start();
        animated_only.mode_is_video = false;
        animated_only.has_animated_url = true;
        assert_eq!(preview_plan(&animated_only), PreviewPlan::Animated);
        assert_eq!(preview_plan(&animated_only).delay_ms(), Some(250));
        // A fallback suppresses the animated preview.
        animated_only.has_fallback = true;
        assert_eq!(preview_plan(&animated_only), PreviewPlan::Reject);
    }

    #[test]
    fn plan_wellbeing_limits() {
        // Unknown short-ness with a shorts limit blocks video, not animated.
        let mut unknown = start();
        unknown.is_short = None;
        unknown.daily_shorts_limit_positive = true;
        unknown.has_animated_url = true;
        assert_eq!(preview_plan(&unknown), PreviewPlan::Animated);
        // Fit-to-limit needs a known duration.
        let mut fit = start();
        fit.daily_limit_action_fit = true;
        fit.daily_watch_limit_positive = true;
        fit.length_seconds_positive = false;
        assert_eq!(preview_plan(&fit), PreviewPlan::Reject);
        fit.length_seconds_positive = true;
        assert_eq!(preview_plan(&fit), PreviewPlan::Video);
        let mut blocked = start();
        blocked.wellbeing_blocks_playback = true;
        assert_eq!(preview_plan(&blocked), PreviewPlan::Reject);
    }

    #[test]
    fn counter_records_whole_seconds_and_partial_flush() {
        let mut counter = PreviewTimeCounter::new();
        assert_eq!(counter.on_time_update(0.5), None);
        assert_eq!(counter.on_time_update(1.2), Some(1.2));
        assert_eq!(counter.on_time_update(1.9), None);
        assert_eq!(counter.record(1.9), Some(1.9 - 1.2));
        assert_eq!(counter.record(1.9), None);
        assert_eq!(counter.record(1.0), None);
    }
}
