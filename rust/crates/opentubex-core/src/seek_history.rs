//! Port of `src/renderer/helpers/player/seekHistory.js`.
//! Tests mirror the seek-history cases of `tests/unit/seek-history.test.mjs`.
//! The caller owns reactivity (Vue `shallowReactive`) and passes `now` in
//! milliseconds since the epoch; [`SeekHistories`] is the session store.

use crate::external_media_history::get_external_media_history_id;

/// The places a viewer jumped away from in a video, so that a misclicked
/// seek never loses their position. Like an editor's jump list, stepping
/// back and forward walks the entries, and a new jump keeps the newer
/// entries instead of discarding them.
///
/// Shorter jumps adjust the position instead of leaving a place.
pub const SEEK_HISTORY_MIN_JUMP_SECONDS: f64 = 15.0;
/// Positions closer than this are the same place.
const SEEK_HISTORY_SAME_PLACE_SECONDS: f64 = 5.0;
pub const SEEK_HISTORY_MAX_ENTRIES: usize = 50;
const SEEK_HISTORY_MAX_VIDEOS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeekHistoryEntry {
    pub position: f64,
    /// When the viewer last left the position, in milliseconds since the epoch.
    pub left_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeekHistory {
    /// Places jumped away from, oldest first.
    pub entries: Vec<SeekHistoryEntry>,
    /// The entry being revisited, or `entries.len()` while none is.
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SeekHistoryStep {
    pub history: SeekHistory,
    pub target: f64,
}

/// Histories last for the app session, so they survive player reloads and
/// reopening a video, ordered least recently changed first.
#[derive(Debug, Default)]
pub struct SeekHistories {
    histories: Vec<(String, SeekHistory)>,
}

impl SeekHistories {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> SeekHistory {
        self.histories
            .iter()
            .find(|(stored, _)| stored == key)
            .map_or_else(SeekHistory::default, |(_, history)| history.clone())
    }

    pub fn set(&mut self, key: &str, history: SeekHistory) {
        // Reinsert so that the least recently changed video is evicted first.
        self.histories.retain(|(stored, _)| stored != key);
        if history.entries.is_empty() {
            return;
        }
        self.histories.push((key.to_owned(), history));
        if self.histories.len() > SEEK_HISTORY_MAX_VIDEOS {
            self.histories.remove(0);
        }
    }

    /// Forgets the histories of the given keys, leaving the others alone.
    pub fn forget<'a>(&mut self, keys: impl IntoIterator<Item = &'a str>) {
        let keys: Vec<&str> = keys.into_iter().collect();
        self.histories
            .retain(|(stored, _)| !keys.contains(&stored.as_str()));
    }

    pub fn clear(&mut self) {
        self.histories.clear();
    }

    /// Videos that leave the watch history take the places that the viewer
    /// left in them along; clearing it forgets every seek history.
    pub fn apply_watch_history_removal(&mut self, removal: WatchHistoryRemoval<'_>) {
        match removal {
            WatchHistoryRemoval::One(key) => self.forget([key]),
            WatchHistoryRemoval::Many(keys) | WatchHistoryRemoval::SyncDeletions(keys) => {
                self.forget(keys.iter().copied());
            }
            WatchHistoryRemoval::ClearAll => self.clear(),
        }
    }
}

/// The key a video's seek history is stored under: its ID in the watch
/// history, so external media is keyed by its normalized address and a
/// watch-history removal forgets it too.
pub fn seek_history_key(media_key: &str) -> String {
    get_external_media_history_id(media_key).unwrap_or_else(|| media_key.to_owned())
}

/// A way videos leave the watch history, each forgetting seek histories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchHistoryRemoval<'a> {
    One(&'a str),
    Many(&'a [&'a str]),
    SyncDeletions(&'a [&'a str]),
    ClearAll,
}

/// Whether forgetting ends the jump in progress: only the forgotten
/// video's own jump ends, another video's jump carries on. Clearing ends
/// any jump.
pub fn removal_ends_jump(removal: WatchHistoryRemoval<'_>, jump_key: Option<&str>) -> bool {
    match removal {
        WatchHistoryRemoval::ClearAll => jump_key.is_some(),
        WatchHistoryRemoval::One(key) => jump_key == Some(key),
        WatchHistoryRemoval::Many(keys) | WatchHistoryRemoval::SyncDeletions(keys) => {
            jump_key.is_some_and(|jump| keys.contains(&jump))
        }
    }
}

