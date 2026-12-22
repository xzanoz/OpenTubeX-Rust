//! Port of `src/renderer/helpers/feedRefreshState.js`: the refresh
//! state that the RSS and platform feeds share between windows.
//! `tests/unit/feed-refresh-state.test.mjs` exercises the whole
//! cross-window dance; the tests below mirror its cases at the
//! decision level this module owns.
//!
//! Caller boundary: the caller (the thin JS side) owns Vue refs,
//! `localStorage`, the `storage` event, `BroadcastChannel`, Web
//! Locks, `AbortController`, `crypto.randomUUID`, and the clock
//! (`performance.timeOrigin + performance.now()`, a time the windows
//! can compare). It feeds messages and held lock names in and
//! performs the returned effects: requesting and releasing locks,
//! posting channel messages, and aborting runs. A refresh that
//! every window shows and can cancel: the refreshing window holds a
//! lock until its refresh ends and names it to the others, which
//! wait for it, so a refresh also ends for them when its window
//! closes or crashes.

use std::collections::{BTreeSet, HashMap};

/// The lock and channel names one feed's refresh state uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedRefreshNames {
    /// Prefix of the lock a refreshing window holds, followed by a
    /// random id.
    pub lock_prefix: String,
    /// The lock checks run under, one window at a time. Not a
    /// refresh lock, as it doesn't start with the prefix.
    pub check_lock_name: String,
    /// Prefix of the shared lock held by the windows that canceled
    /// the refreshes or whose refresh was canceled, followed by
    /// when that happened.
    pub cancel_mark_prefix: String,
    /// Prefix of the lock held by a window whose refresh settled,
    /// until its next one did, followed by its refresh lock's id.
    pub finished_mark_prefix: String,
    /// The broadcast channel between the windows.
    pub channel_name: String,
}

pub fn feed_refresh_names(name: &str) -> FeedRefreshNames {
    FeedRefreshNames {
        lock_prefix: format!("opentubex-{name}-refresh:"),
        check_lock_name: format!("opentubex-{name}-refresh-check"),
        cancel_mark_prefix: format!("opentubex-{name}-refresh-canceled:"),
        finished_mark_prefix: format!("opentubex-{name}-refresh-finished:"),
        channel_name: format!("opentubex-{name}-refresh"),
    }
}

/// A stored timestamp, such as when a feed last refreshed:
/// `Number(localStorage.getItem(key))`, kept only above zero. A
/// missing value reads as 0 and unparseable text as NaN, both of
/// which the source turns into `null`.
pub fn parse_stored_timestamp(stored: Option<&str>) -> Option<f64> {
    let timestamp = js_number(stored?);
    if timestamp > 0.0 {
        Some(timestamp)
    } else {
        None
    }
}

/// JavaScript's `Number(string)` for the spellings a stored
/// timestamp can take: surrounding whitespace, decimal and exponent
/// forms, `Infinity`, and `0x`/`0o`/`0b` integers. Anything else is
/// NaN, as is an empty string's opposite: empty reads as 0.
fn js_number(text: &str) -> f64 {
    let text = text.trim();
    if text.is_empty() {
        return 0.0;
    }
    let unsigned = text.strip_prefix('+').unwrap_or(text);
    for (prefix, radix) in [
        ("0x", 16),
        ("0X", 16),
        ("0o", 8),
        ("0O", 8),
        ("0b", 2),
        ("0B", 2),
    ] {
        if let Some(digits) = unsigned.strip_prefix(prefix) {
            return i64::from_str_radix(digits, radix)
                .map(|value| value as f64)
                .unwrap_or(f64::NAN);
        }
    }
    match text {
        "Infinity" | "+Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        _ => text.parse::<f64>().unwrap_or(f64::NAN),
    }
}

/// What saving a stored timestamp does to the storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredTimestampWrite {
    /// `localStorage.removeItem(key)` for `null`.
    Remove,
    /// `localStorage.setItem(key, String(timestamp))`.
    Set(String),
}

pub fn stored_timestamp_write(timestamp: Option<f64>) -> StoredTimestampWrite {
    match timestamp {
        None => StoredTimestampWrite::Remove,
        Some(timestamp) => StoredTimestampWrite::Set(js_number_string(timestamp)),
    }
}

