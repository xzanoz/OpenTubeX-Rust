//! Port of `src/recommendation-learning.js`: the evidence record
//! behind learned interests, kept per video so deleting one video's
//! history also removes its learned contribution.
//!
//! Caller boundary: storage, serialization of writes per datastore,
//! and the clock stay with the caller, which passes `now` in. Raw
//! fields arrive mapped by type: a non-string text field or video ID
//! is `None`, `length_seconds`/`published` carry the JavaScript
//! `Number(value)` result (`NaN` when that conversion fails), and
//! `is_short` keeps the `null`/`undefined` case apart from `false`
//! because the source treats them differently. Extra fields a
//! previous record carries are the caller's to preserve; this module
//! owns the fields below. Text limits count UTF-16 code units as
//! `String.slice` does, except that a surrogate pair straddling the
//! limit is dropped whole rather than split. The pure cases in
//! `tests/unit/recommendation-learning.test.mjs` are mirrored below;
//! its datastore cases belong to `src/datastores/recommendations.js`.

pub const RECOMMENDATION_RECORD_LIMIT: usize = 1500;
pub const RECOMMENDATION_RETENTION_MS: f64 = 180.0 * 86_400_000.0;

/// One video as it may arrive from a card or playback, fields already
/// mapped by type by the caller.
#[derive(Debug, Clone, PartialEq)]
pub struct RawRecommendationVideo {
    pub video_id: Option<String>,
    pub title: Option<String>,
    pub author_id: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    /// `None` when `keywords` is not an array; non-string entries
    /// arrive as `None` inside the list.
    pub keywords: Option<Vec<Option<String>>>,
    pub length_seconds: f64,
    pub published: f64,
    pub is_short: Option<bool>,
    pub is_music: Option<bool>,
}

/// The bounded metadata a record keeps about its video.
#[derive(Debug, Clone, PartialEq)]
pub struct RecommendationVideo {
    pub video_id: String,
    pub title: String,
    pub author_id: String,
    pub author: String,
    pub description: String,
    pub keywords: Vec<String>,
    pub length_seconds: f64,
    pub published: f64,
    pub is_short: bool,
    pub is_music: bool,
}

/// Watch evidence from one playback session.
#[derive(Debug, Clone, PartialEq)]
pub struct RecommendationSession {
    pub session_id: String,
    pub seconds: f64,
    pub at: f64,
}

/// One evidence record: the video metadata plus what the user did
/// with it. `_id` in the source is always the video ID.
#[derive(Debug, Clone, PartialEq)]
pub struct RecommendationRecord {
    pub video: RecommendationVideo,
    pub updated_at: f64,
    pub sessions: Vec<RecommendationSession>,
    pub watch_seconds: Option<f64>,
    pub last_watch_seconds: Option<f64>,
    pub watched_at: Option<f64>,
    pub last_feed_id: Option<String>,
    pub impressions: Vec<f64>,
    pub clicked_at: Option<f64>,
    pub feedback: Option<String>,
    pub feedback_at: Option<f64>,
}

/// What happened to the video. `seconds` is `None` when the event's
/// `seconds` is not a number, as `Number.isFinite` rejects those.
#[derive(Debug, Clone, PartialEq)]
pub struct RecommendationEvent {
    pub kind: String,
    pub video: Option<RawRecommendationVideo>,
    pub session_id: Option<String>,
    pub seconds: Option<f64>,
    pub feed_id: Option<String>,
}

/// `String.slice(0, limit)`, counting UTF-16 code units.
fn slice_utf16(value: &str, limit: usize) -> String {
    let mut units = 0;
    let mut end = 0;
    for (index, ch) in value.char_indices() {
        let width = ch.len_utf16();
        if units + width > limit {
            break;
        }
        units += width;
        end = index + ch.len_utf8();
    }
    value[..end].to_string()
}

fn text(value: &Option<String>, limit: usize) -> String {
    value
        .as_deref()
        .map_or(String::new(), |value| slice_utf16(value, limit))
}

