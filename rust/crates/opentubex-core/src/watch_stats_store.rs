//! Port of the pure state, mutations, and action decisions in
//! `src/renderer/store/modules/watch-stats.js`. Tests mirror
//! `tests/unit/watch-stats-reset.test.mjs` where the decision is
//! pure.
//!
//! Caller boundary: Vuex, the datastore handlers, the sync reset
//! helpers (`createWatchStatsReset`/`savedWatchStatsReset`), the
//! channel-day math (`watch_stats_channels`, supplied as the
//! channel payload `C` and its update), source normalization, the
//! data scope, and the clock stay with the caller. Preserved
//! quirks: the date check is shape-only (`2026-99-99` passes);
//! zero seconds never start a day, they only mark a completion on
//! a day that exists; `resetWatchStats` does not clear the loaded
//! flag while `clearWatchStats` does, and neither clears the
//! synced devices or (for clear) the reset time; a reset's time
//! grows past the previous one even when the clock moved back; and
//! local records are deleted only after the reset marker is
//! confirmed saved, restored if the deletion fails.

use std::collections::BTreeMap;

/// The store state. `C` is one day's channel watch times and `D`
/// one synced device's stats, both caller-owned payloads.
#[derive(Clone, Debug, PartialEq)]
pub struct WatchStatsState<C, D> {
    pub watch_seconds_by_date: BTreeMap<String, f64>,
    pub watch_channels_by_date: BTreeMap<String, C>,
    pub watch_stats_loaded: bool,
    pub synced_watch_stats: Vec<D>,
    pub has_historical_watch_time_estimate: bool,
    pub historical_watch_time_playback_speed: Option<f64>,
    /// When the statistics were last cleared in this window.
    pub watch_stats_reset_at: i64,
}

impl<C, D> Default for WatchStatsState<C, D> {
    fn default() -> Self {
        Self {
            watch_seconds_by_date: BTreeMap::new(),
            watch_channels_by_date: BTreeMap::new(),
            watch_stats_loaded: false,
            synced_watch_stats: Vec::new(),
            has_historical_watch_time_estimate: false,
            historical_watch_time_playback_speed: None,
            watch_stats_reset_at: 0,
        }
    }
}

impl<C, D> WatchStatsState<C, D> {
    pub fn new() -> Self {
        Self::default()
    }

    /// `setWatchStats`: seconds by date from the records (a later
    /// record for a date overwrites an earlier one, as
    /// `Object.fromEntries` does), the caller's channel days, and
    /// the loaded flag.
    pub fn set_watch_stats(
        &mut self,
        records: &[(&str, f64)],
        channels_by_date: BTreeMap<String, C>,
    ) {
        self.watch_seconds_by_date = records
            .iter()
            .map(|(date, seconds)| (date.to_string(), *seconds))
            .collect();
        self.watch_channels_by_date = channels_by_date;
        self.watch_stats_loaded = true;
    }

    /// `setSyncedWatchStats`.
    pub fn set_synced_watch_stats(&mut self, devices: Vec<D>) {
        self.synced_watch_stats = devices;
    }

    /// `addWatchTime`: like the datastore, only completing a video
    /// (zero seconds) does not start a day. The channel day is
    /// updated through `update_channel` only when a source is
    /// present and the date exists after the seconds step.
    /// Returns whether the channel day was updated.
    pub fn add_watch_time(
        &mut self,
        date: &str,
        seconds: f64,
        has_source: bool,
        update_channel: impl FnOnce(Option<C>) -> C,
    ) -> bool {
        if seconds > 0.0 || self.watch_seconds_by_date.contains_key(date) {
            *self
                .watch_seconds_by_date
                .entry(date.to_string())
                .or_insert(0.0) += seconds;
        }
        if has_source && self.watch_seconds_by_date.contains_key(date) {
            let previous = self.watch_channels_by_date.remove(date);
            self.watch_channels_by_date
                .insert(date.to_string(), update_channel(previous));
            true
        } else {
            false
        }
    }

    /// `clearWatchStats` (the mutation): until the statistics of
    /// the profile switched to load. The reset time and the synced
    /// devices survive.
    pub fn clear_watch_stats(&mut self) {
        self.watch_seconds_by_date.clear();
        self.watch_channels_by_date.clear();
        self.watch_stats_loaded = false;
        self.has_historical_watch_time_estimate = false;
        self.historical_watch_time_playback_speed = None;
    }

    /// `resetWatchStats`: like clear, but records when it happened
    /// and, unlike clear, leaves the loaded flag as it was.
    pub fn reset_watch_stats(&mut self, reset_at: i64) {
        self.watch_seconds_by_date.clear();
        self.watch_channels_by_date.clear();
        self.has_historical_watch_time_estimate = false;
        self.historical_watch_time_playback_speed = None;
        self.watch_stats_reset_at = reset_at;
    }
}

