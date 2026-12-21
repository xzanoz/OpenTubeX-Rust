//! History metadata repair, ported from `src/historyRepair.js`: the pure
//! selection, patch, and metadata-parsing logic. The asynchronous
//! `repairHistory` runner (concurrency, retries, cooldowns, cancellation,
//! batched saves through callbacks) is not ported; it needs an async and
//! callback design in Rust first.
//!
//! JavaScript records are loosely typed objects. Here every field is an
//! `Option`: `None` is an absent, `null`, or `undefined` value, and numeric
//! strings have already been coerced to `f64` by whoever builds the struct
//! (the JavaScript `Number(value)` coercion). `NaN` results such as an
//! unparseable date are also represented as `None`.

/// A history record, or fetched metadata in the same shape. Only public
/// video metadata belongs here; watch state and playlist context must never
/// be copied from the snapshot taken before the network request.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HistoryRecord {
    pub video_id: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub description: Option<String>,
    /// Milliseconds since the epoch.
    pub published: Option<f64>,
    pub length_seconds: Option<f64>,
    pub is_station: Option<bool>,
    pub is_live: Option<bool>,
    pub live_now: Option<bool>,
    pub is_upcoming: Option<bool>,
}

/// The fields a repair would change. `None` means the patch does not touch
/// that field, mirroring an absent key in the JavaScript patch object.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HistoryRepairPatch {
    pub video_id: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub description: Option<String>,
    pub published: Option<f64>,
    pub length_seconds: Option<f64>,
    pub is_live: Option<bool>,
    pub live_now: Option<bool>,
    pub is_upcoming: Option<bool>,
    pub pending_duration_repair: Option<bool>,
}

impl HistoryRepairPatch {
    /// Whether the patch changes anything besides carrying the video ID,
    /// the JavaScript `Object.keys(patch).length > 1` check.
    pub fn has_changes(&self) -> bool {
        self.title.is_some()
            || self.author.is_some()
            || self.author_id.is_some()
            || self.description.is_some()
            || self.published.is_some()
            || self.length_seconds.is_some()
            || self.is_live.is_some()
            || self.live_now.is_some()
            || self.is_upcoming.is_some()
            || self.pending_duration_repair.is_some()
    }
}

/// Why metadata could not be loaded. `RateLimit` and `Unavailable` mirror
/// the JavaScript error classes the repair runner classifies; `Http` keeps
/// the status code the runner checks for 429 and other 4xx responses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryRepairError {
    RateLimit(String),
    Unavailable(String),
    Http { status: u16, message: String },
    Failed(String),
}

fn non_empty(value: &Option<String>, placeholder: Option<&str>) -> bool {
    match value {
        Some(value) => !value.trim().is_empty() && Some(value.as_str()) != placeholder,
        None => false,
    }
}

fn positive(value: Option<f64>) -> bool {
    matches!(value, Some(value) if value.is_finite() && value > 0.0)
}

/// A YouTube video ID, without anything around it: the JavaScript
/// `/^[\w-]{11}$/` from `src/sharedUtils.js`.
pub fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

pub fn needs_history_repair(record: &HistoryRecord) -> bool {
    record.is_station != Some(true)
        && record.video_id.as_deref().is_some_and(is_video_id)
        && (!non_empty(&record.title, record.video_id.as_deref())
            || !non_empty(&record.author, None)
            || !non_empty(&record.author_id, None)
            || !positive(record.published)
            || !positive(record.length_seconds)
            || record.is_live == Some(true)
            || record.live_now == Some(true)
            || record.is_upcoming == Some(true))
}