/// JavaScript's `String(number)` for the magnitudes timestamps take.
fn js_number_string(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// Whether a `storage` event reloads the timestamp: its own key, or
/// `null`, which means the whole storage was cleared.
pub fn storage_event_applies(event_key: Option<&str>, key: &str) -> bool {
    event_key.is_none() || event_key == Some(key)
}

/// The console error when a timestamp can't be saved; the caller
/// appends the error itself.
pub fn save_timestamp_error_message(description: &str) -> String {
    format!("Failed to save {description}")
}

/// What a running refresh loads, by its lock name, or `here:<n>` for
/// this window's refresh without locks.
#[derive(Debug, Clone, PartialEq)]
struct Attempt {
    keys: Vec<String>,
    started_at: f64,
}

/// This window's running refresh.
#[derive(Debug, Clone, PartialEq)]
struct ActiveRun {
    id: String,
    lock_name: Option<String>,
    started_at: f64,
    canceled_at: Option<f64>,
}

/// A message from another window, as the channel delivers it.
/// Windows of earlier versions don't tell when a refresh started or
/// when they canceled; the caller passes `None` there.
#[derive(Debug, Clone, PartialEq)]
pub enum FeedRefreshMessage {
    Started {
        lock_name: String,
    },
    Finished {
        lock_name: String,
    },
    Attempted {
        lock_name: String,
        keys: Vec<String>,
        started_at: Option<f64>,
    },
    /// A window that opened during the refresh asks what it loads.
    Query,
    Cancel {
        at: Option<f64>,
        lock_names: Vec<String>,
    },
}

/// What handling a message asks the caller to do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FeedRefreshEffects {
    /// Refresh locks to start tracking: request each lock, and call
    /// `on_other_refresh_ended` once it is granted.
    pub track_locks: Vec<String>,
    /// The active run was canceled; abort its controller.
    pub abort_active: bool,
    /// An `attempted` message to post back, answering a query.
    pub reply_attempted: Option<(String, Vec<String>, f64)>,
}

/// What ending this window's refresh asks the caller to do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EndRefreshOutcome {
    /// The attempt counted for the waiting checks: it was recorded
    /// and the refresh finished or was canceled.
    pub settled: bool,
    /// Post a `finished` message for this lock, so the other
    /// windows also learn it settled when this one closes before
    /// they find the mark.
    pub post_finished_lock: Option<String>,
    /// Hold this finished mark, then release the refresh lock.
    pub finished_mark_name: Option<String>,
    /// Hold the cancel mark for this time before releasing, as a
    /// canceled refresh releases its own lock there, which ends it
    /// for the other windows.
    pub mark_canceled_at: Option<f64>,
}

/// What canceling asks the caller to do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CancelRefreshOutcome {
    /// When the cancel happened.
    pub at: f64,
    /// Abort this window's running refresh.
    pub abort_active: bool,
    /// Hold the cancel mark, also for the refreshes of other
    /// windows that end before the message reaches them.
    pub hold_cancel_mark: bool,
    /// Post a `cancel` message naming these refresh locks, the ones
    /// this window knew about.
    pub post_cancel_lock_names: Vec<String>,
}

/// What a check that holds the check lock decides from the locks
/// currently held.
#[derive(Debug, Clone, PartialEq)]
pub enum CheckDecision {
    /// A refresh a window started since, which this one may not
    /// know about yet: track these locks and wait again.
    WaitForRunning(Vec<String>),
    /// A cancel after the check's `since` time, whose message may
    /// not have arrived yet: skip the check.
    SkipCanceled,
    /// Run the check, then wait for this window's refresh to hold
    /// its lock before releasing the check lock, so the other
    /// windows wait for it instead of starting another.
    RunCheck,
}

/// Whether a cancel mark needs holding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelMarkDecision {
    /// A check that an older cancel skips skips for the newest one
    /// too, so only that one stays marked; wait for its mark.
    AlreadyMarkedNewer,
    /// Hold the mark, releasing the previous one once held.
    HoldMark,
}