fn append_entry(entries: &[SeekHistoryEntry], entry: SeekHistoryEntry) -> Vec<SeekHistoryEntry> {
    let mut entries: Vec<SeekHistoryEntry> = entries
        .iter()
        .copied()
        .filter(|stored| {
            (stored.position - entry.position).abs() >= SEEK_HISTORY_SAME_PLACE_SECONDS
        })
        .collect();
    entries.push(entry);
    entries.split_off(entries.len().saturating_sub(SEEK_HISTORY_MAX_ENTRIES))
}

/// Records leaving `from` with a new jump. A revisited entry moves to the
/// end, as it is the place being left.
pub fn record_seek_history_jump(history: &SeekHistory, from: f64, now: i64) -> SeekHistory {
    let kept: Vec<SeekHistoryEntry> = history
        .entries
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != history.index)
        .map(|(_, entry)| *entry)
        .collect();
    let entries = append_entry(
        &kept,
        SeekHistoryEntry {
            position: from,
            left_at: now,
        },
    );
    let index = entries.len();
    SeekHistory { entries, index }
}

pub fn step_seek_history_back(
    history: &SeekHistory,
    current: f64,
    now: i64,
) -> Option<SeekHistoryStep> {
    // Remember the place being left so that stepping forward returns to it.
    let left = SeekHistoryEntry {
        position: current,
        left_at: now,
    };
    let entries = if history.index < history.entries.len() {
        let mut entries = history.entries.clone();
        entries[history.index] = left;
        entries
    } else {
        append_entry(&history.entries, left)
    };
    let index = history.index.min(entries.len().saturating_sub(1));
    if index == 0 {
        return None;
    }
    let target = entries[index - 1].position;
    Some(SeekHistoryStep {
        history: SeekHistory {
            entries,
            index: index - 1,
        },
        target,
    })
}

