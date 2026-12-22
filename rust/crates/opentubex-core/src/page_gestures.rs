//! Page gestures, ported from `src/renderer/helpers/pageGestures.js`:
//! tab swipes, the phone tab organizer's morph and the Android Back
//! slide move pages on every frame, so work that can wait holds off
//! while a gesture or its settling animation runs. The test
//! `wait_for_page_gestures_pauses_until_release_and_respects_abort`
//! mirrors the JavaScript test of the same behavior in
//! `tests/unit/subscription-refresh-presentation.test.mjs`; the other
//! tests cover the source branches.
//!
//! Caller boundary: the caller owns the callbacks, promises and abort
//! signals, and also holds the windowed lists (`holdWindowedLists`)
//! for each gesture ticket this module hands out, releasing that hold
//! when the ticket is released. This module only counts holds and
//! decides who runs or wakes, and when.

use std::collections::HashSet;

/// What releasing a gesture hold did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseOutcome {
    /// The caller releases this ticket's windowed-list hold. Always
    /// true for a first release, as the JavaScript release closure
    /// always releases its own hold.
    pub release_windowed_lists: bool,
    /// Waiters to wake now, in registration order, because the last
    /// hold ended. Empty while other gestures still hold.
    pub wake_waiters: Vec<u64>,
}

/// What asking to run after page gestures decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterGestures {
    /// No gesture is running; run the callback now.
    RunNow,
    /// A gesture is running; run the callback when this waiter ticket
    /// is woken by a release.
    Wait(u64),
}

/// What waiting for page gestures decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitForGestures {
    /// No gesture is running, or the signal is already aborted; the
    /// wait resolves immediately.
    ResolvedNow,
    /// A gesture is running; the wait resolves when this waiter
    /// ticket is woken by a release or aborted.
    Waiting(u64),
}

/// The gesture holds and the work waiting for them to end. Hold and
/// waiter tickets share one counter, so a ticket names exactly one
/// hold or waiter.
#[derive(Debug, Clone, Default)]
pub struct PageGestures {
    next_ticket: u64,
    holds: HashSet<u64>,
    waiters: Vec<u64>,
}

impl PageGestures {
    pub fn new() -> Self {
        Self::default()
    }

    fn ticket(&mut self) -> u64 {
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        ticket
    }

    /// Whether a page gesture or its settling animation is running.
    pub fn is_active(&self) -> bool {
        !self.holds.is_empty()
    }

    /// Marks a page gesture as running until released. Returns the
    /// hold ticket; the caller also holds the windowed lists for it.
    pub fn hold(&mut self) -> u64 {
        let ticket = self.ticket();
        self.holds.insert(ticket);
        ticket
    }

    /// Releases a hold. Releasing the same ticket twice, or an unknown
    /// ticket, changes nothing and returns `None`, as the JavaScript
    /// release closure guards itself with its `held` flag. When the
    /// last hold ends, every waiter wakes in registration order.
    pub fn release(&mut self, ticket: u64) -> Option<ReleaseOutcome> {
        if !self.holds.remove(&ticket) {
            return None;
        }
        let wake_waiters = if self.holds.is_empty() {
            std::mem::take(&mut self.waiters)
        } else {
            Vec::new()
        };
        Some(ReleaseOutcome {
            release_windowed_lists: true,
            wake_waiters,
        })
    }

    /// Runs the callback now, or once the running page gestures have
    /// ended. A queued callback runs exactly once: its ticket is woken
    /// by the release that ends the last hold and then forgotten.
    pub fn after_page_gestures(&mut self) -> AfterGestures {
        if !self.is_active() {
            return AfterGestures::RunNow;
        }
        let ticket = self.ticket();
        self.waiters.push(ticket);
        AfterGestures::Wait(ticket)
    }

    /// Resolves immediately when no page gesture or tab transition is
    /// active, or once they finish, or when `signal_aborted` says the
    /// caller's signal has aborted. An already-aborted signal resolves
    /// at once even while a gesture runs, as in the JavaScript.
    pub fn wait_for_page_gestures(&mut self, signal_aborted: bool) -> WaitForGestures {
        if !self.is_active() || signal_aborted {
            return WaitForGestures::ResolvedNow;
        }
        let ticket = self.ticket();
        self.waiters.push(ticket);
        WaitForGestures::Waiting(ticket)
    }