/// One window's cross-window refresh state.
#[derive(Debug, Clone)]
pub struct CrossWindowRefresh {
    names: FeedRefreshNames,
    /// Whether the channel and locks exist; without them refreshes
    /// are local to this window.
    has_channel: bool,
    refreshing_here: bool,
    /// The locks that other windows hold while they refresh.
    other_window_refreshes: BTreeSet<String>,
    /// When this or another window last canceled the refreshes, as
    /// far as this one knows.
    last_cancel: f64,
    /// When the cancel was that this window marked last.
    marked_cancel_at: f64,
    active: Option<ActiveRun>,
    attempted_by_refresh: HashMap<String, Attempt>,
    /// The refreshes of other windows that this one knows were
    /// canceled or that told it they finished, until their lock
    /// tells it that they ended.
    settled_elsewhere: BTreeSet<String>,
    /// What the refreshes that settle while checks wait for them
    /// loaded, one set for each check, with the time after which
    /// they have to start to count, if any. Keyed by a caller id.
    attempted_while_waiting: HashMap<u64, (BTreeSet<String>, Option<f64>)>,
    local_refreshes: u64,
    pending_check: bool,
}

impl CrossWindowRefresh {
    pub fn new(name: &str, has_channel: bool) -> Self {
        Self {
            names: feed_refresh_names(name),
            has_channel,
            refreshing_here: false,
            other_window_refreshes: BTreeSet::new(),
            last_cancel: 0.0,
            marked_cancel_at: 0.0,
            active: None,
            attempted_by_refresh: HashMap::new(),
            settled_elsewhere: BTreeSet::new(),
            attempted_while_waiting: HashMap::new(),
            local_refreshes: 0,
            pending_check: false,
        }
    }

    pub fn names(&self) -> &FeedRefreshNames {
        &self.names
    }

    /// Whether this or another window refreshes.
    pub fn refreshing(&self) -> bool {
        self.refreshing_here || !self.other_window_refreshes.is_empty()
    }

    pub fn last_cancel(&self) -> f64 {
        self.last_cancel
    }

    /// Starts a refresh in this window, which replaces the one it
    /// runs. The caller aborts the replaced run, holds the lock it
    /// named (a fresh `lock_prefix` + random id, when there is a
    /// channel), posts `started` once the lock is held, and keeps
    /// the returned id for `attempt` and `end`. Returns the id and
    /// whether a running refresh was replaced.
    pub fn start(&mut self, now: f64, lock_name: Option<String>) -> (String, bool) {
        let replaced = self.active.is_some();
        let id = match &lock_name {
            Some(lock_name) => lock_name.clone(),
            None => {
                self.local_refreshes += 1;
                format!("here:{}", self.local_refreshes)
            }
        };
        self.active = Some(ActiveRun {
            id: id.clone(),
            lock_name,
            started_at: now,
            canceled_at: None,
        });
        self.refreshing_here = true;
        (id, replaced)
    }

    /// Tells the other windows what the refresh loads. Returns the
    /// `attempted` message to post once the refresh's lock is held
    /// (after the message that names the refresh), if it has one.
    /// Recording replaces what the refresh named before, such as
    /// the channels that a platform sync unfollowed meanwhile.
    pub fn attempt(
        &mut self,
        id: &str,
        keys: Vec<String>,
        started_at: f64,
    ) -> Option<(String, Vec<String>, f64)> {
        self.record_attempt(id, keys.clone(), started_at);
        let lock_name = self
            .active
            .as_ref()
            .filter(|run| run.id == id)
            .and_then(|run| run.lock_name.clone())?;
        Some((lock_name, keys, started_at))
    }

    fn record_attempt(&mut self, refresh: &str, keys: Vec<String>, started_at: f64) {
        self.attempted_by_refresh
            .insert(refresh.to_string(), Attempt { keys, started_at });
    }

    /// Ends this window's refresh. `finished` says it published
    /// what it loaded; only then, or once a window canceled it, its
    /// attempt counts for the waiting checks, which load what a
    /// refresh that failed or whose window closed left.
    pub fn end(&mut self, id: &str, finished: bool) -> EndRefreshOutcome {
        let attempt = self.attempted_by_refresh.remove(id);
        let run = self.active.clone().filter(|run| run.id == id);
        let canceled_at = run.as_ref().and_then(|run| run.canceled_at);
        let settled = attempt.is_some() && (finished || canceled_at.is_some());
        if settled {
            if let Some(attempt) = &attempt {
                self.count_attempt(attempt);
            }
        }
        let lock_name = run.as_ref().and_then(|run| run.lock_name.clone());
        let outcome = EndRefreshOutcome {
            settled,
            post_finished_lock: if settled { lock_name.clone() } else { None },
            finished_mark_name: match (settled, &lock_name) {
                (true, Some(lock_name)) => Some(self.finished_mark_name(lock_name)),
                _ => None,
            },
            mark_canceled_at: match (canceled_at, &lock_name) {
                (Some(at), Some(_)) => Some(at),
                _ => None,
            },
        };
        // A replaced refresh ending does not stop the current one.
        if run.is_some() {
            self.active = None;
            self.refreshing_here = false;
        }
        outcome
    }