pub fn history_repair_patch(
    record: &HistoryRecord,
    metadata: &HistoryRecord,
) -> Option<HistoryRepairPatch> {
    let mut patch = HistoryRepairPatch {
        video_id: record.video_id.clone(),
        ..Default::default()
    };
    if !non_empty(&record.title, record.video_id.as_deref()) && non_empty(&metadata.title, None) {
        patch.title = metadata.title.clone();
    }
    if !non_empty(&record.author, None) && non_empty(&metadata.author, None) {
        patch.author = metadata.author.clone();
    }
    if !non_empty(&record.author_id, None) && non_empty(&metadata.author_id, None) {
        patch.author_id = metadata.author_id.clone();
    }
    if !non_empty(&record.description, None) && non_empty(&metadata.description, None) {
        patch.description = metadata.description.clone();
    }
    if !positive(record.published) && positive(metadata.published) {
        patch.published = metadata.published;
    }
    if metadata.is_live == Some(true) || metadata.is_upcoming == Some(true) {
        patch.is_live = Some(metadata.is_live == Some(true));
        patch.live_now = Some(metadata.is_live == Some(true));
        patch.is_upcoming = Some(metadata.is_upcoming == Some(true));
    } else if metadata.is_live == Some(false)
        && metadata.is_upcoming == Some(false)
        && positive(metadata.length_seconds)
    {
        patch.length_seconds = metadata.length_seconds;
        patch.is_live = Some(false);
        patch.live_now = Some(false);
        patch.is_upcoming = Some(false);
    }
    // Drop fields the record already has, as the JavaScript original does.
    if patch.title.is_some() && patch.title == record.title {
        patch.title = None;
    }
    if patch.author.is_some() && patch.author == record.author {
        patch.author = None;
    }
    if patch.author_id.is_some() && patch.author_id == record.author_id {
        patch.author_id = None;
    }
    if patch.description.is_some() && patch.description == record.description {
        patch.description = None;
    }
    if patch.published.is_some() && patch.published == record.published {
        patch.published = None;
    }
    if patch.length_seconds.is_some() && patch.length_seconds == record.length_seconds {
        patch.length_seconds = None;
    }
    if patch.is_live.is_some() && patch.is_live == record.is_live {
        patch.is_live = None;
    }
    if patch.live_now.is_some() && patch.live_now == record.live_now {
        patch.live_now = None;
    }
    if patch.is_upcoming.is_some() && patch.is_upcoming == record.is_upcoming {
        patch.is_upcoming = None;
    }
    if patch.length_seconds.is_some() {
        // Sync this explicit correction once, even before the first sync or
        // if a newer repair arrives while another upload is still pending.
        patch.pending_duration_repair = Some(true);
    }
    patch.has_changes().then_some(patch)
}

/// Capture HTTP status before API clients turn it into an unstructured
/// error. The JavaScript original takes and returns the response object;
/// here the caller passes its `ok` and `status`.
pub fn check_history_repair_response(ok: bool, status: u16) -> Result<(), HistoryRepairError> {
    if ok {
        Ok(())
    } else {
        Err(HistoryRepairError::Http {
            status,
            message: format!("History metadata request failed with HTTP {status}"),
        })
    }
}