/// Whether `recordWatchTime` accepts the payload before touching
/// the datastore: a `YYYY-MM-DD`-shaped date (shape only), finite
/// non-negative seconds, and zero seconds only to mark a source's
/// video completed. `source_completed` is the normalized source's
/// flag, `None` without a source.
pub fn record_watch_time_accepted(
    date: &str,
    seconds: f64,
    source_completed: Option<bool>,
) -> bool {
    let bytes = date.as_bytes();
    let date_shaped = bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| {
            if index == 4 || index == 7 {
                *byte == b'-'
            } else {
                byte.is_ascii_digit()
            }
        });
    date_shaped
        && seconds.is_finite()
        && seconds >= 0.0
        && (seconds != 0.0 || source_completed == Some(true))
}

/// How `grabWatchStats` ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrabWatchStatsOutcome {
    /// Records committed (the JS resolves `undefined`).
    Loaded,
    /// A switch to another profile's data started meanwhile:
    /// nothing is committed (also resolves `undefined`).
    ScopeChanged,
    /// The datastore failed: resolves `false`.
    Failed,
}

pub fn grab_watch_stats_outcome(
    datastore_ok: bool,
    scope_at_start: Option<&str>,
    scope_after_load: Option<&str>,
) -> GrabWatchStatsOutcome {
    if !datastore_ok {
        GrabWatchStatsOutcome::Failed
    } else if scope_at_start != scope_after_load {
        GrabWatchStatsOutcome::ScopeChanged
    } else {
        GrabWatchStatsOutcome::Loaded
    }
}

/// The reset time for a clear: windows order clears by it, so it
/// grows past the previous reset even when the clock moved back.
/// No previous reset counts as time 0.
pub fn watch_stats_reset_at(now_ms: i64, previous_reset_at: Option<i64>) -> i64 {
    now_ms.max(previous_reset_at.unwrap_or(0) + 1)
}

/// The next step of `clearWatchStats` after the marker save and
/// the local deletion, in the source's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearWatchStatsStep {
    /// The saved marker is not this reset (the save failed or a
    /// newer write superseded it): delete nothing, resolve `false`,
    /// local history stays.
    AbortKeepLocal,
    /// Marker confirmed: delete the local records.
    DeleteLocal,
    /// Deletion failed: restore the previous marker (only while
    /// this reset is still the saved one), then resolve `false`.
    RestorePreviousMarker,
    /// Deleted: commit `resetWatchStats`, resolve `true`.
    CommitReset,
}

/// After dispatching the marker save: proceed only when the saved
/// reset's ID is this reset's ID.
pub fn clear_after_marker_save(
    saved_reset_id: Option<&str>,
    reset_id: &str,
) -> ClearWatchStatsStep {
    if saved_reset_id == Some(reset_id) {
        ClearWatchStatsStep::DeleteLocal
    } else {
        ClearWatchStatsStep::AbortKeepLocal
    }
}

/// After the local deletion attempt.
pub fn clear_after_delete(delete_ok: bool) -> ClearWatchStatsStep {
    if delete_ok {
        ClearWatchStatsStep::CommitReset
    } else {
        ClearWatchStatsStep::RestorePreviousMarker
    }
}