fn is_word_id(value: &str) -> bool {
    !value.is_empty()
        && value.chars().count() <= 100
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

/// `recommendationVideo`: the bounded metadata, or `None` for
/// malformed evidence.
pub fn recommendation_video(video: Option<&RawRecommendationVideo>) -> Option<RecommendationVideo> {
    let video = video?;
    let video_id = video.video_id.as_deref()?;
    if !is_word_id(video_id)
        || ["meta", "__proto__", "constructor", "prototype"].contains(&video_id)
    {
        return None;
    }
    let bounded_number = |value: f64| {
        if value.is_finite() {
            value.max(0.0)
        } else {
            0.0
        }
    };
    Some(RecommendationVideo {
        video_id: video_id.to_string(),
        title: text(&video.title, 512),
        author_id: text(&video.author_id, 100),
        author: text(&video.author, 200),
        description: text(&video.description, 1500),
        keywords: video
            .keywords
            .as_ref()
            .map(|keywords| {
                keywords
                    .iter()
                    .filter_map(|word| word.clone())
                    .take(24)
                    .collect()
            })
            .unwrap_or_default(),
        length_seconds: bounded_number(video.length_seconds),
        published: bounded_number(video.published),
        is_short: video.is_short == Some(true),
        is_music: video.is_music == Some(true),
    })
}

/// `updateRecommendationRecord`: apply an idempotent observation.
/// `None` means the previous record stands unchanged, as the source
/// returns it as-is; the caller keeps whatever it already had,
/// including nothing.
pub fn update_recommendation_record(
    previous: Option<&RecommendationRecord>,
    event: &RecommendationEvent,
    now: f64,
) -> Option<RecommendationRecord> {
    let mut video = recommendation_video(event.video.as_ref())?;
    if ![
        "impression",
        "click",
        "watch",
        "positive",
        "dismiss",
        "blockChannel",
        "clearFeedback",
    ]
    .contains(&event.kind.as_str())
    {
        return None;
    }
    // Cards often omit metadata available during playback. Keep that evidence.
    if let Some(previous) = previous {
        let kept = &previous.video;
        if video.title.is_empty() && !kept.title.is_empty() {
            video.title = kept.title.clone();
        }
        if video.author_id.is_empty() && !kept.author_id.is_empty() {
            video.author_id = kept.author_id.clone();
        }
        if video.author.is_empty() && !kept.author.is_empty() {
            video.author = kept.author.clone();
        }
        if video.description.is_empty() && !kept.description.is_empty() {
            video.description = kept.description.clone();
        }
        if video.length_seconds == 0.0 && kept.length_seconds != 0.0 {
            video.length_seconds = kept.length_seconds;
        }
        if video.published == 0.0 && kept.published != 0.0 {
            video.published = kept.published;
        }
        if video.keywords.is_empty() && !kept.keywords.is_empty() {
            video.keywords = kept.keywords.clone();
        }
        if kept.is_music {
            // Cards can lack the music mark that playback found.
            video.is_music = true;
        }
    }
    if event
        .video
        .as_ref()
        .is_some_and(|raw| raw.is_short.is_none())
    {
        video.is_short = previous.is_some_and(|previous| previous.video.is_short);
    }

    let mut record = RecommendationRecord {
        video,
        updated_at: now,
        sessions: previous.map_or_else(Vec::new, |previous| previous.sessions.clone()),
        watch_seconds: previous.and_then(|previous| previous.watch_seconds),
        last_watch_seconds: previous.and_then(|previous| previous.last_watch_seconds),
        watched_at: previous.and_then(|previous| previous.watched_at),
        last_feed_id: previous.and_then(|previous| previous.last_feed_id.clone()),
        impressions: previous.map_or_else(Vec::new, |previous| previous.impressions.clone()),
        clicked_at: previous.and_then(|previous| previous.clicked_at),
        feedback: previous.and_then(|previous| previous.feedback.clone()),
        feedback_at: previous.and_then(|previous| previous.feedback_at),
    };

    match event.kind.as_str() {
        "watch" => {
            let session_id = event.session_id.as_deref().filter(|id| is_word_id(id))?;
            let seconds = event
                .seconds
                .filter(|seconds| seconds.is_finite() && *seconds > 0.0)?;
            let previous_seconds = record
                .sessions
                .iter()
                .find(|session| session.session_id == session_id)
                .map_or(0.0, |session| session.seconds);
            let seconds = seconds.min(24.0 * 3600.0);
            if seconds <= previous_seconds {
                return None;
            }
            match record
                .sessions
                .iter_mut()
                .find(|session| session.session_id == session_id)
            {
                Some(session) => {
                    session.seconds = seconds;
                    session.at = now;
                }
                None => record.sessions.push(RecommendationSession {
                    session_id: session_id.to_string(),
                    seconds,
                    at: now,
                }),
            }
            // Newest sessions first, as the source rebuilds the object.
            record
                .sessions
                .sort_by(|a, b| b.at.partial_cmp(&a.at).unwrap_or(std::cmp::Ordering::Equal));
            record.sessions.truncate(8);
            record.watch_seconds = Some(
                (record.watch_seconds.unwrap_or(0.0) + seconds - previous_seconds).min(1_000_000.0),
            );
            record.last_watch_seconds = Some(seconds);
            record.watched_at = Some(now);
        }
        "impression" => {
            // Count visibility once per feed, even across shelf paging
            // and re-renders.
            let feed_id = event.feed_id.as_deref()?;
            if previous.and_then(|previous| previous.last_feed_id.as_deref()) == Some(feed_id) {
                return None;
            }
            record.last_feed_id = Some(slice_utf16(feed_id, 100));
            record.impressions.push(now);
            let excess = record.impressions.len().saturating_sub(12);
            record.impressions.drain(..excess);
        }
        "click" => record.clicked_at = Some(now),
        "clearFeedback" => {
            if previous.is_none_or(|previous| previous.feedback.is_none()) {
                return None;
            }
            record.feedback = None;
            record.feedback_at = None;
        }
        feedback => {
            record.feedback = Some(feedback.to_string());
            record.feedback_at = Some(now);
        }
    }
    Some(record)
}

/// One playback sample. `rate` defaults to 1 in the source; the
/// caller passes it explicitly.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackSample {
    pub video_id: String,
    pub time: f64,
    pub now: f64,
    pub playing: bool,
}