    /// Stops the running refreshes of every window.
    pub fn cancel(&mut self, now: f64) -> CancelRefreshOutcome {
        self.last_cancel = self.last_cancel.max(now);
        let abort_active = self.active.is_some();
        if let Some(run) = &mut self.active {
            run.canceled_at = Some(run.canceled_at.unwrap_or(0.0).max(now));
        }
        let lock_names: Vec<String> = self.other_window_refreshes.iter().cloned().collect();
        self.record_settled(&lock_names);
        CancelRefreshOutcome {
            at: now,
            abort_active,
            hold_cancel_mark: self.has_channel,
            post_cancel_lock_names: lock_names,
        }
    }

    /// Whether holding a cancel mark for `at` is needed; see
    /// `CancelMarkDecision`.
    pub fn mark_canceled(&mut self, at: f64) -> CancelMarkDecision {
        if at <= self.marked_cancel_at {
            CancelMarkDecision::AlreadyMarkedNewer
        } else {
            self.marked_cancel_at = at;
            CancelMarkDecision::HoldMark
        }
    }

    pub fn cancel_mark_name(&self, at: f64) -> String {
        format!("{}{}", self.names.cancel_mark_prefix, js_number_string(at))
    }

    pub fn finished_mark_name(&self, lock_name: &str) -> String {
        let id = lock_name
            .strip_prefix(&self.names.lock_prefix)
            .unwrap_or(lock_name);
        format!("{}{}", self.names.finished_mark_prefix, id)
    }

    /// Starts tracking another window's refresh lock. Returns
    /// whether it is new, so the caller requests the lock and calls
    /// `on_other_refresh_ended` once granted, which is once the
    /// refresh ends, also when its window closes or crashes.
    pub fn track_other_window_refresh(&mut self, lock_name: &str) -> bool {
        if self.other_window_refreshes.contains(lock_name)
            || self
                .active
                .as_ref()
                .and_then(|run| run.lock_name.as_deref())
                == Some(lock_name)
        {
            return false;
        }
        self.other_window_refreshes.insert(lock_name.to_string());
        true
    }

    fn record_settled(&mut self, lock_names: &[String]) -> Vec<String> {
        let mut track = Vec::new();
        for lock_name in lock_names {
            if !lock_name.starts_with(&self.names.lock_prefix)
                || self
                    .active
                    .as_ref()
                    .and_then(|run| run.lock_name.as_deref())
                    == Some(lock_name.as_str())
            {
                continue;
            }
            self.settled_elsewhere.insert(lock_name.clone());
            // Forgotten once the refresh ends.
            if self.track_other_window_refresh(lock_name) {
                track.push(lock_name.clone());
            }
        }
        track
    }

    /// Counts what a refresh loaded for the waiting checks, once it
    /// published that or was canceled, but not when its window
    /// closed or failed before.
    fn count_attempt(&mut self, attempt: &Attempt) {
        for (attempted, after) in self.attempted_while_waiting.values_mut() {
            if after.is_none() || attempt.started_at > after.unwrap() {
                attempted.extend(attempt.keys.iter().cloned());
            }
        }
    }

    /// Another window's refresh lock was granted, so it ended.
    /// `finished_mark_held` says its finished mark is among the
    /// held locks. Returns whether its attempt counted for the
    /// waiting checks: it does when the refresh told this window it
    /// settled, when its mark says so, or when it came from a
    /// window of an earlier version, which doesn't tell whether its
    /// refresh settled (its attempt's start is `-Infinity`).
    pub fn on_other_refresh_ended(&mut self, lock_name: &str, finished_mark_held: bool) -> bool {
        let attempt = self.attempted_by_refresh.remove(lock_name);
        let settled = self.settled_elsewhere.remove(lock_name);
        self.other_window_refreshes.remove(lock_name);
        let finished = attempt.is_some()
            && !self.attempted_while_waiting.is_empty()
            && !settled
            && finished_mark_held;
        match attempt {
            Some(attempt) if finished || settled || attempt.started_at == f64::NEG_INFINITY => {
                self.count_attempt(&attempt);
                true
            }
            _ => false,
        }
    }

