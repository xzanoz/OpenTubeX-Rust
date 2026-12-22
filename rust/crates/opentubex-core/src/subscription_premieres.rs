//! Port of `src/renderer/helpers/subscription-premieres.js`:
//! deciding which cached premieres to poll, and the update a
//! local or Invidious response makes to their cached fields.
//!
//! Caller boundary: fetching, extracting `ytInitialPlayerResponse`
//! and `ytInitialData` from the watch page (see
//! `extractAssignedJsonObject` in `src/renderer/helpers/assigned-json.js`),
//! and parsing their JSON stay with the caller, which hands over
//! the fields below mapped by type. A count is [`NumericInput`]:
//! `Missing` for `null`/`undefined`/`''`, otherwise the JavaScript
//! `Number(value)` result. The watching count arrives as the text
//! of the first live `videoViewCountRenderer` in traversal order
//! (`simpleText`, or its runs joined), or `NotFound` when there is
//! none; a live renderer without text is `Found(None)`, which the
//! source does not search past. `publish_date` is the microformat
//! string when it is one; only ISO 8601 dates are parsed here, as
//! `Date.parse` accepts more forms than YouTube sends. The two
//! `subscription-entries.js` helpers this module calls are ported
//! with it. The premiere cases in
//! `tests/unit/subscription-premieres.test.mjs` are mirrored
//! below; its refresh-orchestration cases stay with the caller.

/// A value the source passes through `numericCount`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NumericInput {
    /// `null`, `undefined`, or `''`.
    Missing,
    /// `Number(value)`, `NaN` when that conversion fails.
    Number(f64),
}

/// `numericCount`.
fn numeric_count(value: NumericInput) -> Option<f64> {
    match value {
        NumericInput::Number(count) if count.is_finite() && count >= 0.0 => Some(count),
        _ => None,
    }
}

/// The cached premiere fields `shouldRefreshSubscriptionPremiere`
/// reads. Flags are tri-state where the source compares against
/// `null`: `None` is `null` or `undefined`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PremiereVideo {
    pub is_premiere: bool,
    pub is_upcoming: Option<bool>,
    pub premiere: Option<bool>,
    pub live_now: bool,
    pub is_live: bool,
    /// `premiereDate` as a timestamp: outer `None` when absent,
    /// inner `None` when it does not parse as a date.
    pub premiere_date: Option<Option<f64>>,
    /// `Number(premiereTimestamp)`, in seconds, when present.
    pub premiere_timestamp: Option<f64>,
}

/// `getUpcomingPremiereTimestamp` from `subscription-entries.js`.
pub fn get_upcoming_premiere_timestamp(video: &PremiereVideo) -> Option<f64> {
    if let Some(premiere_date) = video.premiere_date {
        return premiere_date;
    }
    video
        .premiere_timestamp
        .map(|timestamp| timestamp * 1000.0)
        .filter(|timestamp| timestamp.is_finite())
}

/// Whether `updateUpcomingPremiereState` from
/// `subscription-entries.js` returns a changed video: it marks a
/// premiere live once its scheduled time has arrived.
fn upcoming_premiere_state_changes(video: &PremiereVideo, now: f64) -> bool {
    let Some(scheduled) = get_upcoming_premiere_timestamp(video) else {
        return false;
    };
    scheduled <= now
        && (video.is_upcoming == Some(true)
            || video.premiere == Some(true)
            || (video.premiere_date.is_some()
                && video.is_upcoming.is_none()
                && video.premiere.is_none()))
}

/// `shouldRefreshSubscriptionPremiere`.
pub fn should_refresh_subscription_premiere(video: &PremiereVideo, now: f64) -> bool {
    let scheduled = get_upcoming_premiere_timestamp(video);
    if scheduled.is_some_and(|scheduled| scheduled > now) {
        return false;
    }
    video.is_premiere
        || upcoming_premiere_state_changes(video, now)
        || ((video.is_upcoming == Some(true) || video.premiere == Some(true))
            && scheduled.is_none_or(|scheduled| scheduled <= now))
        || (scheduled.is_some_and(|scheduled| scheduled > 0.0) && (video.live_now || video.is_live))
}

