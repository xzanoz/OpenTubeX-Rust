//! Port of the pure logic in
//! `src/renderer/helpers/androidNotificationSuppressions.js`: which watched
//! videos Android must not announce, and the queue that serializes the
//! suppression updates behind syncs and history changes.
//!
//! Caller boundary: the datastore reads (`findRecentlyWatchedInEveryScope`),
//! the store (history cache, profile list, the watch itself, background
//! sync dispatch), Capacitor notification history, and the Android
//! suppression bridge all stay with the caller. It supplies the other
//! scopes' entries and the shown scope's history (empty when the scope
//! changed meanwhile, as the source does), executes each queued update, and
//! logs failures the queue reports. Timestamps are epoch milliseconds; the
//! source's `!(timeWatched >= since)` break also stops on `NaN`, which an
//! `i64` cannot represent, so callers drop non-finite times beforehand.
//!
//! No JS unit test covers this module, so the tests below follow the source
//! branches directly.

/// Android announces uploads up to a week old, so older watches cannot
/// match one: eight days, in milliseconds.
pub const WATCHED_WINDOW_MS: i64 = 8 * 24 * 60 * 60 * 1000;
pub const WATCHED_LIMIT: usize = 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchedEntry {
    pub video_id: String,
    pub time_watched: i64,
}

/// The store history's recent entries, newest first: the walk stops at the
/// first entry older than `since` (the history is sorted, so nothing after
/// it can match) or at the limit.
pub fn recently_watched_store_entries(history: &[WatchedEntry], since: i64) -> Vec<WatchedEntry> {
    let mut entries = Vec::new();
    for entry in history {
        if entries.len() == WATCHED_LIMIT || entry.time_watched < since {
            break;
        }
        entries.push(entry.clone());
    }
    entries
}

/// The videos watched recently in any profile, newest first: the other
/// scopes' entries merged with the shown scope's, sorted by watch time
/// descending (stable, as the JS sort is), deduplicated by video keeping
/// the newest occurrence, and capped at the limit.
pub fn recently_watched_ids(
    others: Vec<WatchedEntry>,
    shown_history: &[WatchedEntry],
    since: i64,
) -> Vec<String> {
    let mut entries = others;
    entries.extend(recently_watched_store_entries(shown_history, since));
    entries.sort_by(|a, b| b.time_watched.cmp(&a.time_watched));
    let mut ids: Vec<String> = Vec::new();
    for entry in entries {
        if ids.len() == WATCHED_LIMIT {
            break;
        }
        if !ids.contains(&entry.video_id) {
            ids.push(entry.video_id);
        }
    }
    ids
}

/// The store-watch key: separate profiles' IDs followed by the recent
/// history's video IDs, newline-joined, so the suppression reruns when a
/// video joins or leaves the recent history or separate profiles come or
/// go. `now` is the caller's clock; the window is [`WATCHED_WINDOW_MS`].
pub fn watch_key(separate_profile_ids: &[String], history: &[WatchedEntry], now: i64) -> String {
    let mut parts: Vec<&str> = separate_profile_ids.iter().map(String::as_str).collect();
    let recent = recently_watched_store_entries(history, now - WATCHED_WINDOW_MS);
    parts.extend(recent.iter().map(|entry| entry.video_id.as_str()));
    parts.join("\n")
}

/// What starting the suppressions asks the caller to do, in source order.
/// Off Android the source returns a no-op stop function and does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartPlan {
    NotAndroid,
    Start {
        /// Suppress the notifications the user already dismissed.
        suppress_dismissed: bool,
        /// Close deferred reminders.
        close_deferred_reminders: bool,
        /// Register the sync hook and watch the history, immediately.
        watch_history: bool,
    },
}

pub fn start_plan(is_android: bool) -> StartPlan {
    if is_android {
        StartPlan::Start {
            suppress_dismissed: true,
            close_deferred_reminders: true,
            watch_history: true,
        }
    } else {
        StartPlan::NotAndroid
    }
}