/// `sampleRecommendationPlayback`: conservative watch sampling, so
/// seeks, stalls and suspended timers teach nothing. Returns the
/// current sample to keep and the seconds it earned.
pub fn sample_recommendation_playback(
    previous: Option<&PlaybackSample>,
    current: PlaybackSample,
    rate: f64,
) -> (PlaybackSample, f64) {
    let Some(previous) = previous.filter(|previous| {
        current.playing && previous.playing && previous.video_id == current.video_id
    }) else {
        return (current, 0.0);
    };
    let elapsed = (current.now - previous.now) / 1000.0;
    let advance = current.time - previous.time;
    if elapsed <= 0.0 || elapsed > 5.0 || advance <= 0.0 || advance > elapsed * rate.max(1.0) + 1.0
    {
        return (current, 0.0);
    }
    let seconds = advance.min(elapsed * rate.max(0.25));
    (current, seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_video() -> RawRecommendationVideo {
        RawRecommendationVideo {
            video_id: Some("linux-video".to_string()),
            title: Some("Linux desktop".to_string()),
            author_id: Some("channel".to_string()),
            author: None,
            description: None,
            keywords: None,
            length_seconds: 600.0,
            published: f64::NAN,
            is_short: None,
            is_music: None,
        }
    }

    fn event(kind: &str) -> RecommendationEvent {
        RecommendationEvent {
            kind: kind.to_string(),
            video: Some(raw_video()),
            session_id: None,
            seconds: None,
            feed_id: None,
        }
    }

    #[test]
    fn malformed_evidence_is_rejected_and_metadata_is_bounded() {
        for video_id in [
            "meta",
            "__proto__",
            "constructor",
            "prototype",
            "",
            "has space",
        ] {
            let mut video = raw_video();
            video.video_id = Some(video_id.to_string());
            assert_eq!(recommendation_video(Some(&video)), None, "{video_id}");
        }
        let mut video = raw_video();
        video.video_id = None;
        assert_eq!(recommendation_video(Some(&video)), None);
        assert_eq!(recommendation_video(None), None);
        assert_eq!(
            update_recommendation_record(None, &event("invalid"), 1.0),
            None
        );

        let mut video = raw_video();
        video.description = Some("x".repeat(5000));
        video.length_seconds = f64::INFINITY;
        video.keywords = Some(
            (0..30)
                .map(|index| Some(format!("word{index}")))
                .chain([None])
                .collect(),
        );
        let stored = recommendation_video(Some(&video)).unwrap();
        assert_eq!(stored.description.len(), 1500);
        assert_eq!(stored.length_seconds, 0.0);
        assert_eq!(stored.keywords.len(), 24);
    }

    #[test]
    fn cumulative_watch_observations_are_idempotent() {
        let mut record = None;
        for seconds in [10.0, 20.0, 5.0, 20.0] {
            let mut watch = event("watch");
            watch.session_id = Some("session".to_string());
            watch.seconds = Some(seconds);
            if let Some(updated) = update_recommendation_record(record.as_ref(), &watch, 1000.0) {
                record = Some(updated);
            }
        }
        assert_eq!(record.as_ref().unwrap().watch_seconds, Some(20.0));

        let mut watch = event("watch");
        watch.session_id = Some("second-session".to_string());
        watch.seconds = Some(7.0);
        let record = update_recommendation_record(record.as_ref(), &watch, 2000.0).unwrap();
        assert_eq!(record.watch_seconds, Some(27.0));
        assert_eq!(record.last_watch_seconds, Some(7.0));
        assert_eq!(record.watched_at, Some(2000.0));
        // Newest session first.
        assert_eq!(record.sessions[0].session_id, "second-session");
    }

    #[test]
    fn watch_rejects_bad_sessions_and_caps_seconds() {
        for (session_id, seconds) in [
            (None, Some(10.0)),
            (Some("bad session"), Some(10.0)),
            (Some("session"), None),
            (Some("session"), Some(0.0)),
            (Some("session"), Some(f64::NAN)),
        ] {
            let mut watch = event("watch");
            watch.session_id = session_id.map(str::to_string);
            watch.seconds = seconds;
            assert_eq!(update_recommendation_record(None, &watch, 1.0), None);
        }
        let mut watch = event("watch");
        watch.session_id = Some("session".to_string());
        watch.seconds = Some(48.0 * 3600.0);
        let record = update_recommendation_record(None, &watch, 1.0).unwrap();
        assert_eq!(record.sessions[0].seconds, 24.0 * 3600.0);
    }

    #[test]
    fn sparse_impression_keeps_learned_metadata() {
        let mut watch = event("watch");
        watch.video.as_mut().unwrap().description = Some("KDE Plasma widgets".to_string());
        watch.video.as_mut().unwrap().keywords = Some(vec![Some("Plasma".to_string())]);
        watch.video.as_mut().unwrap().is_music = Some(true);
        watch.session_id = Some("session".to_string());
        watch.seconds = Some(120.0);
        let learned = update_recommendation_record(None, &watch, 1000.0).unwrap();

        let mut impression = event("impression");
        impression.video = Some(RawRecommendationVideo {
            title: Some("Linux desktop".to_string()),
            author_id: None,
            length_seconds: f64::NAN,
            ..raw_video()
        });
        impression.feed_id = Some("feed".to_string());
        let seen = update_recommendation_record(Some(&learned), &impression, 2000.0).unwrap();
        assert_eq!(seen.video.description, "KDE Plasma widgets");
        assert_eq!(seen.video.author_id, "channel");
        assert_eq!(seen.video.keywords, ["Plasma"]);
        assert!(seen.video.is_music);

        // A card without the music mark does not clear it either.
        impression.video.as_mut().unwrap().is_music = Some(false);
        impression.feed_id = Some("other".to_string());
        let seen = update_recommendation_record(Some(&seen), &impression, 3000.0).unwrap();
        assert!(seen.video.is_music);
    }

    #[test]
    fn impressions_count_once_per_feed_and_keep_the_last_twelve() {
        let mut record = None;
        for index in 0..14 {
            let mut impression = event("impression");
            impression.feed_id = Some(format!("feed{index}"));
            record = update_recommendation_record(record.as_ref(), &impression, index as f64);
            assert!(record.is_some());
        }
        let record = record.unwrap();
        assert_eq!(record.impressions.len(), 12);
        assert_eq!(record.impressions[0], 2.0);

        let mut impression = event("impression");
        impression.feed_id = Some("feed13".to_string());
        assert_eq!(
            update_recommendation_record(Some(&record), &impression, 99.0),
            None
        );
        impression.feed_id = None;
        assert_eq!(
            update_recommendation_record(Some(&record), &impression, 99.0),
            None
        );
    }

    #[test]
    fn feedback_and_its_clearing() {
        let record = update_recommendation_record(None, &event("dismiss"), 1000.0).unwrap();
        assert_eq!(record.feedback.as_deref(), Some("dismiss"));
        assert_eq!(record.feedback_at, Some(1000.0));

        let cleared =
            update_recommendation_record(Some(&record), &event("clearFeedback"), 2000.0).unwrap();
        assert_eq!(cleared.feedback, None);
        assert_eq!(cleared.feedback_at, None);
        // Clearing again, or with nothing recorded, changes nothing.
        assert_eq!(
            update_recommendation_record(Some(&cleared), &event("clearFeedback"), 3000.0),
            None
        );
        assert_eq!(
            update_recommendation_record(None, &event("clearFeedback"), 1.0),
            None
        );

        let clicked = update_recommendation_record(None, &event("click"), 500.0).unwrap();
        assert_eq!(clicked.clicked_at, Some(500.0));
    }

    #[test]
    fn playback_sampling_teaches_nothing_on_seeks_or_stalls() {
        let sample = |time: f64, now: f64, playing: bool| PlaybackSample {
            video_id: "linux-video".to_string(),
            time,
            now,
            playing,
        };
        let previous = sample(10.0, 1000.0, true);
        let (_, seconds) =
            sample_recommendation_playback(Some(&previous), sample(12.0, 3000.0, true), 1.0);
        assert_eq!(seconds, 2.0);
        // A seek ahead earns nothing.
        let (_, seconds) =
            sample_recommendation_playback(Some(&previous), sample(60.0, 3000.0, true), 1.0);
        assert_eq!(seconds, 0.0);
        // A suspended timer earns nothing.
        let (_, seconds) =
            sample_recommendation_playback(Some(&previous), sample(16.0, 7000.0, true), 1.0);
        assert_eq!(seconds, 0.0);
        // Paused, or a different video, earns nothing.
        let (_, seconds) =
            sample_recommendation_playback(Some(&previous), sample(12.0, 3000.0, false), 1.0);
        assert_eq!(seconds, 0.0);
        let (_, seconds) = sample_recommendation_playback(None, sample(12.0, 3000.0, true), 1.0);
        assert_eq!(seconds, 0.0);
        // Faster playback earns up to the elapsed time at that rate.
        let (_, seconds) =
            sample_recommendation_playback(Some(&previous), sample(14.0, 3000.0, true), 2.0);
        assert_eq!(seconds, 4.0);
    }
}