/// The fields an update writes to the cached video. A `None`
/// optional field is absent from the update, leaving the cached
/// value alone, except `premiere_date_cleared`, which writes the
/// `null` that clears the scheduled date.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubscriptionPremiereUpdate {
    pub live_now: bool,
    pub is_live: bool,
    pub is_upcoming: bool,
    pub premiere: bool,
    pub is_premiere: Option<bool>,
    pub premiere_date_cleared: bool,
    pub premiere_timestamp: Option<f64>,
    pub published: Option<f64>,
    pub view_count: Option<f64>,
    pub length_seconds: Option<f64>,
}

/// `stateUpdate`.
fn state_update(live_now: bool, is_upcoming: bool) -> SubscriptionPremiereUpdate {
    let ended = !live_now && !is_upcoming;
    SubscriptionPremiereUpdate {
        live_now,
        is_live: live_now,
        is_upcoming,
        premiere: is_upcoming,
        is_premiere: ended.then_some(false),
        premiere_date_cleared: ended,
        premiere_timestamp: ended.then_some(0.0),
        published: None,
        view_count: None,
        length_seconds: None,
    }
}

/// A live flag as the source finds it: `Absent` falls through to
/// the next source, a non-boolean value ends the update.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LiveFlag {
    Absent,
    Bool(bool),
    NonBool,
}

/// The watching count of a running premiere, as extracted by the
/// caller; see the module header.
#[derive(Debug, Clone, PartialEq)]
pub enum WatchingCount {
    NotFound,
    Found(Option<String>),
}

/// The `ytInitialPlayerResponse` fields
/// `getLocalSubscriptionPremiereUpdate` reads.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalPremiereResponse {
    /// `videoDetails.videoId`, `None` when there are no details
    /// or it is not a string.
    pub video_id: Option<String>,
    pub is_upcoming: bool,
    pub playability_status: Option<String>,
    /// `microformat.playerMicroformatRenderer.liveBroadcastDetails.isLiveNow`.
    pub broadcast_is_live_now: LiveFlag,
    /// `videoDetails.isLive`.
    pub details_is_live: LiveFlag,
    pub is_live_content: Option<bool>,
    pub publish_date: Option<String>,
    pub view_count: NumericInput,
    pub length_seconds: NumericInput,
    pub watching: WatchingCount,
}

/// The digits of the first run of count characters in the text,
/// as `findWatchingCount` extracts them.
fn watching_count(text: &str) -> Option<f64> {
    let mut run = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() || matches!(ch, ',' | ' ' | '.' | '\u{a0}' | '\u{202f}') {
            run.push(ch);
        } else if !run.is_empty() {
            break;
        }
    }
    let digits: String = run.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        None
    } else {
        numeric_count(NumericInput::Number(digits.parse().unwrap_or(f64::NAN)))
    }
}

/// Days since the epoch for a civil date, after Howard Hinnant's
/// algorithm.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = if month > 2 { month - 3 } else { month + 9 } as i64;
    let day_of_year = (153 * month_prime + 2) / 5 + day as i64 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146097 + day_of_era - 719468
}

/// `Date.parse` for the ISO 8601 forms YouTube sends:
/// `YYYY-MM-DD`, optionally with `THH:MM[:SS[.fff]]` and `Z` or a
/// `±HH:MM` offset. A date alone is UTC midnight, as in the source.
fn parse_iso_date(value: &str) -> Option<f64> {
    let (date, time) = match value.split_once('T') {
        Some((date, time)) => (date, Some(time)),
        None => (value, None),
    };
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut millis = days_from_civil(year, month, day) as f64 * 86_400_000.0;
    if let Some(time) = time {
        let (time, offset_minutes) = if let Some(time) = time.strip_suffix('Z') {
            (time, 0)
        } else if let Some(index) = time.rfind(['+', '-']) {
            let (time, offset) = time.split_at(index);
            let sign = if offset.starts_with('-') { -1 } else { 1 };
            let (hours, minutes) = offset[1..].split_once(':')?;
            let offset: i64 = hours.parse::<i64>().ok()? * 60 + minutes.parse::<i64>().ok()?;
            (time, sign * offset)
        } else {
            (time, 0)
        };
        let mut parts = time.split(':');
        let hours: f64 = parts.next()?.parse().ok()?;
        let minutes: f64 = parts.next()?.parse().ok()?;
        let seconds: f64 = parts.next().map_or(Ok(0.0), str::parse).ok()?;
        if parts.next().is_some() || hours >= 24.0 || minutes >= 60.0 || seconds >= 60.0 {
            return None;
        }
        millis += ((hours * 60.0 + minutes - offset_minutes as f64) * 60.0 + seconds) * 1000.0;
    }
    Some(millis)
}