    /// Handles one channel message. `now` stands in for a cancel
    /// from a window of an earlier version, which doesn't tell when
    /// it canceled.
    pub fn on_message(&mut self, message: FeedRefreshMessage, now: f64) -> FeedRefreshEffects {
        let mut effects = FeedRefreshEffects::default();
        match message {
            FeedRefreshMessage::Started { lock_name } => {
                if lock_name.starts_with(&self.names.lock_prefix)
                    && self.track_other_window_refresh(&lock_name)
                {
                    effects.track_locks.push(lock_name);
                }
            }
            FeedRefreshMessage::Finished { lock_name } => {
                // Not for a refresh that already ended here, which
                // tracking would show again.
                if self.other_window_refreshes.contains(&lock_name) {
                    self.settled_elsewhere.insert(lock_name);
                }
            }
            FeedRefreshMessage::Attempted {
                lock_name,
                keys,
                started_at,
            } => {
                if lock_name.starts_with(&self.names.lock_prefix) {
                    if self.track_other_window_refresh(&lock_name) {
                        effects.track_locks.push(lock_name.clone());
                    }
                    self.record_attempt(&lock_name, keys, started_at.unwrap_or(f64::NEG_INFINITY));
                }
            }
            FeedRefreshMessage::Query => {
                if let Some(run) = &self.active {
                    if let (Some(lock_name), Some(attempt)) =
                        (&run.lock_name, self.attempted_by_refresh.get(&run.id))
                    {
                        effects.reply_attempted =
                            Some((lock_name.clone(), attempt.keys.clone(), run.started_at));
                    }
                }
            }
            FeedRefreshMessage::Cancel { at, lock_names } => {
                let at = at.unwrap_or(now);
                self.last_cancel = self.last_cancel.max(at);
                // Only the refreshes the other window saw, not one
                // that started since.
                if let Some(run) = &mut self.active {
                    if run
                        .lock_name
                        .as_ref()
                        .is_some_and(|lock_name| lock_names.contains(lock_name))
                    {
                        run.canceled_at = Some(run.canceled_at.unwrap_or(0.0).max(at));
                        effects.abort_active = true;
                    }
                }
                effects.track_locks.extend(self.record_settled(&lock_names));
            }
        }
        effects
    }

    /// The refresh locks among the held ones, for a window that
    /// opened during a refresh to track; when any are running it
    /// also posts a `query` for what they load.
    pub fn running_refresh_locks(&self, held_lock_names: &[String]) -> Vec<String> {
        held_lock_names
            .iter()
            .filter(|lock_name| lock_name.starts_with(&self.names.lock_prefix))
            .cloned()
            .collect()
    }

    /// Whether a check waiting for idle may proceed: no window
    /// refreshes, or the check was canceled.
    pub fn when_idle_ready(&self, canceled: bool) -> bool {
        !self.refreshing() || canceled
    }

    /// Whether a window canceled the refreshes after `since`, which
    /// skips a check that started then.
    pub fn canceled_since(&self, since: Option<f64>) -> bool {
        since.is_some_and(|since| self.last_cancel > since)
    }

    /// The decision inside the check lock, from the held lock names.
    /// Without a channel the source checks at once, which the caller
    /// does without asking here.
    pub fn check_decision(
        &mut self,
        held_lock_names: &[String],
        since: Option<f64>,
    ) -> CheckDecision {
        let running = self.running_refresh_locks(held_lock_names);
        if !running.is_empty() {
            for lock_name in &running {
                self.track_other_window_refresh(lock_name);
            }
            return CheckDecision::WaitForRunning(running);
        }
        // A cancel whose message didn't arrive yet.
        let canceled_at: Vec<f64> = held_lock_names
            .iter()
            .filter_map(|lock_name| lock_name.strip_prefix(&self.names.cancel_mark_prefix))
            .map(js_number)
            .collect();
        if since.is_some_and(|since| canceled_at.iter().any(|at| *at > since))
            || self.canceled_since(since)
        {
            return CheckDecision::SkipCanceled;
        }
        CheckDecision::RunCheck
    }

