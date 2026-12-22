//! Startup holds that keep syncs from starting, ported from
//! `src/renderer/helpers/syncServerStartupHold.js`
//! (`holdSyncServerUntil` / `whenSyncServerUnheld`). No JavaScript
//! parity test exists for this module, so the tests below cover the
//! branches of the source directly.
//!
//! Caller boundary: the caller owns the promises. For startup work
//! that must finish before the first sync it takes a ticket with
//! [`SyncServerStartupHold::hold`] and reports the promise settling
//! with [`SyncServerStartupHold::settle`]; a rejection settles the
//! hold exactly like a resolution, as the source swallows both.
//! Waiting mirrors `whenSyncServerUnheld`: while
//! [`SyncServerStartupHold::is_held`], await every ticket in
//! [`SyncServerStartupHold::pending`], then check again, so holds
//! added meanwhile are waited for too.

/// The set of pending holds, by ticket.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncServerStartupHold {
    next_ticket: u64,
    pending: Vec<u64>,
}

impl SyncServerStartupHold {
    pub fn new() -> Self {
        Self::default()
    }

    /// `holdSyncServerUntil`: keep syncs from starting until the
    /// caller's promise settles and it reports the ticket.
    pub fn hold(&mut self) -> u64 {
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        self.pending.push(ticket);
        ticket
    }

    /// The held promise settled, either way: the hold is deleted,
    /// as the source's `hold.then(() => holds.delete(hold))` does.
    /// Settling an unknown or already settled ticket changes
    /// nothing, which the source cannot do either, as each promise
    /// settles once. Returns whether a hold was released.
    pub fn settle(&mut self, ticket: u64) -> bool {
        match self.pending.iter().position(|held| *held == ticket) {
            Some(index) => {
                self.pending.remove(index);
                true
            }
            None => false,
        }
    }

    /// Whether any hold is pending: the `holds.size > 0` the source
    /// loops on. Syncs may start only when this is false.
    pub fn is_held(&self) -> bool {
        !self.pending.is_empty()
    }

    /// The pending tickets, in hold order: one `Promise.all(holds)`
    /// round of the source's wait.
    pub fn pending(&self) -> &[u64] {
        &self.pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_no_holds_syncs_may_start() {
        let hold = SyncServerStartupHold::new();
        assert!(!hold.is_held());
        assert!(hold.pending().is_empty());
    }

    #[test]
    fn a_hold_blocks_until_it_settles() {
        let mut hold = SyncServerStartupHold::new();
        let ticket = hold.hold();
        assert!(hold.is_held());
        assert_eq!(hold.pending(), [ticket]);
        assert!(hold.settle(ticket));
        assert!(!hold.is_held());
    }

    #[test]
    fn every_hold_must_settle() {
        let mut hold = SyncServerStartupHold::new();
        let first = hold.hold();
        let second = hold.hold();
        assert_eq!(hold.pending(), [first, second]);
        assert!(hold.settle(second));
        assert!(hold.is_held());
        assert!(hold.settle(first));
        assert!(!hold.is_held());
    }

    #[test]
    fn holds_added_meanwhile_are_waited_for_too() {
        let mut hold = SyncServerStartupHold::new();
        let first = hold.hold();
        // One wait round snapshots the pending holds...
        let round = hold.pending().to_vec();
        // ...and another hold lands before that round finishes.
        let added_meanwhile = hold.hold();
        for ticket in round {
            assert!(hold.settle(ticket));
        }
        assert_eq!(first + 1, added_meanwhile);
        assert!(hold.is_held());
        assert!(hold.settle(added_meanwhile));
        assert!(!hold.is_held());
    }

    #[test]
    fn settling_twice_or_an_unknown_ticket_changes_nothing() {
        let mut hold = SyncServerStartupHold::new();
        let ticket = hold.hold();
        assert!(!hold.settle(ticket + 100));
        assert!(hold.is_held());
        assert!(hold.settle(ticket));
        assert!(!hold.settle(ticket));
        assert!(!hold.is_held());
    }
}