/// `getLocalSubscriptionPremiereUpdate`. `None` is the source's
/// `null`: a malformed, unavailable, or other video's response
/// cannot complete a premiere.
pub fn get_local_subscription_premiere_update(
    response: &LocalPremiereResponse,
    video_id: &str,
) -> Option<SubscriptionPremiereUpdate> {
    if response.video_id.as_deref() != Some(video_id) {
        return None;
    }
    let is_upcoming = response.is_upcoming;
    if response.playability_status.as_deref() != Some("OK") && !is_upcoming {
        return None;
    }
    // Finished premieres can omit isLive entirely once they become VODs.
    let live = match response.broadcast_is_live_now {
        LiveFlag::Bool(live) => Some(live),
        LiveFlag::NonBool => return None,
        LiveFlag::Absent => match response.details_is_live {
            LiveFlag::Bool(live) => Some(live),
            LiveFlag::NonBool => return None,
            LiveFlag::Absent => match numeric_count(response.length_seconds) {
                Some(length) if length > 0.0 => Some(false),
                _ => None,
            },
        },
    }?;
    let live_now = live && !is_upcoming;
    let mut update = state_update(live_now, is_upcoming);
    if !live_now && !is_upcoming {
        if let Some(publish_date) = &response.publish_date {
            if let Some(published) =
                parse_iso_date(publish_date).filter(|published| *published > 0.0)
            {
                update.published = Some(published);
            }
        }
    }
    if live_now || is_upcoming {
        if let Some(is_live_content) = response.is_live_content {
            update.is_premiere = Some(!is_live_content);
        }
    }
    update.view_count = if live_now {
        match &response.watching {
            WatchingCount::Found(Some(text)) => watching_count(text),
            _ => None,
        }
    } else {
        numeric_count(response.view_count)
    };
    update.length_seconds = numeric_count(response.length_seconds);
    Some(update)
}

/// The Invidious video fields
/// `getInvidiousSubscriptionPremiereUpdate` reads.
#[derive(Debug, Clone, PartialEq)]
pub struct InvidiousPremiereVideo {
    /// Whether `error` is present and truthy.
    pub has_error: bool,
    pub video_id: Option<String>,
    /// `liveNow` when it is a boolean.
    pub live_now: Option<bool>,
    pub is_upcoming: bool,
    /// `published` in seconds, when it is a number.
    pub published: Option<f64>,
    pub view_count: NumericInput,
    pub length_seconds: NumericInput,
}

