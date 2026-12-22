//! Port of `src/renderer/composables/useSubscriptionEntryVersion.js`.
//!
//! Caller boundary: the store subscription and the shared readonly
//! Vue ref stay with the caller, which owns one instance and feeds it
//! every mutation type. This module owns the counter: one shared
//! cache-mutation signal for every subscription panel, so paused
//! KeepAlive scopes consume the latest version when reactivated.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source function.

/// The mutation that marks subscription entries as seen in the cache.
pub const MARK_SEEN_MUTATION: &str = "markSubscriptionEntriesAsSeenInCache";

/// The shared version counter, starting at 0.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SubscriptionEntryVersion {
    version: u64,
}

impl SubscriptionEntryVersion {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// One store mutation: only
    /// `markSubscriptionEntriesAsSeenInCache` bumps the version.
    /// Returns whether it did.
    pub fn on_mutation(&mut self, mutation_type: &str) -> bool {
        if mutation_type != MARK_SEEN_MUTATION {
            return false;
        }
        self.version += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_starts_at_zero() {
        assert_eq!(SubscriptionEntryVersion::new().version(), 0);
    }

    #[test]
    fn only_marking_entries_seen_bumps_the_version() {
        let mut signal = SubscriptionEntryVersion::new();
        assert!(!signal.on_mutation("setSubscriptionTabs"));
        assert!(!signal.on_mutation(""));
        assert_eq!(signal.version(), 0);
        assert!(signal.on_mutation("markSubscriptionEntriesAsSeenInCache"));
        assert_eq!(signal.version(), 1);
        assert!(signal.on_mutation(MARK_SEEN_MUTATION));
        assert_eq!(signal.version(), 2);
    }
}
