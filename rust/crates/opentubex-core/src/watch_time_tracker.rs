//! Port of `createWatchTimeTracker` in
//! `src/renderer/helpers/watchTimeTracker.js`. There is no JavaScript
//! unit test for this module; the tests below cover the branches of the
//! source function.
//!
//! The caller owns the clock, the local date key for a timestamp, and
//! persistence: whenever a method returns a [`WatchTimePersist`], the
//! caller records each batch (date, seconds, retry, source) and reports
//! a write that resolved to `false` through
//! [`WatchTimeTracker::record_failed`]. A rejected write restores
//! nothing in the source, so the caller does not report it. Writes still
//! running are the caller's to await on flush, so quitting the app right
//! after an earlier flush does not cut that one off.

/// Ticks further apart than this mean a suspended or heavily delayed
/// timer, not playback.
pub const MAX_TICK_GAP_MS: f64 = 5000.0;
/// New pending time at or above this triggers a write from a tick.
pub const FLUSH_THRESHOLD_MS: f64 = 10000.0;

/// The channel and video that are playing, as the caller reports them.
/// An empty or missing ID or video ID means no known channel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WatchTimeSourceInput<'a> {
    pub id: Option<&'a str>,
    pub name: Option<&'a str>,
    pub video_id: Option<&'a str>,
}

/// The channel and video a batch of watched time belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchTimeSource {
    pub id: String,
    pub name: String,
    pub video_id: String,
    /// The video counts as completed on the batch's day.
    pub completed: bool,
}

/// One pending or unsaved entry: watched time for a day, and for a
/// channel and video when known.
#[derive(Debug, Clone, PartialEq)]
pub struct WatchTimeEntry {
    pub date: String,
    pub milliseconds: f64,
    pub source: Option<WatchTimeSource>,
}

/// One write for the caller to record. `retry` marks seconds that were
/// already counted once and are only written again. Zero seconds only
/// mark the source's video as completed.
#[derive(Debug, Clone, PartialEq)]
pub struct WatchTimeBatch {
    pub entry: WatchTimeEntry,
    pub retry: bool,
}

impl WatchTimeBatch {
    pub fn seconds(&self) -> f64 {
        self.entry.milliseconds / 1000.0
    }
}

/// The writes one persist step started, with the generation they belong
/// to: a failure reported after a clear must not restore cleared time.
#[derive(Debug, Clone, PartialEq)]
pub struct WatchTimePersist {
    pub batches: Vec<WatchTimeBatch>,
    generation: u64,
}

/// Accumulates played time per local day, and per channel and video,
/// for the watch statistics.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WatchTimeTracker {
    last_tick: Option<f64>,
    pending: Vec<WatchTimeEntry>,
    // Time that was counted but failed to save.
    unsaved: Vec<WatchTimeEntry>,
    // Writes that fail after a clear must not restore the cleared time.
    generation: u64,
    // The videos already counted as completed on their day.
    completed: Vec<(String, String, String)>,
}

fn current_source(input: WatchTimeSourceInput) -> Option<WatchTimeSource> {
    match (input.id, input.video_id) {
        (Some(id), Some(video_id)) if !id.is_empty() && !video_id.is_empty() => {
            Some(WatchTimeSource {
                id: id.to_owned(),
                name: input.name.unwrap_or("").to_owned(),
                video_id: video_id.to_owned(),
                completed: false,
            })
        }
        _ => None,
    }
}

fn entry_key(entry: &WatchTimeEntry) -> (&str, Option<&str>, Option<&str>) {
    (
        &entry.date,
        entry.source.as_ref().map(|source| source.id.as_str()),
        entry.source.as_ref().map(|source| source.video_id.as_str()),
    )
}

/// The entry for a date and source in a list, created when missing, in
/// insertion order as in the source's maps. An existing entry keeps the
/// name that loaded last and a completion counted before.
fn entry_for<'a>(
    entries: &'a mut Vec<WatchTimeEntry>,
    date: &str,
    source: Option<WatchTimeSource>,
) -> &'a mut WatchTimeEntry {
    let key = (
        date,
        source.as_ref().map(|source| source.id.as_str()),
        source.as_ref().map(|source| source.video_id.as_str()),
    );
    if let Some(index) = entries.iter().position(|entry| entry_key(entry) == key) {
        let entry = &mut entries[index];
        if let Some(source) = source {
            let name = if !source.name.is_empty() {
                source.name.clone()
            } else {
                entry
                    .source
                    .as_ref()
                    .map(|existing| existing.name.clone())
                    .unwrap_or_default()
            };
            let completed = source.completed
                || entry
                    .source
                    .as_ref()
                    .map(|existing| existing.completed)
                    .unwrap_or(false);
            entry.source = Some(WatchTimeSource {
                name,
                completed,
                ..source
            });
        }
        return entry;
    }
    entries.push(WatchTimeEntry {
        date: date.to_owned(),
        milliseconds: 0.0,
        source,
    });
    entries.last_mut().unwrap()
}

