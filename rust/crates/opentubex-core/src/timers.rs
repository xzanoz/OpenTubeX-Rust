//! Port of `src/tvos/runtime/timers.js`.
//!
//! Caller boundary: the native timer (`native.setTimer`/`clearTimer`),
//! invoking the callback with its arguments, catching callback errors,
//! and `queueMicrotask` (a resolved promise) stay with the caller. This
//! module owns the timer ID allocation, the delay normalization, and
//! the registry mapping each timer ID to its native timer. There is no
//! JavaScript unit test for this module; the tests below cover the
//! branches of the source functions.
//!
//! The source allocates the ID, then registers the native timer whose
//! closure captures that ID, so registration is two steps here:
//! [`TimerRegistry::allocate`] then [`TimerRegistry::register`]. When
//! a repeating timer fires, the source reschedules it (registering the
//! new native timer) before running the callback; the caller does the
//! same on [`FireOutcome::RunAndReschedule`].

use std::collections::HashMap;

/// What the caller does when a native timer fires.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FireOutcome {
    /// The timer was cleared (or never existed); run nothing.
    Ignored,
    /// A one-shot timer: it is already removed, run the callback.
    RunOnce,
    /// An interval: register a new native timer for the same ID with
    /// this delay, then run the callback.
    RunAndReschedule { delay_ms: f64 },
}

struct Timer {
    native_id: u64,
    delay_ms: f64,
    repeat: bool,
}

/// The `timers` map and `nextTimerId` counter of the source. The
/// JavaScript registry is module-global; here the caller owns it.
#[derive(Default)]
pub struct TimerRegistry {
    next_id: u64,
    timers: HashMap<u64, Timer>,
}

impl TimerRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// `Math.max(0, Number(delay) || 0)`: a missing, NaN, or negative
    /// delay becomes 0; a fractional or infinite delay is kept.
    pub fn normalize_delay(delay: Option<f64>) -> f64 {
        match delay {
            Some(delay) if delay > 0.0 => delay,
            _ => 0.0,
        }
    }

    /// The next timer ID. IDs start at 1 and are never reused, also
    /// when scheduling then fails (a non-function callback throws in
    /// the source after the ID is taken).
    pub fn allocate(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Record the native timer the caller created for `id`, returning
    /// the normalized delay it should have been created with. Calling
    /// this again for the same ID replaces the native timer, as
    /// rescheduling an interval does in the source.
    pub fn register(&mut self, id: u64, native_id: u64, delay: Option<f64>, repeat: bool) -> f64 {
        let delay_ms = Self::normalize_delay(delay);
        self.timers.insert(
            id,
            Timer {
                native_id,
                delay_ms,
                repeat,
            },
        );
        delay_ms
    }

    /// `clearTimeout`/`clearInterval`: the native timer to clear, or
    /// `None` for an undefined or unknown ID, which the source
    /// ignores. The timer is removed either way it existed.
    pub fn clear(&mut self, id: Option<u64>) -> Option<u64> {
        self.timers.remove(&id?).map(|timer| timer.native_id)
    }

    /// A native timer fired. A one-shot is removed before its
    /// callback runs, so the callback clearing itself is a no-op; an
    /// interval stays registered until cleared.
    pub fn on_fire(&mut self, id: u64) -> FireOutcome {
        match self.timers.get(&id) {
            None => FireOutcome::Ignored,
            Some(timer) if timer.repeat => FireOutcome::RunAndReschedule {
                delay_ms: timer.delay_ms,
            },
            Some(_) => {
                self.timers.remove(&id);
                FireOutcome::RunOnce
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_start_at_one_and_are_never_reused() {
        let mut registry = TimerRegistry::new();
        assert_eq!(registry.allocate(), 1);
        assert_eq!(registry.allocate(), 2);
        registry.register(2, 20, None, false);
        assert_eq!(registry.clear(Some(2)), Some(20));
        assert_eq!(registry.allocate(), 3);
    }

    #[test]
    fn delays_are_normalized_like_the_source() {
        assert_eq!(TimerRegistry::normalize_delay(None), 0.0);
        assert_eq!(TimerRegistry::normalize_delay(Some(f64::NAN)), 0.0);
        assert_eq!(TimerRegistry::normalize_delay(Some(-5.0)), 0.0);
        assert_eq!(TimerRegistry::normalize_delay(Some(0.0)), 0.0);
        assert_eq!(TimerRegistry::normalize_delay(Some(12.5)), 12.5);
        assert_eq!(
            TimerRegistry::normalize_delay(Some(f64::INFINITY)),
            f64::INFINITY
        );
    }

    #[test]
    fn clearing_an_undefined_or_unknown_id_is_ignored() {
        let mut registry = TimerRegistry::new();
        assert_eq!(registry.clear(None), None);
        assert_eq!(registry.clear(Some(99)), None);
        let id = registry.allocate();
        registry.register(id, 7, Some(10.0), false);
        assert_eq!(registry.clear(Some(id)), Some(7));
        assert_eq!(registry.clear(Some(id)), None);
    }

    #[test]
    fn a_one_shot_is_removed_before_it_runs() {
        let mut registry = TimerRegistry::new();
        let id = registry.allocate();
        registry.register(id, 7, Some(10.0), false);
        assert_eq!(registry.on_fire(id), FireOutcome::RunOnce);
        // The callback clearing itself, and a second fire, do nothing.
        assert_eq!(registry.clear(Some(id)), None);
        assert_eq!(registry.on_fire(id), FireOutcome::Ignored);
    }

    #[test]
    fn an_interval_reschedules_with_the_same_delay_until_cleared() {
        let mut registry = TimerRegistry::new();
        let id = registry.allocate();
        assert_eq!(registry.register(id, 7, Some(250.0), true), 250.0);
        assert_eq!(
            registry.on_fire(id),
            FireOutcome::RunAndReschedule { delay_ms: 250.0 }
        );
        // Rescheduling replaces the native timer for the same ID.
        registry.register(id, 8, Some(250.0), true);
        assert_eq!(
            registry.on_fire(id),
            FireOutcome::RunAndReschedule { delay_ms: 250.0 }
        );
        assert_eq!(registry.clear(Some(id)), Some(8));
        assert_eq!(registry.on_fire(id), FireOutcome::Ignored);
    }

    #[test]
    fn firing_an_unknown_id_is_ignored() {
        let mut registry = TimerRegistry::new();
        assert_eq!(registry.on_fire(1), FireOutcome::Ignored);
    }
}