/// `recordWatchTime` / `adjustHistoricalWatchTime` resolution:
/// commit and resolve `true` only when the datastore write saved.
pub fn datastore_write_result(write_ok: bool) -> bool {
    write_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    type State = WatchStatsState<Vec<String>, String>;

    #[test]
    fn set_watch_stats_overwrites_duplicate_dates_and_loads() {
        let mut state = State::new();
        assert!(!state.watch_stats_loaded);
        state.set_watch_stats(
            &[
                ("2026-10-20", 10.0),
                ("2026-10-21", 5.0),
                ("2026-10-20", 12.0),
            ],
            BTreeMap::new(),
        );
        assert_eq!(state.watch_seconds_by_date["2026-10-20"], 12.0);
        assert_eq!(state.watch_seconds_by_date.len(), 2);
        assert!(state.watch_stats_loaded);
    }

    #[test]
    fn zero_seconds_do_not_start_a_day() {
        let mut state = State::new();
        // Completing a video on a new date creates nothing.
        assert!(!state.add_watch_time("2026-10-20", 0.0, true, |_| vec!["chan".into()]));
        assert!(state.watch_seconds_by_date.is_empty());
        assert!(state.watch_channels_by_date.is_empty());
        // Positive seconds start the day and its channel entry.
        assert!(state.add_watch_time("2026-10-20", 30.0, true, |previous| {
            assert!(previous.is_none());
            vec!["chan".into()]
        }));
        assert_eq!(state.watch_seconds_by_date["2026-10-20"], 30.0);
        // Zero seconds on the existing day only mark the channel.
        assert!(state.add_watch_time("2026-10-20", 0.0, true, |previous| {
            let mut channels = previous.unwrap();
            channels.push("done".into());
            channels
        }));
        assert_eq!(state.watch_seconds_by_date["2026-10-20"], 30.0);
        assert_eq!(state.watch_channels_by_date["2026-10-20"].len(), 2);
        // Without a source the channel day is untouched.
        assert!(!state.add_watch_time("2026-10-20", 5.0, false, |_| unreachable!()));
        assert_eq!(state.watch_seconds_by_date["2026-10-20"], 35.0);
    }

    #[test]
    fn clear_and_reset_differ_in_loaded_and_reset_time() {
        let mut state = State::new();
        state.set_watch_stats(&[("2026-10-20", 10.0)], BTreeMap::new());
        state.set_synced_watch_stats(vec!["pixel".to_string()]);
        state.has_historical_watch_time_estimate = true;
        state.historical_watch_time_playback_speed = Some(1.5);
        state.reset_watch_stats(100);
        assert!(state.watch_seconds_by_date.is_empty());
        assert!(state.watch_stats_loaded, "reset keeps the loaded flag");
        assert_eq!(state.watch_stats_reset_at, 100);
        assert_eq!(state.synced_watch_stats.len(), 1);
        assert!(!state.has_historical_watch_time_estimate);
        assert_eq!(state.historical_watch_time_playback_speed, None);

        state.clear_watch_stats();
        assert!(!state.watch_stats_loaded);
        assert_eq!(
            state.watch_stats_reset_at, 100,
            "clear keeps the reset time"
        );
        assert_eq!(state.synced_watch_stats.len(), 1);
    }

    #[test]
    fn record_validation_is_shape_only() {
        assert!(record_watch_time_accepted("2026-10-20", 3.0, None));
        assert!(record_watch_time_accepted("2026-99-99", 3.0, None));
        assert!(!record_watch_time_accepted("2026-1-20", 3.0, None));
        assert!(!record_watch_time_accepted("2026/10/20", 3.0, None));
        assert!(!record_watch_time_accepted("2026-10-20", -1.0, None));
        assert!(!record_watch_time_accepted("2026-10-20", f64::NAN, None));
        assert!(!record_watch_time_accepted(
            "2026-10-20",
            f64::INFINITY,
            None
        ));
        // Zero seconds need a completed source.
        assert!(!record_watch_time_accepted("2026-10-20", 0.0, None));
        assert!(!record_watch_time_accepted("2026-10-20", 0.0, Some(false)));
        assert!(record_watch_time_accepted("2026-10-20", 0.0, Some(true)));
    }

    #[test]
    fn grab_aborts_when_the_scope_changed() {
        assert_eq!(
            grab_watch_stats_outcome(true, None, None),
            GrabWatchStatsOutcome::Loaded
        );
        assert_eq!(
            grab_watch_stats_outcome(true, Some("kids"), Some("kids")),
            GrabWatchStatsOutcome::Loaded
        );
        assert_eq!(
            grab_watch_stats_outcome(true, None, Some("kids")),
            GrabWatchStatsOutcome::ScopeChanged
        );
        assert_eq!(
            grab_watch_stats_outcome(false, None, None),
            GrabWatchStatsOutcome::Failed
        );
    }

    #[test]
    fn reset_time_orders_after_the_previous() {
        assert_eq!(watch_stats_reset_at(90, Some(100)), 101);
        assert_eq!(watch_stats_reset_at(200, Some(100)), 200);
        assert_eq!(watch_stats_reset_at(200, None), 200);
        assert_eq!(watch_stats_reset_at(0, None), 1);
    }

    #[test]
    fn clear_flow_saves_marker_before_deleting() {
        // Failed or superseded marker save: keep local records.
        assert_eq!(
            clear_after_marker_save(Some("previous"), "next"),
            ClearWatchStatsStep::AbortKeepLocal
        );
        assert_eq!(
            clear_after_marker_save(None, "next"),
            ClearWatchStatsStep::AbortKeepLocal
        );
        assert_eq!(
            clear_after_marker_save(Some("next"), "next"),
            ClearWatchStatsStep::DeleteLocal
        );
        assert_eq!(clear_after_delete(true), ClearWatchStatsStep::CommitReset);
        assert_eq!(
            clear_after_delete(false),
            ClearWatchStatsStep::RestorePreviousMarker
        );
        assert!(datastore_write_result(true));
        assert!(!datastore_write_result(false));
    }
}