    /// The signal of a waiting ticket aborted: the wait resolves now
    /// and the ticket will not be woken again. Returns whether a
    /// waiter was resolved; aborting an unknown or already-woken
    /// ticket changes nothing.
    pub fn abort_waiter(&mut self, ticket: u64) -> bool {
        let Some(position) = self.waiters.iter().position(|&waiter| waiter == ticket) else {
            return false;
        };
        self.waiters.remove(position);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wait_for_page_gestures_pauses_until_release_and_respects_abort() {
        // Mirrors the JavaScript test in
        // tests/unit/subscription-refresh-presentation.test.mjs.
        let mut gestures = PageGestures::new();
        assert_eq!(
            gestures.wait_for_page_gestures(false),
            WaitForGestures::ResolvedNow
        );

        let release_first = gestures.hold();
        let release_second = gestures.hold();
        let WaitForGestures::Waiting(waiting) = gestures.wait_for_page_gestures(false) else {
            panic!("a running gesture must make the wait pending");
        };

        let outcome = gestures.release(release_first).unwrap();
        assert!(outcome.wake_waiters.is_empty());

        let WaitForGestures::Waiting(aborted_wait) = gestures.wait_for_page_gestures(false) else {
            panic!("a running gesture must make the wait pending");
        };
        assert!(gestures.abort_waiter(aborted_wait));
        // The first wait is still pending after the abort.
        assert!(!gestures.abort_waiter(aborted_wait));

        let outcome = gestures.release(release_second).unwrap();
        assert_eq!(outcome.wake_waiters, vec![waiting]);
    }

    #[test]
    fn an_already_aborted_signal_resolves_during_a_gesture() {
        let mut gestures = PageGestures::new();
        let hold = gestures.hold();
        assert_eq!(
            gestures.wait_for_page_gestures(true),
            WaitForGestures::ResolvedNow
        );
        assert!(gestures.is_active());
        gestures.release(hold).unwrap();
        assert!(!gestures.is_active());
    }

    #[test]
    fn after_page_gestures_runs_now_or_once_when_holds_end() {
        let mut gestures = PageGestures::new();
        assert_eq!(gestures.after_page_gestures(), AfterGestures::RunNow);

        let first = gestures.hold();
        let second = gestures.hold();
        let AfterGestures::Wait(first_waiter) = gestures.after_page_gestures() else {
            panic!("a running gesture must queue the callback");
        };
        let AfterGestures::Wait(second_waiter) = gestures.after_page_gestures() else {
            panic!("a running gesture must queue the callback");
        };

        let outcome = gestures.release(first).unwrap();
        assert!(outcome.release_windowed_lists);
        assert!(outcome.wake_waiters.is_empty());

        let outcome = gestures.release(second).unwrap();
        assert_eq!(outcome.wake_waiters, vec![first_waiter, second_waiter]);

        // Woken waiters are forgotten, and new work runs at once.
        assert!(!gestures.abort_waiter(first_waiter));
        assert_eq!(gestures.after_page_gestures(), AfterGestures::RunNow);
    }

    #[test]
    fn releasing_twice_or_an_unknown_ticket_changes_nothing() {
        let mut gestures = PageGestures::new();
        let hold = gestures.hold();
        assert!(gestures.release(hold).is_some());
        assert_eq!(gestures.release(hold), None);
        assert_eq!(gestures.release(999), None);
        assert!(!gestures.is_active());
    }

    #[test]
    fn a_waiter_registered_after_one_gesture_waits_for_the_next_end() {
        let mut gestures = PageGestures::new();
        let first = gestures.hold();
        gestures.release(first).unwrap();

        let second = gestures.hold();
        let WaitForGestures::Waiting(waiter) = gestures.wait_for_page_gestures(false) else {
            panic!("a running gesture must make the wait pending");
        };
        let outcome = gestures.release(second).unwrap();
        assert_eq!(outcome.wake_waiters, vec![waiter]);
    }
}
