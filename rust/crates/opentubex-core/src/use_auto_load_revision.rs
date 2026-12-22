//! Port of `src/renderer/composables/useAutoLoadRevision.js`. There
//! is no JS unit test for this module; the tests below cover the
//! branches of the source.
//!
//! Caller boundary: Vue's `watch` decides when the continuation value
//! changed and the store owns the automatic-loading setting. The
//! caller reports each continuation change and reads the revision
//! with the current setting; rendering the keyed wrapper is the
//! caller's work.

/// A key for the next page wrapper that changes with each new
/// continuation, so a page too short to move the end of the list out
/// of view is checked again. An unchanged continuation keeps the key,
/// so a source repeating it doesn't load the same page in a loop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutoLoadRevision {
    revision: u64,
}

impl AutoLoadRevision {
    pub fn new() -> Self {
        Self::default()
    }

    /// The continuation changed: the next page wrapper gets a new key.
    /// This counts even while automatic loading is off, as the source's
    /// watcher runs regardless of the setting.
    pub fn continuation_changed(&mut self) {
        self.revision += 1;
    }

    /// The wrapper's key: 0 while automatic loading is off, so the
    /// wrapper's button keeps focus, otherwise the revision.
    pub fn value(&self, auto_load_enabled: bool) -> u64 {
        if auto_load_enabled {
            self.revision
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_at_zero_whether_enabled_or_not() {
        let revision = AutoLoadRevision::new();
        assert_eq!(revision.value(true), 0);
        assert_eq!(revision.value(false), 0);
    }

    #[test]
    fn each_new_continuation_changes_the_key() {
        let mut revision = AutoLoadRevision::new();
        revision.continuation_changed();
        assert_eq!(revision.value(true), 1);
        revision.continuation_changed();
        assert_eq!(revision.value(true), 2);
    }

    #[test]
    fn disabled_automatic_loading_keeps_the_key_at_zero() {
        let mut revision = AutoLoadRevision::new();
        revision.continuation_changed();
        revision.continuation_changed();
        assert_eq!(revision.value(false), 0);
    }

    #[test]
    fn changes_while_disabled_still_count_when_reenabled() {
        let mut revision = AutoLoadRevision::new();
        revision.continuation_changed();
        assert_eq!(revision.value(false), 0);
        revision.continuation_changed();
        assert_eq!(revision.value(true), 2);
    }
}
