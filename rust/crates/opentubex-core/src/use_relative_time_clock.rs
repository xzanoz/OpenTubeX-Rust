//! Port of `src/renderer/composables/useRelativeTimeClock.js`.
//!
//! Caller boundary: Vue refs, inject, lifecycle hooks, the interval
//! timer, `Date.now`, `isAppHidden`, and the visibility listener stay
//! with the caller. This module owns the shared-clock bookkeeping:
//! one clock per tab (plus the default for pages outside a tab),
//! subscriber counts, which clocks are active, and when the single
//! ticker runs. Clock IDs are caller-chosen; [`DEFAULT_CLOCK`] is the
//! outside-a-tab clock and each tab's presented ref maps to its own
//! ID, reused for every consumer in that tab.

use std::collections::BTreeMap;

/// Tick interval of the relative-time clock, in milliseconds.
pub const RELATIVE_TIME_CLOCK_INTERVAL_MS: u32 = 30_000;
/// Tick interval of the seconds clock, in milliseconds.
pub const SECONDS_CLOCK_INTERVAL_MS: u32 = 1_000;
/// ID of the clock for pages outside a tab, which are always shown.
pub const DEFAULT_CLOCK: u64 = 0;

/// Something the caller must do after a state change, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockEvent {
    /// Start watching this clock's presented flag (the detached scope
    /// of its first subscriber); report changes through
    /// [`SharedClock::presented_changed`].
    WatchPresented(u64),
    /// Stop that watch: the clock lost its last subscriber.
    UnwatchPresented(u64),
    /// Add the document visibility listener: the first clock became
    /// active. Report changes through
    /// [`SharedClock::visibility_changed`].
    AddVisibilityListener,
    /// Remove it: no clock is active any more.
    RemoveVisibilityListener,
    /// Set this clock's time to now without waiting for a tick: a
    /// background tab shown again, or every active clock catching up
    /// when the ticker (re)starts or the app is shown.
    CatchUp(u64),
    /// Start the interval ticker with this period.
    StartTicker(u32),
    /// Clear the interval ticker.
    StopTicker,
}

#[derive(Debug, Default)]
struct Clock {
    now_ms: i64,
    /// `None` for the default clock; otherwise whether the tab is
    /// presented (foreground).
    presented: Option<bool>,
    subscribers: usize,
    active: bool,
}

/// One shared clock family (one interval): the source creates two,
/// for relative times and for seconds.
#[derive(Debug)]
pub struct SharedClock {
    interval_ms: u32,
    clocks: BTreeMap<u64, Clock>,
    active_count: usize,
    ticker_running: bool,
}

impl SharedClock {
    /// A family ticking every `interval_ms`, with the default clock
    /// created at `now_ms` as the source creates it eagerly.
    pub fn new(interval_ms: u32, now_ms: i64) -> Self {
        let mut clocks = BTreeMap::new();
        clocks.insert(
            DEFAULT_CLOCK,
            Clock {
                now_ms,
                ..Clock::default()
            },
        );
        Self {
            interval_ms,
            clocks,
            active_count: 0,
            ticker_running: false,
        }
    }

    /// The relative-time family (30 s ticks).
    pub fn relative_time(now_ms: i64) -> Self {
        Self::new(RELATIVE_TIME_CLOCK_INTERVAL_MS, now_ms)
    }

    /// The seconds family (1 s ticks).
    pub fn seconds(now_ms: i64) -> Self {
        Self::new(SECONDS_CLOCK_INTERVAL_MS, now_ms)
    }

    /// Create a tab's clock on first use, at `now_ms`; later calls
    /// keep the existing clock and only refresh its presented flag
    /// through [`SharedClock::presented_changed`].
    pub fn ensure_clock(&mut self, id: u64, presented: bool, now_ms: i64) {
        self.clocks.entry(id).or_insert_with(|| Clock {
            now_ms,
            presented: Some(presented),
            ..Clock::default()
        });
    }

    pub fn now_ms(&self, id: u64) -> Option<i64> {
        self.clocks.get(&id).map(|clock| clock.now_ms)
    }

    pub fn is_ticker_running(&self) -> bool {
        self.ticker_running
    }

    /// A consumer mounted or was reactivated. `consumer_active` is
    /// the consumer's own flag, so repeated activation counts once.
    pub fn activate(
        &mut self,
        id: u64,
        consumer_active: &mut bool,
        app_hidden: bool,
        now_ms: i64,
    ) -> Vec<ClockEvent> {
        if *consumer_active {
            return Vec::new();
        }
        *consumer_active = true;
        let mut events = Vec::new();
        let clock = self.clocks.entry(id).or_default();
        clock.subscribers += 1;
        if clock.subscribers == 1 && clock.presented.is_some() {
            events.push(ClockEvent::WatchPresented(id));
        }
        self.update_clock(id, app_hidden, now_ms, &mut events);
        events
    }

