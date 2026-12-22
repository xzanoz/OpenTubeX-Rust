//! Port of `src/renderer/components/FtListVideo/collaboratorsLoading.js`.
//!
//! Caller boundary: the caller toggles the `collaboratorsLoading` class
//! on `<body>` (so the wait cursor shows over the whole page) from the
//! boolean [`CollaboratorsLoading::set_loading`] returns. The original
//! keeps one module-level counter; here the caller owns the counter
//! value, one per window.

/// The class the caller toggles on `<body>` while a lookup runs.
pub const COLLABORATORS_LOADING_CLASS: &str = "collaboratorsLoading";

/// Ref-counted waiting state, because several cards can be waiting on a
/// collaborator lookup at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CollaboratorsLoading {
    count: u64,
}

impl CollaboratorsLoading {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one lookup starting (`true`) or finishing (`false`) and
    /// returns whether any lookup is still running, which is what the
    /// body class mirrors. Finishing more often than starting never
    /// takes the count below zero, as `Math.max(0, ...)` does there.
    pub fn set_loading(&mut self, loading: bool) -> bool {
        self.count = if loading {
            self.count.saturating_add(1)
        } else {
            self.count.saturating_sub(1)
        };
        self.is_loading()
    }

    pub fn is_loading(&self) -> bool {
        self.count > 0
    }

    pub fn count(&self) -> u64 {
        self.count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // No JavaScript unit test covers collaboratorsLoading.js; these
    // mirror the branches of the source directly.
    #[test]
    fn the_wait_lasts_until_the_last_lookup_finishes() {
        let mut loading = CollaboratorsLoading::new();
        assert!(!loading.is_loading());
        assert!(loading.set_loading(true));
        assert!(loading.set_loading(true));
        assert_eq!(loading.count(), 2);
        // One card finishing does not clear another card's wait
        assert!(loading.set_loading(false));
        assert!(!loading.set_loading(false));
    }

    #[test]
    fn finishing_without_starting_stays_at_zero() {
        let mut loading = CollaboratorsLoading::new();
        assert!(!loading.set_loading(false));
        assert_eq!(loading.count(), 0);
        assert!(loading.set_loading(true));
    }
}