/// The parts of a player response the repair reads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerResponse {
    pub video_details: Option<VideoDetails>,
    pub playability_status: Option<PlayabilityStatus>,
    pub microformat: Option<PlayerMicroformat>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct VideoDetails {
    pub video_id: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub channel_id: Option<String>,
    pub short_description: Option<String>,
    pub length_seconds: Option<f64>,
    pub is_live: Option<bool>,
    pub is_upcoming: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayabilityStatus {
    pub status: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayerMicroformat {
    pub publish_date: Option<String>,
    pub live_broadcast_details: Option<LiveBroadcastDetails>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveBroadcastDetails {
    pub is_live_now: Option<bool>,
}

pub fn parse_history_repair_player(
    response: &PlayerResponse,
    video_id: &str,
) -> Result<HistoryRecord, HistoryRepairError> {
    let details = response.video_details.as_ref();
    if details.and_then(|details| details.video_id.as_deref()) != Some(video_id) {
        let status = response.playability_status.as_ref();
        let reason = status.and_then(|status| status.reason.as_deref());
        if status.and_then(|status| status.status.as_deref()) == Some("LOGIN_REQUIRED")
            && reason.is_some_and(|reason| reason.to_lowercase().contains("bot"))
        {
            return Err(HistoryRepairError::RateLimit(
                reason.unwrap_or_default().to_string(),
            ));
        }
        return Err(HistoryRepairError::Unavailable(
            "Video metadata unavailable".to_string(),
        ));
    }
    let details = details.expect("video ID matched");
    let microformat = response.microformat.as_ref();
    Ok(HistoryRecord {
        video_id: None,
        title: details.title.clone(),
        author: details.author.clone(),
        author_id: details.channel_id.clone(),
        description: details.short_description.clone(),
        published: microformat
            .and_then(|microformat| microformat.publish_date.as_deref())
            .and_then(parse_date_ms),
        length_seconds: details.length_seconds.filter(|value| !value.is_nan()),
        is_station: None,
        // isLiveContent also marks ended streams and cannot identify a live
        // video, so it is deliberately not represented here.
        is_live: Some(
            details.is_upcoming != Some(true)
                && microformat
                    .and_then(|microformat| microformat.live_broadcast_details.as_ref())
                    .and_then(|details| details.is_live_now)
                    .or(details.is_live)
                    == Some(true),
        ),
        live_now: None,
        is_upcoming: Some(details.is_upcoming == Some(true)),
    })
}

// yt-dlp appends the extraction's date and time to the title of a
// livestream, unlike to its fulltitle.
const HISTORY_REPAIR_OUTPUT_TEMPLATE: &str = "%(.{id,fulltitle,title,channel,uploader,channel_id,description,duration,timestamp,upload_date,is_live,live_status})j";

pub fn history_repair_yt_dlp_arguments() -> [&'static str; 9] {
    [
        "--no-playlist",
        "--no-warnings",
        "--no-progress",
        "--socket-timeout",
        "15",
        "--skip-download",
        "--ignore-no-formats-error",
        "--print",
        HISTORY_REPAIR_OUTPUT_TEMPLATE,
    ]
}

/// The `error` field value for a yt-dlp failure, sanitized so native
/// adapters do not expose cookie paths.
pub fn history_repair_yt_dlp_error(message: Option<&str>) -> &'static str {
    let message = message.unwrap_or_default().to_lowercase();
    // The JavaScript /429|too many requests|rate.?limit|confirm.*not a bot/i.
    let rate_limit = message.contains("429")
        || message.contains("too many requests")
        || message.match_indices("rate").any(|(index, _)| {
            let rest = &message[index + 4..];
            rest.starts_with("limit")
                || rest.chars().next().is_some_and(|_| {
                    rest[rest.chars().next().unwrap().len_utf8()..].starts_with("limit")
                })
        })
        || message
            .find("confirm")
            .zip(message.rfind("not a bot"))
            .is_some_and(|(confirm, bot)| confirm < bot);
    if rate_limit {
        "rate-limit"
    } else {
        "History metadata unavailable"
    }
}

/// The yt-dlp JSON fields the repair reads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct YtDlpInfo {
    pub error: Option<String>,
    pub id: Option<String>,
    pub fulltitle: Option<String>,
    pub title: Option<String>,
    pub channel: Option<String>,
    pub uploader: Option<String>,
    pub channel_id: Option<String>,
    pub description: Option<String>,
    pub duration: Option<f64>,
    pub timestamp: Option<f64>,
    pub upload_date: Option<String>,
    pub is_live: Option<bool>,
    pub live_status: Option<String>,
}

pub fn parse_history_repair_yt_dlp(
    info: &YtDlpInfo,
    video_id: &str,
) -> Result<HistoryRecord, HistoryRepairError> {
    if let Some(error) = info.error.as_deref().filter(|error| !error.is_empty()) {
        return Err(if error == "rate-limit" {
            HistoryRepairError::RateLimit("YouTube rate limited history repair".to_string())
        } else {
            HistoryRepairError::Failed("yt-dlp could not load history metadata".to_string())
        });
    }
    if info.id.as_deref() != Some(video_id) {
        return Err(HistoryRepairError::Unavailable(
            "Video metadata unavailable".to_string(),
        ));
    }
    // The JavaScript `a || b`: an empty string falls through too.
    let first = |a: &Option<String>, b: &Option<String>| {
        a.clone()
            .filter(|value| !value.is_empty())
            .or_else(|| b.clone())
    };
    Ok(HistoryRecord {
        video_id: None,
        title: first(&info.fulltitle, &info.title),
        author: first(&info.channel, &info.uploader),
        author_id: info.channel_id.clone(),
        description: info.description.clone(),
        published: if positive(info.timestamp) {
            info.timestamp.map(|timestamp| timestamp * 1000.0)
        } else {
            info.upload_date.as_deref().and_then(parse_upload_date_ms)
        },
        length_seconds: info.duration.filter(|value| !value.is_nan()),
        is_station: None,
        is_live: Some(
            info.live_status.as_deref() != Some("is_upcoming")
                && (info.is_live == Some(true) || info.live_status.as_deref() == Some("is_live")),
        ),
        live_now: None,
        is_upcoming: Some(info.live_status.as_deref() == Some("is_upcoming")),
    })
}

/// `Date.parse` for the ISO dates the metadata sources produce:
/// `YYYY-MM-DD`, optionally followed by `THH:MM:SS`, a fractional second,
/// and `Z` or a `±HH:MM` offset. A date-time without an offset is read as
/// UTC, where JavaScript would read it as local time. Anything else is
/// `None`, the JavaScript `NaN`.
fn parse_date_ms(value: &str) -> Option<f64> {
    let bytes = value.as_bytes();
    if bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let number = |range: std::ops::Range<usize>| value.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let mut ms = days_from_civil(year, month, day)? * 86_400_000;
    if bytes.len() == 10 {
        return Some(ms as f64);
    }
    if bytes[10] != b'T' || bytes.len() < 19 || bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    ms += (hour * 3600 + minute * 60 + second) * 1000;
    let mut rest = &value[19..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits: String = fraction.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            return None;
        }
        ms += format!("{digits:0<3}")[..3].parse::<i64>().ok()?;
        rest = &fraction[digits.len()..];
    }
    match rest {
        "" | "Z" => Some(ms as f64),
        _ => {
            let sign = match rest.as_bytes().first() {
                Some(b'+') => 1,
                Some(b'-') => -1,
                _ => return None,
            };
            let offset = rest[1..].replace(':', "");
            if offset.len() != 4 || !offset.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            let offset_ms =
                (offset[..2].parse::<i64>().ok()? * 60 + offset[2..].parse::<i64>().ok()?) * 60_000;
            Some((ms - sign * offset_ms) as f64)
        }
    }
}

