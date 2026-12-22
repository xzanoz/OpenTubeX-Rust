//! Port of the pure state logic in
//! `src/renderer/store/modules/wellbeing.js`: the day's played
//! time per window, limit allowances, bedtime dismissal/skip,
//! playback blocks, and merging another window's day.
//!
//! Caller boundary: Vuex, localStorage JSON, BroadcastChannel,
//! watch-statistics recording, settings getters, the clock, and
//! window IDs stay with the caller, which supplies dates,
//! timestamps, and saved values. The JavaScript unit test is
//! `tests/unit/digital-wellbeing.test.mjs`.

/// A pause longer than this resets the break-reminder session
/// (`BREAK_RESET_GAP_MS` in `helpers/digitalWellbeing.js`).
pub const BREAK_RESET_GAP_MS: i64 = 10 * 60_000;
pub const STORAGE_KEY: &str = "OpenTubeX/digitalWellbeing";
pub const CHANNEL_NAME: &str = "opentubex-digital-wellbeing";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitKind {
    Watch,
    Shorts,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowTime {
    /// Grows with each change, so the newest count wins.
    pub seq: u64,
    pub unrecorded_seconds: f64,
    pub shorts_seconds: f64,
    pub unrecorded_shorts_seconds: f64,
}

impl WindowTime {
    pub fn new(seq: u64, shorts_seconds: f64) -> Self {
        Self {
            seq,
            shorts_seconds,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KindValues<T> {
    pub watch: T,
    pub shorts: T,
}

impl<T: Copy> KindValues<T> {
    pub fn get(&self, kind: LimitKind) -> T {
        match kind {
            LimitKind::Watch => self.watch,
            LimitKind::Shorts => self.shorts,
        }
    }
    pub fn set(&mut self, kind: LimitKind, value: T) {
        match kind {
            LimitKind::Watch => self.watch = value,
            LimitKind::Shorts => self.shorts = value,
        }
    }
}

/// Saved values the caller parsed from storage; `None`/empty when
/// absent or from another day.
#[derive(Clone, Debug, Default)]
pub struct SavedDay {
    pub date: Option<String>,
    /// Pre-0.38 single total, when present.
    pub legacy_shorts_seconds: Option<f64>,
    /// Per-window saved Shorts seconds (finite values only).
    pub windows: Vec<(String, f64)>,
    pub extra_seconds: KindValues<f64>,
    pub ignored: KindValues<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub date: String,
    pub windows: Vec<(String, WindowTime)>,
    pub unrecorded_seconds: f64,
    pub shorts_seconds: f64,
    pub unrecorded_shorts_seconds: f64,
    pub extra_seconds: KindValues<f64>,
    pub ignored: KindValues<bool>,
}

impl Day {
    pub fn new(date: &str) -> Self {
        Self::from_saved(date, &SavedDay::default())
    }

    pub fn from_saved(date: &str, saved: &SavedDay) -> Self {
        let same_day = saved.date.as_deref() == Some(date);
        let windows = if !same_day {
            Vec::new()
        } else if let Some(total) = saved.legacy_shorts_seconds.filter(|v| v.is_finite()) {
            vec![("earlier".to_owned(), WindowTime::new(0, total))]
        } else {
            saved
                .windows
                .iter()
                .filter(|(_, seconds)| seconds.is_finite())
                .map(|(id, seconds)| (id.clone(), WindowTime::new(0, *seconds)))
                .collect()
        };
        let mut day = Self {
            date: date.to_owned(),
            windows,
            unrecorded_seconds: 0.0,
            shorts_seconds: 0.0,
            unrecorded_shorts_seconds: 0.0,
            extra_seconds: if same_day {
                saved.extra_seconds
            } else {
                KindValues::default()
            },
            ignored: if same_day {
                saved.ignored
            } else {
                KindValues::default()
            },
        };
        day.sum_windows();
        day
    }

    fn sum_windows(&mut self) {
        self.unrecorded_seconds = self.windows.iter().map(|(_, t)| t.unrecorded_seconds).sum();
        self.shorts_seconds = self.windows.iter().map(|(_, t)| t.shorts_seconds).sum();
        self.unrecorded_shorts_seconds = self
            .windows
            .iter()
            .map(|(_, t)| t.unrecorded_shorts_seconds)
            .sum();
    }

    fn window_mut(&mut self, id: &str) -> &mut WindowTime {
        if let Some(index) = self.windows.iter().position(|(key, _)| key == id) {
            &mut self.windows[index].1
        } else {
            self.windows.push((id.to_owned(), WindowTime::default()));
            &mut self.windows.last_mut().expect("just pushed").1
        }
    }

    /// Windows as persisted: Shorts seconds minus the unrecorded
    /// part, only when positive, so unrecorded Shorts stay private.
    pub fn persisted_windows(&self) -> Vec<(String, f64)> {
        self.windows
            .iter()
            .map(|(id, time)| {
                (
                    id.clone(),
                    time.shorts_seconds - time.unrecorded_shorts_seconds,
                )
            })
            .filter(|(_, seconds)| *seconds > 0.0)
            .collect()
    }
}

/// The wellbeing state one window keeps.
#[derive(Clone, Debug)]
pub struct Wellbeing {
    pub window_id: String,
    pub reset_at: i64,
    pub day: Day,
    pub bedtime_dismissed_night: Option<String>,
    pub bedtime_skipped_night: Option<String>,
    pub bedtime_snoozed_until: i64,
    pub session_seconds: f64,
    pub last_playback_at: i64,
    pub last_play_at: i64,
    pub pause_request: Option<PauseRequest>,
    pub prompt: Option<Prompt>,
    pub prompt_seconds: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PauseRequest {
    pub id: u64,
    pub shorts_only: bool,
    pub until_end: Option<LimitKind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prompt {
    Watch,
    Shorts,
    Break,
    Bedtime,
}

impl Wellbeing {
    pub fn new(window_id: &str, date: &str, saved: &SavedDay, reset_at: i64) -> Self {
        Self {
            window_id: window_id.to_owned(),
            reset_at,
            day: Day::from_saved(date, saved),
            bedtime_dismissed_night: None,
            bedtime_skipped_night: None,
            bedtime_snoozed_until: 0,
            session_seconds: 0.0,
            last_playback_at: 0,
            last_play_at: 0,
            pause_request: None,
            prompt: None,
            prompt_seconds: None,
        }
    }

    /// Count played time; a long gap first resets the session.
    /// Time flushed after midnight can belong to the previous day
    /// and is then dropped once the day has moved on.
    pub fn add_playback(
        &mut self,
        date: &str,
        seconds: f64,
        is_short: bool,
        recorded: bool,
        now_ms: i64,
    ) {
        if now_ms - self.last_playback_at > BREAK_RESET_GAP_MS {
            self.session_seconds = 0.0;
        }
        self.session_seconds += seconds;
        self.last_playback_at = now_ms;
        if date > self.day.date.as_str() {
            self.day = Day::new(date);
        }
        if date != self.day.date {
            return;
        }
        let window_id = self.window_id.clone();
        let time = self.day.window_mut(&window_id);
        time.seq += 1;
        if !recorded {
            time.unrecorded_seconds += seconds;
        }
        if is_short {
            time.shorts_seconds += seconds;
            if !recorded {
                time.unrecorded_shorts_seconds += seconds;
            }
        }
        self.day.sum_windows();
    }

    fn clear_day_time(&mut self, reset_at: i64) {
        self.reset_at = reset_at;
        self.day.windows.clear();
        self.day.sum_windows();
    }

    /// A watch-statistics clear; only a newer reset applies.
    pub fn clear_time(&mut self, reset_at: i64) {
        if reset_at > self.reset_at {
            self.clear_day_time(reset_at);
        }
        self.session_seconds = 0.0;
    }

    /// Merge another window's day: newer per-window counts win,
    /// allowances only grow, ignores only set. Time from before
    /// this window's clear no longer counts.
    pub fn join_day(
        &mut self,
        date: &str,
        windows: &[(String, WindowTime)],
        extra_seconds: Option<KindValues<f64>>,
        ignored: KindValues<bool>,
        reset_at: i64,
    ) {
        if date > self.day.date.as_str() {
            self.day = Day::new(date);
        }
        if date != self.day.date {
            return;
        }
        if reset_at > self.reset_at {
            self.clear_day_time(reset_at);
        }
        if reset_at == self.reset_at {
            for (id, time) in windows {
                if id == &self.window_id {
                    continue;
                }
                let current = self
                    .day
                    .windows
                    .iter()
                    .find(|(key, _)| key == id)
                    .map(|(_, time)| time.seq);
                if current.is_none_or(|seq| time.seq > seq) {
                    *self.day.window_mut(id) = *time;
                }
            }
        }
        self.day.sum_windows();
        if let Some(extra) = extra_seconds {
            for kind in [LimitKind::Watch, LimitKind::Shorts] {
                let current = self.day.extra_seconds.get(kind);
                self.day
                    .extra_seconds
                    .set(kind, current.max(extra.get(kind)));
                if ignored.get(kind) {
                    self.day.ignored.set(kind, true);
                }
            }
        }
    }

    pub fn extend_limit(&mut self, kind: LimitKind, extra_seconds: f64, ignore: bool) {
        self.day.extra_seconds.set(kind, extra_seconds);
        self.day.ignored.set(kind, ignore);
    }

    /// A shared allowance change: it can only grow within the day.
    pub fn apply_shared_extend(
        &mut self,
        date: &str,
        kind: LimitKind,
        extra_seconds: Option<f64>,
        ignore: bool,
    ) {
        if date != self.day.date {
            return;
        }
        let current = self.day.extra_seconds.get(kind);
        self.day
            .extra_seconds
            .set(kind, current.max(extra_seconds.unwrap_or(0.0)));
        if ignore {
            self.day.ignored.set(kind, true);
        }
    }

    pub fn dismiss_bedtime(&mut self, night: &str) {
        self.bedtime_dismissed_night = Some(night.to_owned());
        self.bedtime_snoozed_until = 0;
    }

    pub fn skip_bedtime(&mut self, night: &str) {
        // A late skip must not replace a later night's dismissal.
        if self
            .bedtime_dismissed_night
            .as_deref()
            .is_none_or(|dismissed| night > dismissed)
        {
            self.dismiss_bedtime(night);
        }
        self.bedtime_skipped_night = Some(night.to_owned());
    }

    /// A shared dismissal/skip from another window; older nights
    /// are ignored, and a showing bedtime prompt closes.
    pub fn apply_shared_bedtime(&mut self, night: &str, skipped: bool) {
        let current = if skipped {
            &self.bedtime_skipped_night
        } else {
            &self.bedtime_dismissed_night
        };
        if current.as_deref().is_some_and(|known| night <= known) {
            return;
        }
        if skipped {
            self.skip_bedtime(night);
            if self.prompt == Some(Prompt::Bedtime)
                && self.bedtime_dismissed_night.as_deref() == Some(night)
            {
                self.prompt = None;
            }
        } else {
            self.dismiss_bedtime(night);
            if self.prompt == Some(Prompt::Bedtime) {
                self.prompt = None;
            }
        }
    }

    pub fn request_pause(&mut self, shorts_only: bool, until_end: Option<LimitKind>) {
        let id = self.pause_request.map_or(0, |request| request.id) + 1;
        self.pause_request = Some(PauseRequest {
            id,
            shorts_only,
            until_end,
        });
    }

    /// Show a prompt unless one is already showing.
    pub fn show_prompt(&mut self, prompt: Option<Prompt>, seconds: Option<f64>) {
        if prompt.is_some() && self.prompt.is_some() {
            return;
        }
        self.prompt = prompt;
        self.prompt_seconds = if prompt.is_some() { seconds } else { None };
    }
}

/// Whether a playback report counts at all: finite, not
/// negative, and zero only to mark a video completed.
pub fn playback_counts(seconds: f64, completed: bool) -> bool {
    seconds.is_finite() && seconds >= 0.0 && (seconds != 0.0 || completed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitStatus {
    Off,
    Ok,
    Warning,
    Reached,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitAction {
    Pause,
    Fit,
    Other,
}

/// The limit that stops playback from starting, if any. With
/// `Fit`, playback that would run past a limit does not start;
/// `seconds` is `None` for playback with no end, like live.
pub fn playback_block(
    action: LimitAction,
    is_short: bool,
    seconds: Option<f64>,
    status: KindValues<LimitStatus>,
    remaining: KindValues<Option<f64>>,
) -> Option<(LimitKind, Option<f64>)> {
    if action == LimitAction::Other {
        return None;
    }
    let kinds: &[LimitKind] = if is_short {
        &[LimitKind::Watch, LimitKind::Shorts]
    } else {
        &[LimitKind::Watch]
    };
    if let Some(kind) = kinds
        .iter()
        .find(|kind| status.get(**kind) == LimitStatus::Reached)
    {
        return Some((*kind, None));
    }
    if action != LimitAction::Fit {
        return None;
    }
    let seconds = seconds?;
    kinds
        .iter()
        .find(|kind| remaining.get(**kind).is_some_and(|left| seconds > left))
        .map(|kind| (*kind, Some(seconds)))
}

/// Whether autoplay stops at bedtime or a reached watch limit.
pub fn stops_autoplay(enabled: bool, bedtime: bool, watch: LimitStatus) -> bool {
    enabled && (bedtime || watch == LimitStatus::Reached)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_day_and_legacy_total() {
        let saved = SavedDay {
            date: Some("2026-12-22".to_owned()),
            legacy_shorts_seconds: Some(120.0),
            extra_seconds: KindValues {
                watch: 60.0,
                shorts: 0.0,
            },
            ignored: KindValues {
                watch: true,
                shorts: false,
            },
            ..SavedDay::default()
        };
        let day = Day::from_saved("2026-12-22", &saved);
        assert_eq!(day.shorts_seconds, 120.0);
        assert_eq!(day.extra_seconds.watch, 60.0);
        assert!(day.ignored.watch);
        // Another day starts clean.
        let next = Day::from_saved("2026-12-23", &saved);
        assert_eq!(next.shorts_seconds, 0.0);
        assert!(!next.ignored.watch);
    }

    #[test]
    fn playback_counts_and_privacy() {
        let mut state = Wellbeing::new("w1", "2026-12-22", &SavedDay::default(), 0);
        state.add_playback("2026-12-22", 30.0, true, false, 1_000_000);
        state.add_playback("2026-12-22", 10.0, false, true, 1_010_000);
        assert_eq!(state.day.shorts_seconds, 30.0);
        assert_eq!(state.day.unrecorded_seconds, 30.0);
        // Unrecorded Shorts are never persisted.
        assert!(state.day.persisted_windows().is_empty());
        assert_eq!(state.session_seconds, 40.0);
        // A long pause resets the session, not the day.
        state.add_playback(
            "2026-12-22",
            5.0,
            false,
            true,
            1_010_000 + BREAK_RESET_GAP_MS + 1,
        );
        assert_eq!(state.session_seconds, 5.0);
        // Yesterday's flush after midnight is dropped.
        state.add_playback("2026-12-23", 5.0, false, true, 2_000_000);
        state.add_playback("2026-12-22", 99.0, true, true, 2_010_000);
        assert_eq!(state.day.date, "2026-12-23");
        assert_eq!(state.day.shorts_seconds, 0.0);
        assert!(playback_counts(0.0, true));
        assert!(!playback_counts(0.0, false));
        assert!(!playback_counts(-1.0, true));
        assert!(!playback_counts(f64::NAN, true));
    }

    #[test]
    fn join_and_clear() {
        let mut state = Wellbeing::new("w1", "2026-12-22", &SavedDay::default(), 100);
        let other = vec![("w2".to_owned(), WindowTime::new(3, 50.0))];
        state.join_day("2026-12-22", &other, None, KindValues::default(), 100);
        assert_eq!(state.day.shorts_seconds, 50.0);
        // An older sequence does not replace the newer count.
        let stale = vec![("w2".to_owned(), WindowTime::new(2, 10.0))];
        state.join_day("2026-12-22", &stale, None, KindValues::default(), 100);
        assert_eq!(state.day.shorts_seconds, 50.0);
        // Time from before a clear is dropped, allowances grow.
        state.join_day(
            "2026-12-22",
            &other,
            Some(KindValues {
                watch: 300.0,
                shorts: 0.0,
            }),
            KindValues {
                watch: true,
                shorts: false,
            },
            50,
        );
        assert_eq!(state.day.shorts_seconds, 50.0);
        assert_eq!(state.day.extra_seconds.watch, 300.0);
        state.clear_time(200);
        assert_eq!(state.day.shorts_seconds, 0.0);
        assert_eq!(state.reset_at, 200);
    }

    #[test]
    fn bedtime_prompt_and_block() {
        let mut state = Wellbeing::new("w1", "2026-12-22", &SavedDay::default(), 0);
        state.bedtime_snoozed_until = 999;
        state.skip_bedtime("2026-12-22");
        assert_eq!(state.bedtime_dismissed_night.as_deref(), Some("2026-12-22"));
        assert_eq!(state.bedtime_snoozed_until, 0);
        state.show_prompt(Some(Prompt::Bedtime), None);
        state.show_prompt(Some(Prompt::Break), None);
        assert_eq!(state.prompt, Some(Prompt::Bedtime));
        state.apply_shared_bedtime("2026-12-23", false);
        assert_eq!(state.prompt, None);
        state.request_pause(true, Some(LimitKind::Shorts));
        assert_eq!(state.pause_request.map(|r| r.id), Some(1));
        let status = KindValues {
            watch: LimitStatus::Ok,
            shorts: LimitStatus::Reached,
        };
        let remaining = KindValues {
            watch: Some(600.0),
            shorts: Some(0.0),
        };
        assert_eq!(
            playback_block(LimitAction::Pause, true, None, status, remaining),
            Some((LimitKind::Shorts, None))
        );
        assert_eq!(
            playback_block(LimitAction::Pause, false, None, status, remaining),
            None
        );
        let ok = KindValues {
            watch: LimitStatus::Ok,
            shorts: LimitStatus::Ok,
        };
        assert_eq!(
            playback_block(LimitAction::Fit, false, Some(601.0), ok, remaining),
            Some((LimitKind::Watch, Some(601.0)))
        );
        assert_eq!(
            playback_block(LimitAction::Fit, false, None, ok, remaining),
            None
        );
        assert!(stops_autoplay(true, true, LimitStatus::Ok));
        assert!(!stops_autoplay(false, true, LimitStatus::Reached));
    }
}