/// `getInvidiousSubscriptionPremiereUpdate`.
pub fn get_invidious_subscription_premiere_update(
    video: &InvidiousPremiereVideo,
    video_id: &str,
) -> Option<SubscriptionPremiereUpdate> {
    if video.has_error || video.video_id.as_deref() != Some(video_id) {
        return None;
    }
    let live_now = video.live_now?;
    let mut update = state_update(live_now, video.is_upcoming);
    if !update.live_now && !update.is_upcoming {
        if let Some(published) = video
            .published
            .map(|published| published * 1000.0)
            .filter(|published| published.is_finite() && *published > 0.0)
        {
            update.published = Some(published);
        }
    }
    update.view_count = numeric_count(video.view_count);
    update.length_seconds = numeric_count(video.length_seconds);
    Some(update)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO_ID: &str = "premiere123";

    fn video() -> PremiereVideo {
        PremiereVideo {
            is_premiere: false,
            is_upcoming: None,
            premiere: None,
            live_now: false,
            is_live: false,
            premiere_date: None,
            premiere_timestamp: None,
        }
    }

    fn local() -> LocalPremiereResponse {
        LocalPremiereResponse {
            video_id: Some(VIDEO_ID.to_string()),
            is_upcoming: false,
            playability_status: Some("OK".to_string()),
            broadcast_is_live_now: LiveFlag::Bool(true),
            details_is_live: LiveFlag::Bool(true),
            is_live_content: Some(false),
            publish_date: None,
            view_count: NumericInput::Number(9000.0),
            length_seconds: NumericInput::Number(702.0),
            watching: WatchingCount::Found(Some("2,500 watching now".to_string())),
        }
    }

    fn invidious() -> InvidiousPremiereVideo {
        InvidiousPremiereVideo {
            has_error: false,
            video_id: Some(VIDEO_ID.to_string()),
            live_now: Some(false),
            is_upcoming: false,
            published: None,
            view_count: NumericInput::Missing,
            length_seconds: NumericInput::Missing,
        }
    }

    #[test]
    fn polls_due_and_running_premieres_only() {
        let upcoming = PremiereVideo {
            is_upcoming: Some(true),
            premiere_date: Some(Some(1000.0)),
            ..video()
        };
        assert!(!should_refresh_subscription_premiere(&upcoming, 999.0));
        assert!(should_refresh_subscription_premiere(&upcoming, 1000.0));

        let running = PremiereVideo {
            is_premiere: true,
            live_now: true,
            ..video()
        };
        assert!(should_refresh_subscription_premiere(&running, 1000.0));

        let ordinary = PremiereVideo {
            premiere_timestamp: Some(0.0),
            ..video()
        };
        assert!(!should_refresh_subscription_premiere(&ordinary, 1000.0));

        let live = PremiereVideo {
            is_live: true,
            ..video()
        };
        assert!(!should_refresh_subscription_premiere(&live, 1000.0));
    }

    #[test]
    fn polls_cached_premieres_with_only_a_scheduled_date() {
        let premiere = PremiereVideo {
            premiere_date: Some(Some(1000.0)),
            ..video()
        };
        assert!(!should_refresh_subscription_premiere(&premiere, 999.0));
        assert!(should_refresh_subscription_premiere(&premiere, 1000.0));
        let settled = PremiereVideo {
            is_upcoming: Some(false),
            premiere: Some(false),
            ..premiere
        };
        assert!(!should_refresh_subscription_premiere(&settled, 1000.0));
    }

    #[test]
    fn running_premiere_uses_concurrent_audience() {
        let update = get_local_subscription_premiere_update(&local(), VIDEO_ID).unwrap();
        assert_eq!(update.view_count, Some(2500.0));
        assert!(update.live_now);
        assert_eq!(update.is_premiere, Some(true));
        assert!(!update.is_upcoming);

        let mut response = local();
        response.watching = WatchingCount::Found(Some("0 watching now".to_string()));
        assert_eq!(
            get_local_subscription_premiere_update(&response, VIDEO_ID)
                .unwrap()
                .view_count,
            Some(0.0)
        );

        // A missing concurrent count keeps the cached audience
        // instead of using total views.
        response.watching = WatchingCount::NotFound;
        assert_eq!(
            get_local_subscription_premiere_update(&response, VIDEO_ID)
                .unwrap()
                .view_count,
            None
        );
    }

    #[test]
    fn ended_premiere_clears_flags_and_dates() {
        let mut response = local();
        response.broadcast_is_live_now = LiveFlag::Bool(false);
        response.details_is_live = LiveFlag::Bool(false);
        let update = get_local_subscription_premiere_update(&response, VIDEO_ID).unwrap();
        assert_eq!(update.view_count, Some(9000.0));
        assert_eq!(update.length_seconds, Some(702.0));
        assert!(!update.live_now);
        assert!(!update.is_live);
        assert_eq!(update.is_premiere, Some(false));
        assert!(!update.is_upcoming);
        assert!(!update.premiere);
        assert!(update.premiere_date_cleared);
        assert_eq!(update.premiere_timestamp, Some(0.0));

        let cached = PremiereVideo {
            premiere_timestamp: update.premiere_timestamp,
            ..video()
        };
        assert!(!should_refresh_subscription_premiere(&cached, 1000.0));
    }

    #[test]
    fn unavailable_or_malformed_responses_cannot_complete_a_premiere() {
        // A consent page extracts to no player response at all.
        let mut response = local();
        response.video_id = None;
        assert_eq!(
            get_local_subscription_premiere_update(&response, VIDEO_ID),
            None
        );

        let mut response = local();
        response.playability_status = Some("ERROR".to_string());
        assert_eq!(
            get_local_subscription_premiere_update(&response, VIDEO_ID),
            None
        );

        assert_eq!(
            get_local_subscription_premiere_update(&local(), "different-id"),
            None
        );
    }

    #[test]
    fn completed_premieres_can_omit_live_flags() {
        let mut response = local();
        response.broadcast_is_live_now = LiveFlag::Absent;
        response.details_is_live = LiveFlag::Absent;
        let update = get_local_subscription_premiere_update(&response, VIDEO_ID).unwrap();
        assert_eq!(update.is_premiere, Some(false));
        assert!(!update.live_now);
    }

    #[test]
    fn delayed_premieres_remain_eligible() {
        let mut response = local();
        response.is_upcoming = true;
        response.playability_status = Some("LIVE_STREAM_OFFLINE".to_string());
        response.broadcast_is_live_now = LiveFlag::Bool(false);
        let update = get_local_subscription_premiere_update(&response, VIDEO_ID).unwrap();
        assert!(update.is_upcoming);
        assert!(!update.live_now);
        assert_eq!(update.is_premiere, Some(true));

        let cached = PremiereVideo {
            is_upcoming: Some(update.is_upcoming),
            premiere_date: Some(Some(1000.0)),
            ..video()
        };
        assert!(should_refresh_subscription_premiere(&cached, 2000.0));
    }

    #[test]
    fn invidious_updates_the_same_cached_fields() {
        let mut video = invidious();
        video.live_now = Some(true);
        video.view_count = NumericInput::Number(1234.0);
        video.length_seconds = NumericInput::Number(0.0);
        let live = get_invidious_subscription_premiere_update(&video, VIDEO_ID).unwrap();
        assert!(live.live_now);
        assert_eq!(live.view_count, Some(1234.0));
        assert_eq!(live.is_premiere, None);

        let mut video = invidious();
        video.view_count = NumericInput::Number(9000.0);
        video.length_seconds = NumericInput::Number(702.0);
        let ended = get_invidious_subscription_premiere_update(&video, VIDEO_ID).unwrap();
        assert_eq!(ended.is_premiere, Some(false));
        assert_eq!(ended.length_seconds, Some(702.0));
        assert!(ended.premiere_date_cleared);

        let mut video = invidious();
        video.has_error = true;
        video.video_id = None;
        video.live_now = None;
        assert_eq!(
            get_invidious_subscription_premiere_update(&video, VIDEO_ID),
            None
        );
    }

    #[test]
    fn completion_uses_publication_date_only_when_valid() {
        let published = 1_789_026_626_910.0;
        let mut response = local();
        response.broadcast_is_live_now = LiveFlag::Bool(false);
        response.details_is_live = LiveFlag::Bool(false);
        response.publish_date = Some("2026-09-10T16:00:00Z".to_string());
        let update = get_local_subscription_premiere_update(&response, VIDEO_ID).unwrap();
        assert_eq!(update.published, Some(1_789_056_000_000.0));

        for publish_date in [None, Some(""), Some("invalid"), Some("1970-01-01")] {
            response.publish_date = publish_date.map(str::to_string);
            let update = get_local_subscription_premiere_update(&response, VIDEO_ID).unwrap();
            assert_eq!(update.published, None, "{publish_date:?}");
        }

        let mut video = invidious();
        video.published = Some(published / 1000.0);
        assert_eq!(
            get_invidious_subscription_premiere_update(&video, VIDEO_ID)
                .unwrap()
                .published,
            Some(published)
        );
        // A non-number published arrives as None; the rest are
        // numbers the source rejects.
        for published in [None, Some(0.0), Some(-1.0), Some(f64::INFINITY)] {
            video.published = published;
            assert_eq!(
                get_invidious_subscription_premiere_update(&video, VIDEO_ID)
                    .unwrap()
                    .published,
                None,
                "{published:?}"
            );
        }
    }

    #[test]
    fn running_and_upcoming_keep_cached_publication_date() {
        for upcoming in [false, true] {
            let mut response = local();
            response.is_upcoming = upcoming;
            response.broadcast_is_live_now = LiveFlag::Bool(!upcoming);
            response.publish_date = Some("2026-09-10T06:37:06Z".to_string());
            assert_eq!(
                get_local_subscription_premiere_update(&response, VIDEO_ID)
                    .unwrap()
                    .published,
                None
            );

            let mut video = invidious();
            video.live_now = Some(!upcoming);
            video.is_upcoming = upcoming;
            video.published = Some(1_789_022_226.0);
            assert_eq!(
                get_invidious_subscription_premiere_update(&video, VIDEO_ID)
                    .unwrap()
                    .published,
                None
            );
        }
    }

    #[test]
    fn iso_dates_parse_like_date_parse() {
        assert_eq!(parse_iso_date("1970-01-01"), Some(0.0));
        assert_eq!(parse_iso_date("1970-01-02"), Some(86_400_000.0));
        assert_eq!(
            parse_iso_date("2026-09-10T16:00:00Z"),
            parse_iso_date("2026-09-10T18:00:00+02:00")
        );
        assert_eq!(parse_iso_date("invalid"), None);
        assert_eq!(parse_iso_date(""), None);
    }
}