    /// A consumer was deactivated or unmounted.
    pub fn deactivate(
        &mut self,
        id: u64,
        consumer_active: &mut bool,
        app_hidden: bool,
        now_ms: i64,
    ) -> Vec<ClockEvent> {
        if !*consumer_active {
            return Vec::new();
        }
        *consumer_active = false;
        let mut events = Vec::new();
        if let Some(clock) = self.clocks.get_mut(&id) {
            clock.subscribers = clock.subscribers.saturating_sub(1);
            if clock.subscribers == 0 && clock.presented.is_some() {
                events.push(ClockEvent::UnwatchPresented(id));
            }
        }
        self.update_clock(id, app_hidden, now_ms, &mut events);
        events
    }

    /// A tab's presented flag changed.
    pub fn presented_changed(
        &mut self,
        id: u64,
        presented: bool,
        app_hidden: bool,
        now_ms: i64,
    ) -> Vec<ClockEvent> {
        let mut events = Vec::new();
        if let Some(clock) = self.clocks.get_mut(&id) {
            clock.presented = Some(presented);
        }
        self.update_clock(id, app_hidden, now_ms, &mut events);
        events
    }

    /// The app was hidden or shown again. Nobody sees the timestamps
    /// while hidden, so the ticker pauses and catches up on return.
    pub fn visibility_changed(&mut self, app_hidden: bool, now_ms: i64) -> Vec<ClockEvent> {
        let mut events = Vec::new();
        self.update_ticker(app_hidden, now_ms, &mut events);
        events
    }

    /// The interval fired: every active clock takes `now_ms`.
    pub fn tick(&mut self, now_ms: i64) {
        for clock in self.clocks.values_mut() {
            if clock.active {
                clock.now_ms = now_ms;
            }
        }
    }

    fn update_clock(
        &mut self,
        id: u64,
        app_hidden: bool,
        now_ms: i64,
        events: &mut Vec<ClockEvent>,
    ) {
        let Some(clock) = self.clocks.get_mut(&id) else {
            return;
        };
        let active = clock.subscribers > 0 && clock.presented != Some(false);
        if active == clock.active {
            return;
        }
        clock.active = active;
        if active {
            self.active_count += 1;
            if self.active_count == 1 {
                events.push(ClockEvent::AddVisibilityListener);
                self.update_ticker(app_hidden, now_ms, events);
            } else if self.ticker_running {
                // A tab kept in the background catches up when shown.
                clock.now_ms = now_ms;
                events.push(ClockEvent::CatchUp(id));
            }
        } else {
            self.active_count -= 1;
            if self.active_count == 0 {
                events.push(ClockEvent::RemoveVisibilityListener);
                self.update_ticker(app_hidden, now_ms, events);
            }
        }
    }

