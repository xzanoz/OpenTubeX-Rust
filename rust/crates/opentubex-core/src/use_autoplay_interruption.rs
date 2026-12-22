//! Port of `src/renderer/composables/useAutoplayInterruption.js`.
//!
//! Caller boundary: the `keydown`/`click` listeners, the timeout
//! itself, reading the Autoplay Interruption Timer setting, and
//! showing the toast (including its translated message) stay with the
//! caller. This module owns the blocked state and the toast decision.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source functions.
//!
//! The caller calls [`AutoplayInterruption::reset`] on mount and on
//! every key press or click, clearing its previous timeout and
//! scheduling a new one for the returned delay, then calls
//! [`AutoplayInterruption::on_timeout`] when it fires.

/// How long the interruption toast stays up: `time: 3_600_000`.
pub const TOAST_TIME_MS: f64 = 3_600_000.0;

/// The toast `stopsAutoplay` shows, minus its translated message.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InterruptionToast {
    /// The setting's hours, interpolated into the message.
    pub hours: f64,
    pub time_ms: f64,
    /// The Font Awesome icon name, `['fas', 'clock']` in the source.
    pub icon: &'static str,
    pub important: bool,
}

/// Autoplay stopped, and the caller reschedules its timeout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StopDecision {
    pub toast: InterruptionToast,
    /// The delay of the fresh timeout `reset()` starts.
    pub reschedule_ms: f64,
}

/// The composable's `blocked` flag.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct AutoplayInterruption {
    blocked: bool,
}

impl AutoplayInterruption {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_blocked(&self) -> bool {
        self.blocked
    }

    /// `reset()`: unblock and return the timeout delay for the
    /// setting's current hours (`hours * 3_600_000`).
    pub fn reset(&mut self, interval_hours: f64) -> f64 {
        self.blocked = false;
        interval_hours * 3_600_000.0
    }

    /// The timeout fired without a key press or click: block.
    pub fn on_timeout(&mut self) {
        self.blocked = true;
    }

    /// `stopsAutoplay()`: while not blocked, autoplay continues and
    /// nothing resets. Once blocked, the toast decision is returned
    /// and the state resets, so the next check passes again.
    pub fn stops_autoplay(&mut self, interval_hours: f64) -> Option<StopDecision> {
        if !self.blocked {
            return None;
        }
        let reschedule_ms = self.reset(interval_hours);
        Some(StopDecision {
            toast: InterruptionToast {
                hours: interval_hours,
                time_ms: TOAST_TIME_MS,
                icon: "clock",
                important: true,
            },
            reschedule_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autoplay_continues_until_the_timeout_fires() {
        let mut interruption = AutoplayInterruption::new();
        assert!(!interruption.is_blocked());
        assert_eq!(interruption.stops_autoplay(2.0), None);
        interruption.on_timeout();
        assert!(interruption.is_blocked());
    }

    #[test]
    fn reset_unblocks_and_scales_hours_to_milliseconds() {
        let mut interruption = AutoplayInterruption::new();
        interruption.on_timeout();
        assert_eq!(interruption.reset(1.5), 5_400_000.0);
        assert!(!interruption.is_blocked());
        assert_eq!(interruption.stops_autoplay(1.5), None);
    }

    #[test]
    fn a_blocked_check_shows_the_toast_and_resets() {
        let mut interruption = AutoplayInterruption::new();
        interruption.reset(3.0);
        interruption.on_timeout();
        assert_eq!(
            interruption.stops_autoplay(3.0),
            Some(StopDecision {
                toast: InterruptionToast {
                    hours: 3.0,
                    time_ms: 3_600_000.0,
                    icon: "clock",
                    important: true,
                },
                reschedule_ms: 10_800_000.0,
            })
        );
        // The reset inside stopsAutoplay lets the next check pass.
        assert!(!interruption.is_blocked());
        assert_eq!(interruption.stops_autoplay(3.0), None);
    }
}