    /// Registers a waiting check's attempted set under a caller id;
    /// `after` limits counting to refreshes that start after it.
    pub fn register_waiting_check(&mut self, id: u64, after: Option<f64>) {
        self.attempted_while_waiting
            .insert(id, (BTreeSet::new(), after));
    }

    /// What the refreshes a waiting check waited for loaded.
    pub fn waiting_attempted(&self, id: u64) -> BTreeSet<String> {
        self.attempted_while_waiting
            .get(&id)
            .map(|(attempted, _)| attempted.clone())
            .unwrap_or_default()
    }

    pub fn unregister_waiting_check(&mut self, id: u64) {
        self.attempted_while_waiting.remove(&id);
    }

    /// `checkWhenIdle` calls made while the check waits share it:
    /// returns whether this call starts the shared check.
    pub fn begin_check_when_idle(&mut self) -> bool {
        if self.pending_check {
            false
        } else {
            self.pending_check = true;
            true
        }
    }

    pub fn finish_check_when_idle(&mut self) {
        self.pending_check = false;
    }

    /// The console error when a check fails; the caller appends the
    /// error itself.
    pub fn check_error_message(&self, name: &str) -> String {
        format!("Failed to check whether the {name} needs a refresh")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lock(id: &str) -> String {
        format!("opentubex-test-feed-refresh:{id}")
    }

    #[test]
    fn names_follow_the_source_scheme() {
        let names = feed_refresh_names("test-feed");
        assert_eq!(names.lock_prefix, "opentubex-test-feed-refresh:");
        assert_eq!(names.check_lock_name, "opentubex-test-feed-refresh-check");
        assert_eq!(
            names.cancel_mark_prefix,
            "opentubex-test-feed-refresh-canceled:"
        );
        assert_eq!(
            names.finished_mark_prefix,
            "opentubex-test-feed-refresh-finished:"
        );
        assert_eq!(names.channel_name, "opentubex-test-feed-refresh");
        // The check lock is not mistaken for a refresh lock.
        assert!(!names.check_lock_name.starts_with(&names.lock_prefix));
    }

    #[test]
    fn stored_timestamps_parse_like_number() {
        assert_eq!(parse_stored_timestamp(Some("1700000000000")), Some(1.7e12));
        assert_eq!(parse_stored_timestamp(Some(" 42.5 ")), Some(42.5));
        assert_eq!(parse_stored_timestamp(Some("0x10")), Some(16.0));
        assert_eq!(parse_stored_timestamp(None), None);
        assert_eq!(parse_stored_timestamp(Some("")), None);
        assert_eq!(parse_stored_timestamp(Some("0")), None);
        assert_eq!(parse_stored_timestamp(Some("-5")), None);
        assert_eq!(parse_stored_timestamp(Some("soon")), None);
        assert_eq!(
            stored_timestamp_write(Some(1.7e12)),
            StoredTimestampWrite::Set("1700000000000".to_string())
        );
        assert_eq!(stored_timestamp_write(None), StoredTimestampWrite::Remove);
        assert!(storage_event_applies(None, "key"));
        assert!(storage_event_applies(Some("key"), "key"));
        assert!(!storage_event_applies(Some("other"), "key"));
        assert_eq!(
            save_timestamp_error_message("the last refresh"),
            "Failed to save the last refresh"
        );
    }

    #[test]
    fn every_window_shows_and_can_cancel_the_refresh_of_another() {
        let mut first = CrossWindowRefresh::new("test-feed", true);
        let mut second = CrossWindowRefresh::new("test-feed", true);
        let (refresh, replaced) = first.start(100.0, Some(lock("a")));
        assert!(!replaced);
        assert!(first.refreshing());
        let effects = second.on_message(
            FeedRefreshMessage::Started {
                lock_name: lock("a"),
            },
            101.0,
        );
        assert_eq!(effects.track_locks, vec![lock("a")]);
        assert!(second.refreshing());

        let cancel = second.cancel(102.0);
        assert_eq!(cancel.post_cancel_lock_names, vec![lock("a")]);
        assert!(cancel.hold_cancel_mark);
        let effects = first.on_message(
            FeedRefreshMessage::Cancel {
                at: Some(cancel.at),
                lock_names: cancel.post_cancel_lock_names.clone(),
            },
            103.0,
        );
        assert!(effects.abort_active);
        assert!(first.refreshing());
        let outcome = first.end(&refresh, false);
        // Canceled, but nothing was attempted, so nothing settled.
        assert!(!outcome.settled);
        assert_eq!(outcome.mark_canceled_at, Some(102.0));
        assert!(!first.refreshing());
        second.on_other_refresh_ended(&lock("a"), false);
        assert!(!second.refreshing());
    }

    #[test]
    fn a_cancel_only_stops_the_refreshes_the_canceling_window_knew() {
        let mut window = CrossWindowRefresh::new("test-feed", true);
        let (later, _) = window.start(200.0, Some(lock("later")));
        let effects = window.on_message(
            FeedRefreshMessage::Cancel {
                at: Some(201.0),
                lock_names: vec![lock("earlier")],
            },
            201.0,
        );
        assert!(!effects.abort_active);
        assert_eq!(window.last_cancel(), 201.0);
        assert_eq!(window.end(&later, true).mark_canceled_at, None);
    }

    #[test]
    fn a_refresh_that_replaces_the_running_one_keeps_it_refreshing() {
        let mut window = CrossWindowRefresh::new("test-feed", false);
        let (replaced, _) = window.start(100.0, None);
        let (refresh, was_replaced) = window.start(101.0, None);
        assert!(was_replaced);
        assert_ne!(replaced, refresh);
        window.end(&replaced, false);
        assert!(window.refreshing());
        window.end(&refresh, false);
        assert!(!window.refreshing());
    }

    #[test]
    fn attempted_counts_once_settled_not_when_the_window_closed() {
        let mut window = CrossWindowRefresh::new("test-feed", true);
        window.register_waiting_check(1, None);
        // Another window's refresh attempts, then ends unfinished
        // and unmarked: its window closed or it failed.
        window.on_message(
            FeedRefreshMessage::Attempted {
                lock_name: lock("a"),
                keys: vec!["followed".to_string(), "failing".to_string()],
                started_at: Some(100.0),
            },
            101.0,
        );
        assert!(!window.on_other_refresh_ended(&lock("a"), false));
        assert!(window.waiting_attempted(1).is_empty());

        // The same, but it told this window it finished first.
        window.on_message(
            FeedRefreshMessage::Attempted {
                lock_name: lock("b"),
                keys: vec!["failing".to_string()],
                started_at: Some(102.0),
            },
            103.0,
        );
        window.on_message(
            FeedRefreshMessage::Finished {
                lock_name: lock("b"),
            },
            104.0,
        );
        assert!(window.on_other_refresh_ended(&lock("b"), false));
        assert_eq!(
            window.waiting_attempted(1),
            BTreeSet::from(["failing".to_string()])
        );
    }

    #[test]
    fn a_finished_mark_counts_an_attempt_learned_late() {
        let mut window = CrossWindowRefresh::new("test-feed", true);
        window.register_waiting_check(1, None);
        window.on_message(
            FeedRefreshMessage::Attempted {
                lock_name: lock("a"),
                keys: vec!["channel".to_string()],
                started_at: Some(100.0),
            },
            101.0,
        );
        assert!(window.on_other_refresh_ended(&lock("a"), true));
        assert_eq!(
            window.waiting_attempted(1),
            BTreeSet::from(["channel".to_string()])
        );
        // A finished message for an untracked refresh is ignored.
        window.on_message(
            FeedRefreshMessage::Finished {
                lock_name: lock("gone"),
            },
            102.0,
        );
        assert!(!window.refreshing());
    }

    #[test]
    fn own_attempt_counts_when_finished_or_canceled() {
        let mut window = CrossWindowRefresh::new("test-feed", true);
        window.register_waiting_check(1, Some(50.0));
        let (refresh, _) = window.start(100.0, Some(lock("a")));
        let post = window.attempt(&refresh, vec!["channel".to_string()], 100.0);
        assert_eq!(post, Some((lock("a"), vec!["channel".to_string()], 100.0)));
        let outcome = window.end(&refresh, true);
        assert!(outcome.settled);
        assert_eq!(outcome.post_finished_lock, Some(lock("a")));
        assert_eq!(
            outcome.finished_mark_name.as_deref(),
            Some("opentubex-test-feed-refresh-finished:a")
        );
        assert_eq!(
            window.waiting_attempted(1),
            BTreeSet::from(["channel".to_string()])
        );

        // A refresh that started before the check's `after` time
        // does not count for what it left.
        let (early, _) = window.start(40.0, Some(lock("b")));
        window.attempt(&early, vec!["old".to_string()], 40.0);
        window.end(&early, true);
        assert!(!window.waiting_attempted(1).contains("old"));
    }

    #[test]
    fn checks_share_wait_and_skip_after_a_cancel() {
        let mut window = CrossWindowRefresh::new("test-feed", true);
        assert!(window.begin_check_when_idle());
        assert!(!window.begin_check_when_idle());
        window.finish_check_when_idle();
        assert!(window.begin_check_when_idle());
        window.finish_check_when_idle();

        assert!(window.when_idle_ready(false));
        window.track_other_window_refresh(&lock("a"));
        assert!(!window.when_idle_ready(false));
        assert!(window.when_idle_ready(true));

        // A running refresh found through its lock makes the check wait.
        let held = vec![lock("b"), window.names().check_lock_name.clone()];
        assert_eq!(
            window.check_decision(&held, None),
            CheckDecision::WaitForRunning(vec![lock("b")])
        );
        // A cancel mark newer than `since` skips the check even
        // before its message arrives.
        let held = vec![window.cancel_mark_name(300.0)];
        assert_eq!(
            window.check_decision(&held, Some(200.0)),
            CheckDecision::SkipCanceled
        );
        assert_eq!(
            window.check_decision(&held, Some(400.0)),
            CheckDecision::RunCheck
        );
        window.cancel(500.0);
        assert!(window.canceled_since(Some(400.0)));
        assert!(!window.canceled_since(Some(500.0)));
        assert!(!window.canceled_since(None));
    }

    #[test]
    fn a_late_cancel_does_not_replace_the_mark_of_a_newer_one() {
        let mut window = CrossWindowRefresh::new("test-feed", true);
        assert_eq!(window.mark_canceled(300.0), CancelMarkDecision::HoldMark);
        assert_eq!(
            window.mark_canceled(200.0),
            CancelMarkDecision::AlreadyMarkedNewer
        );
        assert_eq!(
            window.mark_canceled(300.0),
            CancelMarkDecision::AlreadyMarkedNewer
        );
        assert_eq!(window.mark_canceled(400.0), CancelMarkDecision::HoldMark);
        assert_eq!(
            window.cancel_mark_name(400.0),
            "opentubex-test-feed-refresh-canceled:400"
        );
    }

    #[test]
    fn a_query_is_answered_with_the_running_attempt() {
        let mut window = CrossWindowRefresh::new("test-feed", true);
        let (refresh, _) = window.start(100.0, Some(lock("a")));
        // Nothing attempted yet: no reply.
        assert_eq!(
            window
                .on_message(FeedRefreshMessage::Query, 101.0)
                .reply_attempted,
            None
        );
        window.attempt(&refresh, vec!["channel".to_string()], 100.0);
        assert_eq!(
            window
                .on_message(FeedRefreshMessage::Query, 102.0)
                .reply_attempted,
            Some((lock("a"), vec!["channel".to_string()], 100.0))
        );
    }

    #[test]
    fn earlier_version_windows_count_without_a_start_time() {
        let mut window = CrossWindowRefresh::new("test-feed", true);
        window.register_waiting_check(1, None);
        window.on_message(
            FeedRefreshMessage::Attempted {
                lock_name: lock("a"),
                keys: vec!["channel".to_string()],
                started_at: None,
            },
            100.0,
        );
        assert!(window.on_other_refresh_ended(&lock("a"), false));
        assert_eq!(
            window.waiting_attempted(1),
            BTreeSet::from(["channel".to_string()])
        );
        // Foreign lock names are not tracked.
        let effects = window.on_message(
            FeedRefreshMessage::Started {
                lock_name: "someone-elses-lock".to_string(),
            },
            101.0,
        );
        assert!(effects.track_locks.is_empty());
        assert!(!window.refreshing());
    }
}