fn sum(entries: &[WatchTimeEntry]) -> f64 {
    entries.iter().map(|entry| entry.milliseconds).sum()
}

impl WatchTimeTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn last_tick(&self) -> Option<f64> {
        self.last_tick
    }

    pub fn pending_milliseconds(&self) -> f64 {
        sum(&self.pending) + sum(&self.unsaved)
    }

    /// Call on every playback time update. `now` is the caller's clock
    /// in milliseconds, `date` its local date key for `now`, and
    /// `is_counting` whether elapsed time currently counts as watched.
    /// Returns the writes to record when new pending time reaches the
    /// flush threshold; the baseline is kept so continuous playback
    /// does not lose the next interval, and only new time triggers a
    /// write, so failed writes retry with the next batch instead of on
    /// every tick.
    pub fn track(
        &mut self,
        is_counting: bool,
        now: f64,
        date: &str,
        source: WatchTimeSourceInput,
    ) -> Option<WatchTimePersist> {
        if !is_counting {
            self.last_tick = None;
            return None;
        }
        if let Some(last_tick) = self.last_tick {
            let elapsed = now - last_tick;
            if elapsed > 0.0 && elapsed <= MAX_TICK_GAP_MS {
                entry_for(&mut self.pending, date, current_source(source)).milliseconds += elapsed;
            }
        }
        self.last_tick = Some(now);
        if sum(&self.pending) >= FLUSH_THRESHOLD_MS {
            Some(self.persist_pending())
        } else {
            None
        }
    }

    /// Counts the playing video as completed today, with the next
    /// write. Later calls on the same day do nothing.
    pub fn mark_completed(&mut self, date: &str, source: WatchTimeSourceInput) {
        let Some(mut source) = current_source(source) else {
            return;
        };
        let key = (date.to_owned(), source.id.clone(), source.video_id.clone());
        if self.completed.contains(&key) {
            return;
        }
        self.completed.push(key);
        source.completed = true;
        entry_for(&mut self.pending, date, Some(source));
    }

    /// Persists pending time and starts a new baseline, e.g. when
    /// playback stops.
    pub fn flush(&mut self) -> WatchTimePersist {
        self.last_tick = None;
        self.persist_pending()
    }

    pub fn clear(&mut self) {
        self.last_tick = None;
        self.pending.clear();
        self.unsaved.clear();
        self.completed.clear();
        self.generation += 1;
    }

    /// A write resolved to `false`: its time is unsaved again and
    /// retries with the next batch, unless a clear happened since the
    /// write started.
    pub fn record_failed(&mut self, persist: &WatchTimePersist, batch: &WatchTimeBatch) {
        if persist.generation != self.generation {
            return;
        }
        entry_for(
            &mut self.unsaved,
            &batch.entry.date,
            batch.entry.source.clone(),
        )
        .milliseconds += batch.entry.milliseconds;
    }

    fn persist_pending(&mut self) -> WatchTimePersist {
        // A completion goes with the failed time of its video, which can
        // be what starts the day: completing a video alone does not.
        let mut index = 0;
        while index < self.pending.len() {
            let entry = &self.pending[index];
            let completed_source = entry
                .source
                .as_ref()
                .filter(|source| source.completed)
                .cloned();
            let mut remove = false;
            if let Some(source) = completed_source {
                let key = entry_key(entry);
                if let Some(failed) = self
                    .unsaved
                    .iter_mut()
                    .find(|failed| entry_key(failed) == key)
                {
                    failed.source = Some(source);
                    remove = entry.milliseconds == 0.0;
                }
            }
            if remove {
                self.pending.remove(index);
            } else {
                index += 1;
            }
        }
        // Retries go first, so the datastore saves them before the new
        // time.
        let batches = self
            .unsaved
            .drain(..)
            .map(|entry| WatchTimeBatch { entry, retry: true })
            .chain(self.pending.drain(..).map(|entry| WatchTimeBatch {
                entry,
                retry: false,
            }))
            .collect();
        WatchTimePersist {
            batches,
            generation: self.generation,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source<'a>(id: &'a str, name: &'a str, video_id: &'a str) -> WatchTimeSourceInput<'a> {
        WatchTimeSourceInput {
            id: Some(id),
            name: Some(name),
            video_id: Some(video_id),
        }
    }

    #[test]
    fn ticks_accumulate_elapsed_time_per_day_and_source() {
        let mut tracker = WatchTimeTracker::new();
        // The first tick only sets the baseline.
        assert!(tracker
            .track(true, 1000.0, "2026-12-22", source("c1", "One", "v1"))
            .is_none());
        assert_eq!(tracker.last_tick(), Some(1000.0));
        assert_eq!(tracker.pending_milliseconds(), 0.0);
        assert!(tracker
            .track(true, 3000.0, "2026-12-22", source("c1", "One", "v1"))
            .is_none());
        assert_eq!(tracker.pending_milliseconds(), 2000.0);
        // A different video is a different entry, an unknown source too.
        tracker.track(true, 4000.0, "2026-12-22", source("c1", "One", "v2"));
        tracker.track(true, 5000.0, "2026-12-22", WatchTimeSourceInput::default());
        let persist = tracker.flush();
        assert_eq!(persist.batches.len(), 3);
        assert_eq!(persist.batches[0].seconds(), 2.0);
        assert_eq!(
            persist.batches[0].entry.source.as_ref().unwrap().video_id,
            "v1"
        );
        assert_eq!(persist.batches[1].seconds(), 1.0);
        assert_eq!(persist.batches[2].entry.source, None);
        assert!(persist.batches.iter().all(|batch| !batch.retry));
        assert_eq!(tracker.last_tick(), None);
        assert_eq!(tracker.pending_milliseconds(), 0.0);
    }

    #[test]
    fn gaps_and_backwards_ticks_count_nothing() {
        let mut tracker = WatchTimeTracker::new();
        tracker.track(true, 0.0, "2026-12-22", source("c1", "One", "v1"));
        // Exactly the maximum gap counts.
        tracker.track(true, 5000.0, "2026-12-22", source("c1", "One", "v1"));
        assert_eq!(tracker.pending_milliseconds(), 5000.0);
        // A suspended timer does not.
        tracker.track(true, 10001.0, "2026-12-22", source("c1", "One", "v1"));
        assert_eq!(tracker.pending_milliseconds(), 5000.0);
        // No elapsed time, and time going backwards, count nothing but
        // still move the baseline.
        tracker.track(true, 10001.0, "2026-12-22", source("c1", "One", "v1"));
        tracker.track(true, 9000.0, "2026-12-22", source("c1", "One", "v1"));
        assert_eq!(tracker.pending_milliseconds(), 5000.0);
        assert_eq!(tracker.last_tick(), Some(9000.0));
    }

    #[test]
    fn not_counting_resets_the_baseline() {
        let mut tracker = WatchTimeTracker::new();
        tracker.track(true, 0.0, "2026-12-22", source("c1", "One", "v1"));
        tracker.track(false, 2000.0, "2026-12-22", source("c1", "One", "v1"));
        assert_eq!(tracker.last_tick(), None);
        tracker.track(true, 3000.0, "2026-12-22", source("c1", "One", "v1"));
        tracker.track(true, 4000.0, "2026-12-22", source("c1", "One", "v1"));
        assert_eq!(tracker.pending_milliseconds(), 1000.0);
    }

    #[test]
    fn reaching_the_threshold_writes_and_keeps_the_baseline() {
        let mut tracker = WatchTimeTracker::new();
        tracker.track(true, 0.0, "2026-12-22", source("c1", "One", "v1"));
        tracker.track(true, 5000.0, "2026-12-22", source("c1", "One", "v1"));
        let persist = tracker
            .track(true, 10000.0, "2026-12-22", source("c1", "One", "v1"))
            .expect("threshold reached");
        assert_eq!(persist.batches.len(), 1);
        assert_eq!(persist.batches[0].seconds(), 10.0);
        assert_eq!(tracker.last_tick(), Some(10000.0));
        tracker.track(true, 11000.0, "2026-12-22", source("c1", "One", "v1"));
        assert_eq!(tracker.pending_milliseconds(), 1000.0);
    }

    #[test]
    fn failed_writes_retry_first_with_the_next_batch() {
        let mut tracker = WatchTimeTracker::new();
        tracker.track(true, 0.0, "2026-12-22", source("c1", "One", "v1"));
        tracker.track(true, 2000.0, "2026-12-22", source("c1", "One", "v1"));
        let persist = tracker.flush();
        tracker.record_failed(&persist, &persist.batches[0]);
        assert_eq!(tracker.pending_milliseconds(), 2000.0);
        // Only new time triggers a write: a tick below the threshold
        // does not retry on its own.
        tracker.track(true, 3000.0, "2026-12-22", source("c2", "Two", "v2"));
        tracker.track(true, 4000.0, "2026-12-22", source("c2", "Two", "v2"));
        let persist = tracker.flush();
        assert_eq!(persist.batches.len(), 2);
        assert!(persist.batches[0].retry);
        assert_eq!(persist.batches[0].seconds(), 2.0);
        assert!(!persist.batches[1].retry);
        assert_eq!(persist.batches[1].seconds(), 1.0);
    }

    #[test]
    fn a_clear_keeps_failed_writes_from_restoring_cleared_time() {
        let mut tracker = WatchTimeTracker::new();
        tracker.track(true, 0.0, "2026-12-22", source("c1", "One", "v1"));
        tracker.track(true, 2000.0, "2026-12-22", source("c1", "One", "v1"));
        let persist = tracker.flush();
        tracker.clear();
        tracker.record_failed(&persist, &persist.batches[0]);
        assert_eq!(tracker.pending_milliseconds(), 0.0);
        assert!(tracker.flush().batches.is_empty());
    }

    #[test]
    fn completion_is_counted_once_a_day_and_rides_the_next_write() {
        let mut tracker = WatchTimeTracker::new();
        tracker.mark_completed("2026-12-22", source("c1", "One", "v1"));
        tracker.mark_completed("2026-12-22", source("c1", "One", "v1"));
        // An unknown source completes nothing.
        tracker.mark_completed("2026-12-22", WatchTimeSourceInput::default());
        let persist = tracker.flush();
        assert_eq!(persist.batches.len(), 1);
        assert_eq!(persist.batches[0].seconds(), 0.0);
        assert!(persist.batches[0].entry.source.as_ref().unwrap().completed);
        // The next day counts again, and a clear forgets the day.
        tracker.mark_completed("2026-12-23", source("c1", "One", "v1"));
        assert_eq!(tracker.flush().batches.len(), 1);
        tracker.clear();
        tracker.mark_completed("2026-12-23", source("c1", "One", "v1"));
        assert_eq!(tracker.flush().batches.len(), 1);
    }

    #[test]
    fn a_completion_goes_with_the_failed_time_of_its_video() {
        let mut tracker = WatchTimeTracker::new();
        tracker.track(true, 0.0, "2026-12-22", source("c1", "One", "v1"));
        tracker.track(true, 2000.0, "2026-12-22", source("c1", "One", "v1"));
        let persist = tracker.flush();
        tracker.record_failed(&persist, &persist.batches[0]);
        tracker.mark_completed("2026-12-22", source("c1", "", "v1"));
        let persist = tracker.flush();
        // The zero-second completion merged into the retry; the failed
        // entry's source is replaced wholesale, as in the source.
        assert_eq!(persist.batches.len(), 1);
        assert!(persist.batches[0].retry);
        assert_eq!(persist.batches[0].seconds(), 2.0);
        let source = persist.batches[0].entry.source.as_ref().unwrap();
        assert!(source.completed);
        assert_eq!(source.name, "");
    }

    #[test]
    fn the_latest_channel_name_wins_and_empty_ids_are_unknown() {
        let mut tracker = WatchTimeTracker::new();
        tracker.track(true, 0.0, "2026-12-22", source("c1", "Old", "v1"));
        tracker.track(true, 1000.0, "2026-12-22", source("c1", "New", "v1"));
        // An empty name keeps the loaded one.
        tracker.track(true, 2000.0, "2026-12-22", source("c1", "", "v1"));
        // An empty ID is no known channel.
        tracker.track(true, 3000.0, "2026-12-22", source("", "New", "v1"));
        let persist = tracker.flush();
        assert_eq!(persist.batches.len(), 2);
        assert_eq!(
            persist.batches[0].entry.source.as_ref().unwrap().name,
            "New"
        );
        assert_eq!(persist.batches[1].entry.source, None);
    }
}