/// A yt-dlp `upload_date`, `YYYYMMDD`, as `Date.parse("YYYY-MM-DD")`.
fn parse_upload_date_ms(value: &str) -> Option<f64> {
    if value.len() != 8 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let year = value[..4].parse().ok()?;
    let month = value[4..6].parse().ok()?;
    let day = value[6..].parse().ok()?;
    days_from_civil(year, month, day).map(|days| (days * 86_400_000) as f64)
}

/// Days since 1970-01-01 for a valid civil date, after Howard Hinnant's
/// algorithm. Invalid months and days are `None`.
fn days_from_civil(year: i64, month: i64, day: i64) -> Option<i64> {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if day < 1 || day > days_in_month {
        return None;
    }
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some(era * 146_097 + day_of_era - 719_468)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> HistoryRecord {
        HistoryRecord {
            video_id: Some("abcdefghijk".into()),
            title: Some("Video".into()),
            author: Some("Channel".into()),
            author_id: Some("channel".into()),
            published: Some(1.0),
            length_seconds: Some(0.0),
            is_live: Some(true),
            ..Default::default()
        }
    }

    fn metadata() -> HistoryRecord {
        HistoryRecord {
            length_seconds: Some(120.0),
            is_live: Some(false),
            is_upcoming: Some(false),
            ..Default::default()
        }
    }

    #[test]
    fn selects_incomplete_imports_and_live_entries() {
        assert!(needs_history_repair(&record()));
        assert!(!needs_history_repair(&HistoryRecord {
            is_station: Some(true),
            ..record()
        }));
        let complete = HistoryRecord {
            length_seconds: Some(120.0),
            is_live: Some(false),
            ..record()
        };
        assert!(!needs_history_repair(&complete));
        assert!(needs_history_repair(&HistoryRecord {
            author_id: Some(String::new()),
            ..complete
        }));
        assert!(!needs_history_repair(&HistoryRecord {
            video_id: Some("twitch:123".into()),
            ..record()
        }));
    }

    #[test]
    fn video_id_placeholder_title_is_selected_and_repaired() {
        let imported = HistoryRecord {
            title: Some("abcdefghijk".into()),
            length_seconds: Some(120.0),
            is_live: Some(false),
            live_now: Some(false),
            is_upcoming: Some(false),
            ..record()
        };
        assert!(needs_history_repair(&imported));
        let patch = history_repair_patch(
            &imported,
            &HistoryRecord {
                title: Some("Recovered title".into()),
                ..metadata()
            },
        )
        .unwrap();
        assert_eq!(
            patch,
            HistoryRepairPatch {
                video_id: Some("abcdefghijk".into()),
                title: Some("Recovered title".into()),
                ..Default::default()
            }
        );
        assert!(!needs_history_repair(&HistoryRecord {
            title: Some("Recovered title".into()),
            ..imported
        }));
    }

    #[test]
    fn confirmed_duration_repairs_false_live_flags() {
        assert_eq!(
            history_repair_patch(&record(), &metadata()).unwrap(),
            HistoryRepairPatch {
                video_id: Some("abcdefghijk".into()),
                length_seconds: Some(120.0),
                is_live: Some(false),
                live_now: Some(false),
                is_upcoming: Some(false),
                pending_duration_repair: Some(true),
                ..Default::default()
            }
        );
        // Without explicit broadcast status, or without a duration, no patch.
        assert_eq!(
            history_repair_patch(
                &record(),
                &HistoryRecord {
                    length_seconds: Some(120.0),
                    ..Default::default()
                }
            ),
            None
        );
        assert_eq!(
            history_repair_patch(
                &record(),
                &HistoryRecord {
                    length_seconds: Some(0.0),
                    ..metadata()
                }
            ),
            None
        );
    }

    #[test]
    fn active_streams_and_upcoming_videos_keep_verified_status() {
        let live = history_repair_patch(
            &HistoryRecord {
                is_live: Some(false),
                ..record()
            },
            &HistoryRecord {
                length_seconds: Some(120.0),
                is_live: Some(true),
                is_upcoming: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(live.is_live, Some(true));
        assert_eq!(live.live_now, Some(true));
        assert_eq!(live.length_seconds, None);
        let upcoming = history_repair_patch(
            &record(),
            &HistoryRecord {
                length_seconds: Some(120.0),
                is_live: Some(false),
                is_upcoming: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(upcoming.is_upcoming, Some(true));
        assert_eq!(upcoming.length_seconds, None);
    }

    #[test]
    fn missing_channel_metadata_filled_without_replacing_title() {
        let patch = history_repair_patch(
            &HistoryRecord {
                author: Some(String::new()),
                author_id: None,
                ..record()
            },
            &HistoryRecord {
                author: Some("Recovered channel".into()),
                author_id: Some("channel-id".into()),
                title: Some("New title".into()),
                ..metadata()
            },
        )
        .unwrap();
        assert_eq!(patch.author.as_deref(), Some("Recovered channel"));
        assert_eq!(patch.author_id.as_deref(), Some("channel-id"));
        assert_eq!(patch.title, None);
    }

    #[test]
    fn missing_publication_date_is_selected_and_repaired() {
        // JavaScript undefined, null, and '' all arrive here as None.
        for published in [None, Some(0.0)] {
            let imported = HistoryRecord {
                published,
                length_seconds: Some(120.0),
                is_live: Some(false),
                ..record()
            };
            assert!(needs_history_repair(&imported));
            let patch = history_repair_patch(
                &imported,
                &HistoryRecord {
                    published: Some(123.0),
                    ..metadata()
                },
            )
            .unwrap();
            assert_eq!(patch.published, Some(123.0));
        }
    }

    #[test]
    fn player_parse_ignores_is_live_content_for_ended_streams() {
        let response = PlayerResponse {
            video_details: Some(VideoDetails {
                video_id: Some("abcdefghijk".into()),
                length_seconds: Some(120.0),
                ..Default::default()
            }),
            ..Default::default()
        };
        let parsed = parse_history_repair_player(&response, "abcdefghijk").unwrap();
        assert_eq!(parsed.is_live, Some(false));
        assert_eq!(parsed.length_seconds, Some(120.0));
        assert!(matches!(
            parse_history_repair_player(&PlayerResponse::default(), "abcdefghijk"),
            Err(HistoryRepairError::Unavailable(_))
        ));
    }

    #[test]
    fn player_broadcast_status_overrides_legacy_live_flag() {
        for is_upcoming in [false, true] {
            let response = PlayerResponse {
                video_details: Some(VideoDetails {
                    video_id: Some("abcdefghijk".into()),
                    length_seconds: Some(120.0),
                    is_live: Some(true),
                    is_upcoming: Some(is_upcoming),
                    ..Default::default()
                }),
                microformat: Some(PlayerMicroformat {
                    live_broadcast_details: Some(LiveBroadcastDetails {
                        is_live_now: Some(false),
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let parsed = parse_history_repair_player(&response, "abcdefghijk").unwrap();
            assert_eq!(parsed.is_live, Some(false));
            let patch = history_repair_patch(&record(), &parsed).unwrap();
            assert_eq!(patch.is_live, Some(false));
            assert_eq!(patch.live_now, Some(false));
            assert_eq!(patch.is_upcoming, Some(is_upcoming));
        }
        // Upcoming suppresses the legacy flag even without broadcast metadata.
        let response = PlayerResponse {
            video_details: Some(VideoDetails {
                video_id: Some("abcdefghijk".into()),
                is_live: Some(true),
                is_upcoming: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            parse_history_repair_player(&response, "abcdefghijk")
                .unwrap()
                .is_live,
            Some(false)
        );
    }

    #[test]
    fn player_bot_check_is_a_rate_limit() {
        let response = PlayerResponse {
            playability_status: Some(PlayabilityStatus {
                status: Some("LOGIN_REQUIRED".into()),
                reason: Some("Sign in to confirm you’re not a bot".into()),
            }),
            ..Default::default()
        };
        assert!(matches!(
            parse_history_repair_player(&response, "abcdefghijk"),
            Err(HistoryRepairError::RateLimit(_))
        ));
        assert_eq!(
            check_history_repair_response(false, 429),
            Err(HistoryRepairError::Http {
                status: 429,
                message: "History metadata request failed with HTTP 429".into(),
            })
        );
        assert_eq!(check_history_repair_response(true, 200), Ok(()));
    }

    #[test]
    fn yt_dlp_parse_repairs_without_overwriting_watch_state() {
        let info = YtDlpInfo {
            id: Some("abcdefghijk".into()),
            title: Some("Recovered title".into()),
            channel: Some("Channel".into()),
            channel_id: Some("channel".into()),
            duration: Some(120.0),
            upload_date: Some("20250920".into()),
            live_status: Some("was_live".into()),
            ..Default::default()
        };
        let parsed = parse_history_repair_yt_dlp(&info, "abcdefghijk").unwrap();
        assert_eq!(parsed.published, Some(1_758_326_400_000.0)); // 2025-09-20 UTC
        assert_eq!(parsed.author_id.as_deref(), Some("channel"));
        assert_eq!(
            history_repair_patch(&record(), &parsed).unwrap(),
            HistoryRepairPatch {
                video_id: Some("abcdefghijk".into()),
                length_seconds: Some(120.0),
                is_live: Some(false),
                live_now: Some(false),
                is_upcoming: Some(false),
                pending_duration_repair: Some(true),
                ..Default::default()
            }
        );
        assert!(parse_history_repair_yt_dlp(
            &YtDlpInfo {
                id: Some("wrong".into()),
                ..Default::default()
            },
            "abcdefghijk"
        )
        .is_err());
        let upcoming = parse_history_repair_yt_dlp(
            &YtDlpInfo {
                id: Some("abcdefghijk".into()),
                timestamp: Some(123.0),
                live_status: Some("is_upcoming".into()),
                ..Default::default()
            },
            "abcdefghijk",
        )
        .unwrap();
        assert_eq!(upcoming.is_upcoming, Some(true));
        assert_eq!(upcoming.published, Some(123_000.0));
    }

    #[test]
    fn yt_dlp_live_title_keeps_fulltitle_and_upcoming_overrides_live() {
        let parsed = parse_history_repair_yt_dlp(
            &YtDlpInfo {
                id: Some("abcdefghijk".into()),
                fulltitle: Some("Stream".into()),
                title: Some("Stream 2026-01-02 03:04".into()),
                live_status: Some("is_live".into()),
                ..Default::default()
            },
            "abcdefghijk",
        )
        .unwrap();
        assert_eq!(parsed.title.as_deref(), Some("Stream"));
        let parsed = parse_history_repair_yt_dlp(
            &YtDlpInfo {
                id: Some("abcdefghijk".into()),
                is_live: Some(true),
                live_status: Some("is_upcoming".into()),
                ..Default::default()
            },
            "abcdefghijk",
        )
        .unwrap();
        assert_eq!(parsed.is_upcoming, Some(true));
        assert_eq!(parsed.is_live, Some(false));
        assert_eq!(
            history_repair_patch(&record(), &parsed).unwrap().live_now,
            Some(false)
        );
    }

    #[test]
    fn yt_dlp_errors_preserve_rate_limits_without_details() {
        for message in [
            "HTTP Error 429",
            "Too Many Requests",
            "Sign in to confirm you’re not a bot",
            "rate-limit exceeded",
        ] {
            assert_eq!(history_repair_yt_dlp_error(Some(message)), "rate-limit");
        }
        assert_eq!(
            history_repair_yt_dlp_error(Some("Cannot read /private/cookies.txt")),
            "History metadata unavailable"
        );
        assert_eq!(
            history_repair_yt_dlp_error(None),
            "History metadata unavailable"
        );
        assert!(matches!(
            parse_history_repair_yt_dlp(
                &YtDlpInfo {
                    error: Some("rate-limit".into()),
                    ..Default::default()
                },
                "abcdefghijk"
            ),
            Err(HistoryRepairError::RateLimit(_))
        ));
        assert_eq!(history_repair_yt_dlp_arguments().len(), 9);
    }

    #[test]
    fn date_parsing_matches_date_parse_for_iso_dates() {
        assert_eq!(parse_date_ms("1970-01-01"), Some(0.0));
        assert_eq!(parse_date_ms("2025-09-20"), Some(1_758_326_400_000.0));
        assert_eq!(
            parse_date_ms("2025-09-20T12:00:00.500Z"),
            Some(1_758_369_600_500.0)
        );
        assert_eq!(
            parse_date_ms("2025-09-20T12:00:00+02:00"),
            Some(1_758_362_400_000.0)
        );
        assert_eq!(parse_date_ms("2025-02-29"), None);
        assert_eq!(parse_date_ms("not a date"), None);
        assert_eq!(parse_upload_date_ms("20240229"), Some(1_709_164_800_000.0));
        assert_eq!(parse_upload_date_ms("20251301"), None);
    }
}