/// The serialized update queue (`update = update.then(...).catch(...)`):
/// every trigger queues one more suppression run behind the previous ones,
/// so Android always ends up with the newest watched videos, and a failed
/// run is logged without breaking the chain. The sync hook queues its run
/// in a `finally`, so it happens whether the sync ran, skipped, or failed.
#[derive(Clone, Debug, Default)]
pub struct UpdateQueue {
    running: bool,
    queued: usize,
}

impl UpdateQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue one update; returns `true` when the caller should start it
    /// now, `false` when it waits behind the running one.
    pub fn enqueue(&mut self) -> bool {
        if self.running {
            self.queued += 1;
            false
        } else {
            self.running = true;
            true
        }
    }

    /// The running update finished. `log_error` mirrors the source's
    /// `console.error` on failure; `start_next` tells the caller to run
    /// the next queued update immediately.
    pub fn complete(&mut self, success: bool) -> Completion {
        let start_next = if self.queued > 0 {
            self.queued -= 1;
            true
        } else {
            self.running = false;
            false
        };
        Completion {
            log_error: !success,
            start_next,
        }
    }

    pub fn is_idle(&self) -> bool {
        !self.running && self.queued == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Completion {
    pub log_error: bool,
    pub start_next: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, time: i64) -> WatchedEntry {
        WatchedEntry {
            video_id: id.to_string(),
            time_watched: time,
        }
    }

    #[test]
    fn store_entries_stop_at_the_window_edge() {
        let history = vec![entry("a", 300), entry("b", 200), entry("c", 100)];
        assert_eq!(
            recently_watched_store_entries(&history, 200),
            vec![entry("a", 300), entry("b", 200)],
            "the boundary itself still counts"
        );
        assert!(recently_watched_store_entries(&history, 301).is_empty());
    }

    #[test]
    fn store_entries_stop_at_the_limit() {
        let history: Vec<_> = (0..WATCHED_LIMIT + 5)
            .map(|i| entry(&format!("v{i}"), 10_000 - i as i64))
            .collect();
        assert_eq!(
            recently_watched_store_entries(&history, 0).len(),
            WATCHED_LIMIT
        );
    }

    #[test]
    fn merged_ids_are_newest_first_deduplicated_and_capped() {
        let others = vec![entry("shared", 500), entry("other", 400)];
        let shown = vec![entry("shown", 600), entry("shared", 300), entry("old", 50)];
        assert_eq!(
            recently_watched_ids(others, &shown, 100),
            vec!["shown", "shared", "other"],
            "the newest occurrence of a duplicate wins its place"
        );
        let many: Vec<_> = (0..WATCHED_LIMIT + 1)
            .map(|i| entry(&format!("v{i}"), i as i64))
            .collect();
        let ids = recently_watched_ids(many, &[], 0);
        assert_eq!(ids.len(), WATCHED_LIMIT);
        assert_eq!(ids[0], format!("v{WATCHED_LIMIT}"));
    }

    #[test]
    fn watch_key_tracks_profiles_and_recent_history() {
        let now = WATCHED_WINDOW_MS + 1_000;
        let history = vec![entry("new", now), entry("edge", 1_000), entry("old", 999)];
        assert_eq!(
            watch_key(&["p1".into(), "p2".into()], &history, now),
            "p1\np2\nnew\nedge"
        );
        assert_eq!(watch_key(&[], &[], now), "");
    }

    #[test]
    fn start_plan_only_acts_on_android() {
        assert_eq!(start_plan(false), StartPlan::NotAndroid);
        assert!(matches!(start_plan(true), StartPlan::Start { .. }));
    }

    #[test]
    fn queue_serializes_and_survives_failures() {
        let mut queue = UpdateQueue::new();
        assert!(queue.enqueue(), "first update starts now");
        assert!(!queue.enqueue(), "second waits");
        assert!(!queue.enqueue(), "third waits too");
        assert_eq!(
            queue.complete(false),
            Completion {
                log_error: true,
                start_next: true
            },
            "a failure is logged and the chain continues"
        );
        assert_eq!(
            queue.complete(true),
            Completion {
                log_error: false,
                start_next: true
            }
        );
        assert_eq!(
            queue.complete(true),
            Completion {
                log_error: false,
                start_next: false
            }
        );
        assert!(queue.is_idle());
        assert!(queue.enqueue(), "an idle queue starts immediately again");
    }
}