    fn update_ticker(&mut self, app_hidden: bool, now_ms: i64, events: &mut Vec<ClockEvent>) {
        let run = self.active_count > 0 && !app_hidden;
        if run {
            // Catch up first, even when the ticker already runs.
            for (id, clock) in &mut self.clocks {
                if clock.active {
                    clock.now_ms = now_ms;
                    events.push(ClockEvent::CatchUp(*id));
                }
            }
        }
        if run == self.ticker_running {
            return;
        }
        self.ticker_running = run;
        events.push(if run {
            ClockEvent::StartTicker(self.interval_ms)
        } else {
            ClockEvent::StopTicker
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_consumer_starts_the_ticker_and_last_stops_it() {
        let mut clock = SharedClock::relative_time(1_000);
        let mut consumer = false;
        let events = clock.activate(DEFAULT_CLOCK, &mut consumer, false, 2_000);
        assert_eq!(
            events,
            vec![
                ClockEvent::AddVisibilityListener,
                ClockEvent::CatchUp(DEFAULT_CLOCK),
                ClockEvent::StartTicker(RELATIVE_TIME_CLOCK_INTERVAL_MS),
            ]
        );
        assert_eq!(clock.now_ms(DEFAULT_CLOCK), Some(2_000));
        // Repeated activation of the same consumer counts once.
        assert!(clock
            .activate(DEFAULT_CLOCK, &mut consumer, false, 3_000)
            .is_empty());

        clock.tick(32_000);
        assert_eq!(clock.now_ms(DEFAULT_CLOCK), Some(32_000));

        let events = clock.deactivate(DEFAULT_CLOCK, &mut consumer, false, 33_000);
        assert_eq!(
            events,
            vec![ClockEvent::RemoveVisibilityListener, ClockEvent::StopTicker]
        );
        assert!(!clock.is_ticker_running());
        assert!(clock
            .deactivate(DEFAULT_CLOCK, &mut consumer, false, 34_000)
            .is_empty());
    }

    #[test]
    fn background_tabs_neither_run_nor_tick_until_shown() {
        let mut clock = SharedClock::seconds(0);
        clock.ensure_clock(7, false, 0);
        let mut consumer = false;
        let events = clock.activate(7, &mut consumer, false, 5_000);
        assert_eq!(events, vec![ClockEvent::WatchPresented(7)]);
        assert!(!clock.is_ticker_running());

        let events = clock.presented_changed(7, true, false, 9_000);
        assert_eq!(
            events,
            vec![
                ClockEvent::AddVisibilityListener,
                ClockEvent::CatchUp(7),
                ClockEvent::StartTicker(SECONDS_CLOCK_INTERVAL_MS),
            ]
        );
        clock.tick(10_000);
        assert_eq!(clock.now_ms(7), Some(10_000));

        let events = clock.presented_changed(7, false, false, 11_000);
        assert_eq!(
            events,
            vec![ClockEvent::RemoveVisibilityListener, ClockEvent::StopTicker]
        );
        clock.tick(12_000);
        assert_eq!(clock.now_ms(7), Some(10_000));

        let events = clock.deactivate(7, &mut consumer, false, 13_000);
        assert_eq!(events, vec![ClockEvent::UnwatchPresented(7)]);
    }

    #[test]
    fn a_shown_tab_catches_up_without_restarting_the_ticker() {
        let mut clock = SharedClock::relative_time(0);
        clock.ensure_clock(7, false, 0);
        let (mut first, mut second) = (false, false);
        clock.activate(DEFAULT_CLOCK, &mut first, false, 1_000);
        clock.activate(7, &mut second, false, 1_000);
        let events = clock.presented_changed(7, true, false, 50_000);
        assert_eq!(events, vec![ClockEvent::CatchUp(7)]);
        assert_eq!(clock.now_ms(7), Some(50_000));
        // The default clock kept its own time until the next tick.
        assert_eq!(clock.now_ms(DEFAULT_CLOCK), Some(1_000));
        clock.tick(60_000);
        assert_eq!(clock.now_ms(DEFAULT_CLOCK), Some(60_000));
        assert_eq!(clock.now_ms(7), Some(60_000));
    }

    #[test]
    fn hiding_the_app_pauses_and_showing_catches_up() {
        let mut clock = SharedClock::relative_time(0);
        let mut consumer = false;
        // Activating while hidden registers but does not tick.
        let events = clock.activate(DEFAULT_CLOCK, &mut consumer, true, 1_000);
        assert_eq!(events, vec![ClockEvent::AddVisibilityListener]);
        assert_eq!(clock.now_ms(DEFAULT_CLOCK), Some(0));

        let events = clock.visibility_changed(false, 90_000);
        assert_eq!(
            events,
            vec![
                ClockEvent::CatchUp(DEFAULT_CLOCK),
                ClockEvent::StartTicker(30_000)
            ]
        );
        let events = clock.visibility_changed(true, 95_000);
        assert_eq!(events, vec![ClockEvent::StopTicker]);
        assert_eq!(clock.now_ms(DEFAULT_CLOCK), Some(90_000));
        // Showing again catches up before restarting.
        let events = clock.visibility_changed(false, 200_000);
        assert_eq!(
            events,
            vec![
                ClockEvent::CatchUp(DEFAULT_CLOCK),
                ClockEvent::StartTicker(30_000)
            ]
        );
        assert_eq!(clock.now_ms(DEFAULT_CLOCK), Some(200_000));
    }

    #[test]
    fn subscribers_share_one_clock_and_one_watch() {
        let mut clock = SharedClock::relative_time(0);
        clock.ensure_clock(3, true, 0);
        let (mut first, mut second) = (false, false);
        let events = clock.activate(3, &mut first, false, 1_000);
        assert_eq!(events.first(), Some(&ClockEvent::WatchPresented(3)));
        // The second subscriber adds no watch and no listener.
        assert!(clock.activate(3, &mut second, false, 2_000).is_empty());
        assert!(clock.deactivate(3, &mut first, false, 3_000).is_empty());
        assert!(clock.is_ticker_running());
        let events = clock.deactivate(3, &mut second, false, 4_000);
        assert_eq!(
            events,
            vec![
                ClockEvent::UnwatchPresented(3),
                ClockEvent::RemoveVisibilityListener,
                ClockEvent::StopTicker,
            ]
        );
    }
}