pub fn step_seek_history_forward(
    history: &SeekHistory,
    current: f64,
    now: i64,
) -> Option<SeekHistoryStep> {
    let index = history.index;
    if index + 1 >= history.entries.len() {
        return None;
    }
    let mut entries = history.entries.clone();
    entries[index] = SeekHistoryEntry {
        position: current,
        left_at: now,
    };
    let target = entries[index + 1].position;
    Some(SeekHistoryStep {
        history: SeekHistory {
            entries,
            index: index + 1,
        },
        target,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn positions(history: &SeekHistory) -> Vec<f64> {
        history.entries.iter().map(|entry| entry.position).collect()
    }

    fn summarize(history: &SeekHistory) -> (Vec<f64>, usize) {
        (positions(history), history.index)
    }

    #[test]
    fn returns_to_the_position_before_an_accidental_jump_and_forward_again() {
        let history = record_seek_history_jump(&SeekHistory::default(), 120.0, 0);

        let back = step_seek_history_back(&history, 600.0, 0).unwrap();
        assert_eq!(back.target, 120.0);
        assert_eq!(summarize(&back.history), (vec![120.0, 600.0], 0));
        assert!(step_seek_history_back(&back.history, 125.0, 0).is_none());

        let forward = step_seek_history_forward(&back.history, 130.0, 0).unwrap();
        assert_eq!(forward.target, 600.0);
        assert_eq!(summarize(&forward.history), (vec![130.0, 600.0], 1));
        assert!(step_seek_history_forward(&forward.history, 610.0, 0).is_none());
    }

    #[test]
    fn keeps_newer_entries_when_jumping_elsewhere_after_stepping_back() {
        let mut history = record_seek_history_jump(&SeekHistory::default(), 60.0, 0);
        history = record_seek_history_jump(&history, 300.0, 0);
        history = step_seek_history_back(&history, 900.0, 0).unwrap().history;
        history = step_seek_history_back(&history, 310.0, 0).unwrap().history;
        assert_eq!(summarize(&history), (vec![60.0, 310.0, 900.0], 0));

        // The revisited entry moves to the end with the position it was left at.
        history = record_seek_history_jump(&history, 90.0, 0);
        assert_eq!(summarize(&history), (vec![310.0, 900.0, 90.0], 3));

        let back = step_seek_history_back(&history, 1200.0, 0).unwrap();
        assert_eq!(back.target, 90.0);
        assert_eq!(positions(&back.history), [310.0, 900.0, 90.0, 1200.0]);
    }

    #[test]
    fn treats_nearby_positions_as_the_same_place() {
        let mut history = record_seek_history_jump(&SeekHistory::default(), 100.0, 0);
        history = record_seek_history_jump(&history, 400.0, 0);
        history = record_seek_history_jump(&history, 103.0, 0);
        assert_eq!(summarize(&history), (vec![400.0, 103.0], 2));

        // Stepping back from a recorded place skips over it.
        let back = step_seek_history_back(&history, 105.0, 0).unwrap();
        assert_eq!(back.target, 400.0);
        assert_eq!(summarize(&back.history), (vec![400.0, 105.0], 0));
    }

    #[test]
    fn shares_a_videos_history_between_the_players_showing_it() {
        let mut histories = SeekHistories::new();
        assert_eq!(histories.get("shared-video"), SeekHistory::default());

        let first = record_seek_history_jump(&histories.get("shared-video"), 30.0, 0);
        histories.set("shared-video", first);
        let second = record_seek_history_jump(&histories.get("shared-video"), 300.0, 0);
        histories.set("shared-video", second);
        assert_eq!(positions(&histories.get("shared-video")), [30.0, 300.0]);

        histories.clear();
        assert_eq!(histories.get("shared-video"), SeekHistory::default());
    }

    #[test]
    fn empty_histories_are_dropped_and_old_videos_evicted() {
        let mut histories = SeekHistories::new();
        for index in 0..=SEEK_HISTORY_MAX_VIDEOS {
            let history = record_seek_history_jump(&SeekHistory::default(), index as f64, 0);
            histories.set(&format!("video-{index}"), history);
        }
        assert_eq!(histories.get("video-0"), SeekHistory::default());
        assert_eq!(positions(&histories.get("video-50")), [50.0]);

        histories.set("video-50", SeekHistory::default());
        assert_eq!(histories.get("video-50"), SeekHistory::default());
    }

    fn stocked() -> SeekHistories {
        let mut histories = SeekHistories::new();
        for (key, from) in [("one", 10.0), ("two", 20.0), ("three", 30.0)] {
            let history = record_seek_history_jump(&SeekHistory::default(), from, 0);
            histories.set(key, history);
        }
        histories
    }

    #[test]
    fn forgetting_one_video_leaves_the_others() {
        let mut histories = stocked();
        histories.forget(["one"]);
        assert_eq!(histories.get("one"), SeekHistory::default());
        assert_eq!(positions(&histories.get("two")), [20.0]);
        assert_eq!(positions(&histories.get("three")), [30.0]);

        // Forgetting a key that was never stored changes nothing.
        histories.forget(["missing"]);
        assert_eq!(positions(&histories.get("two")), [20.0]);
    }

    #[test]
    fn watch_history_removals_forget_their_seek_histories() {
        let mut histories = stocked();
        histories.apply_watch_history_removal(WatchHistoryRemoval::One("one"));
        assert_eq!(histories.get("one"), SeekHistory::default());
        assert_eq!(positions(&histories.get("two")), [20.0]);

        histories.apply_watch_history_removal(WatchHistoryRemoval::Many(&["two"]));
        assert_eq!(histories.get("two"), SeekHistory::default());

        histories.apply_watch_history_removal(WatchHistoryRemoval::SyncDeletions(&["three"]));
        assert_eq!(histories.get("three"), SeekHistory::default());

        let mut histories = stocked();
        histories.apply_watch_history_removal(WatchHistoryRemoval::ClearAll);
        for key in ["one", "two", "three"] {
            assert_eq!(histories.get(key), SeekHistory::default());
        }
    }

    #[test]
    fn external_media_is_keyed_by_its_watch_history_id() {
        let key = seek_history_key("HTTPS://Example.COM/watch?v=1");
        assert_eq!(key, "https://example.com/watch?v=1");
        assert_eq!(seek_history_key("dQw4w9WgXcQ"), "dQw4w9WgXcQ");

        let mut histories = SeekHistories::new();
        let history = record_seek_history_jump(&SeekHistory::default(), 42.0, 0);
        histories.set(&key, history);
        // The watch history removes it under the same normalized ID.
        histories.apply_watch_history_removal(WatchHistoryRemoval::One(&key));
        assert_eq!(histories.get(&key), SeekHistory::default());
    }

    #[test]
    fn only_the_forgotten_videos_jump_ends() {
        let jump = Some("two");
        assert!(!removal_ends_jump(WatchHistoryRemoval::One("one"), jump));
        assert!(removal_ends_jump(WatchHistoryRemoval::One("two"), jump));
        assert!(!removal_ends_jump(
            WatchHistoryRemoval::Many(&["one", "three"]),
            jump
        ));
        assert!(removal_ends_jump(
            WatchHistoryRemoval::SyncDeletions(&["two"]),
            jump
        ));
        assert!(removal_ends_jump(WatchHistoryRemoval::ClearAll, jump));
        assert!(!removal_ends_jump(WatchHistoryRemoval::ClearAll, None));
        assert!(!removal_ends_jump(WatchHistoryRemoval::One("one"), None));
    }
}
