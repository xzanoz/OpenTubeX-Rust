//! Mark-as-fully-seen, ported from `canMarkAsFullySeen`, `lacksOwnDuration`,
//! `resolveDuration`, and `markAsWatched` in
//! `src/renderer/components/FtListVideo/FtListVideo.vue`.
//! Tests mirror `tests/unit/video-fully-seen.test.mjs`.
//!
//! Caller boundary: the caller awaits `ensureHistoryEntries` before building
//! the record (so an unread record keeps its details), checks the card still
//! shows the same video, dispatches `updateHistory`, and shows the toast.
//! Extra fields of the stored record ride along untouched in `extra`.

/// A card's own duration: a number, or the empty/`0:00` placeholder RSS
/// items carry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OwnDuration {
    Seconds(f64),
    Missing,
}

impl OwnDuration {
    /// `props.data.lengthSeconds === '' || === '0:00'`.
    pub fn from_card(value: Option<f64>) -> Self {
        match value {
            Some(seconds) => OwnDuration::Seconds(seconds),
            None => OwnDuration::Missing,
        }
    }

    fn lacks_own_duration(self) -> bool {
        matches!(self, OwnDuration::Missing)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistoryEntry {
    pub watch_progress: f64,
    pub is_watched: bool,
    pub time_watched: Option<f64>,
    pub length_seconds: Option<f64>,
    /// Stored fields this module does not interpret, kept as in the JS spread.
    pub extra: Vec<(String, String)>,
}

/// Fully seen requires a watchable video with a finite positive duration.
/// A position within the last 2 seconds already counts as fully watched.
pub fn can_mark_as_fully_seen(
    can_mark_as_watched: bool,
    length_seconds: Option<f64>,
    entry: Option<&HistoryEntry>,
) -> bool {
    let Some(length) = length_seconds.filter(|length| length.is_finite() && *length > 0.0) else {
        return false;
    };
    can_mark_as_watched
        && !entry.is_some_and(|entry| entry.is_watched && entry.watch_progress >= length - 2.0)
}

/// A card without its own duration shows the one its history record saved.
pub fn resolve_duration(own: OwnDuration, entry: Option<&HistoryEntry>) -> Option<f64> {
    if own.lacks_own_duration() {
        if let Some(entry) = entry {
            return entry.length_seconds;
        }
    }
    match own {
        OwnDuration::Seconds(seconds) => Some(seconds),
        OwnDuration::Missing => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WatchedRecord {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub published: f64,
    pub description: String,
    pub view_count: f64,
    pub length_seconds: Option<f64>,
    pub watch_progress: f64,
    pub is_watched: bool,
    pub time_watched: f64,
    pub is_music: bool,
    pub extra: Vec<(String, String)>,
    /// `explicitFields` for the history dispatch.
    pub explicit_watch_progress: bool,
}

pub struct Card<'a> {
    pub video_id: &'a str,
    pub title: &'a str,
    pub channel_name: &'a str,
    pub channel_id: &'a str,
    pub published: f64,
    pub description: &'a str,
    pub view_count: f64,
    pub own_duration: OwnDuration,
    pub is_music: bool,
}

/// Build the `updateHistory` record, or `None` when marking is not allowed.
/// `now` stands in for `Date.now()`.
pub fn mark_as_watched(
    can_mark_as_watched: bool,
    fully_seen: bool,
    card: &Card<'_>,
    entry: Option<&HistoryEntry>,
    now: f64,
) -> Option<WatchedRecord> {
    if !can_mark_as_watched {
        return None;
    }
    let length_seconds = resolve_duration(card.own_duration, entry);
    Some(WatchedRecord {
        video_id: card.video_id.into(),
        title: card.title.into(),
        author: card.channel_name.into(),
        author_id: card.channel_id.into(),
        published: card.published,
        description: card.description.into(),
        view_count: card.view_count,
        length_seconds,
        watch_progress: if fully_seen {
            length_seconds.unwrap_or(0.0)
        } else {
            entry.map_or(0.0, |entry| entry.watch_progress)
        },
        is_watched: true,
        time_watched: entry.and_then(|entry| entry.time_watched).unwrap_or(now),
        is_music: card.is_music,
        extra: entry.map_or_else(Vec::new, |entry| entry.extra.clone()),
        explicit_watch_progress: fully_seen,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_card(own_duration: OwnDuration) -> Card<'static> {
        Card {
            video_id: "video",
            title: "Title",
            channel_name: "Channel",
            channel_id: "channel",
            published: 123.0,
            description: "",
            view_count: 42.0,
            own_duration,
            is_music: false,
        }
    }

    fn entry(watch_progress: f64, is_watched: bool, time_watched: f64) -> HistoryEntry {
        HistoryEntry {
            watch_progress,
            is_watched,
            time_watched: Some(time_watched),
            length_seconds: Some(120.0),
            extra: Vec::new(),
        }
    }

    #[test]
    fn fully_seen_creates_or_completes_history() {
        let card = make_card(OwnDuration::Seconds(120.0));
        for stored in [
            None,
            Some(entry(30.0, false, 123.0)),
            Some(entry(60.0, true, 456.0)),
        ] {
            let record = mark_as_watched(true, true, &card, stored.as_ref(), 999.0).unwrap();
            assert_eq!(record.watch_progress, 120.0);
            assert_eq!(record.length_seconds, Some(120.0));
            assert!(record.is_watched);
            assert!(record.explicit_watch_progress);
            if let Some(stored) = &stored {
                assert_eq!(Some(record.time_watched), stored.time_watched);
            }
        }
    }

    #[test]
    fn ordinary_watched_action_preserves_playback_progress() {
        let card = make_card(OwnDuration::Seconds(120.0));
        assert_eq!(
            mark_as_watched(true, false, &card, None, 0.0)
                .unwrap()
                .watch_progress,
            0.0
        );
        let partial = entry(30.0, false, 123.0);
        assert_eq!(
            mark_as_watched(true, false, &card, Some(&partial), 0.0)
                .unwrap()
                .watch_progress,
            30.0
        );
        assert!(mark_as_watched(false, true, &card, None, 0.0).is_none());

        // An unread record keeps its details.
        let mut stored = entry(30.0, false, 123.0);
        stored.extra = vec![("lastViewedPlaylistId".into(), "playlist".into())];
        let record = mark_as_watched(true, false, &card, Some(&stored), 0.0).unwrap();
        assert_eq!((record.watch_progress, record.time_watched), (30.0, 123.0));
        assert_eq!(record.extra, stored.extra);

        // An RSS card has no duration of its own and keeps the saved one.
        let rss = make_card(OwnDuration::Missing);
        let mut stored = entry(30.0, false, 123.0);
        stored.length_seconds = Some(300.0);
        assert_eq!(
            mark_as_watched(true, false, &rss, Some(&stored), 0.0)
                .unwrap()
                .length_seconds,
            Some(300.0)
        );
    }

    #[test]
    fn fully_seen_requires_a_watchable_video_with_a_finite_positive_duration() {
        for allowed in [true, false] {
            for length in [
                None,
                Some(0.0),
                Some(-1.0),
                Some(f64::INFINITY),
                Some(f64::NAN),
                Some(120.0),
            ] {
                assert_eq!(
                    can_mark_as_fully_seen(allowed, length, None),
                    allowed && length == Some(120.0)
                );
            }
        }
        // A position within the last 2 seconds already counts as fully watched.
        assert!(!can_mark_as_fully_seen(
            true,
            Some(120.0),
            Some(&entry(118.0, true, 0.0))
        ));
        assert!(can_mark_as_fully_seen(
            true,
            Some(120.0),
            Some(&entry(60.0, true, 0.0))
        ));
        assert!(can_mark_as_fully_seen(
            true,
            Some(120.0),
            Some(&entry(120.0, false, 0.0))
        ));
    }
}
