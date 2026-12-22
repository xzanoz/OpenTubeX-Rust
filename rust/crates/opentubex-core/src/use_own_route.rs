//! Port of `src/renderer/composables/useOwnRoute.js`. There is no
//! JavaScript unit test for this module; the tests below cover the
//! branches of the source function.
//!
//! The caller owns the router. The source captures the identity of
//! the route's last matched record during setup and later compares
//! the then-current last matched record against it; here the caller
//! assigns each record object a stable ID, distinct per record, and
//! passes the matched record IDs in order. An empty matched list has
//! no last record, as `matched.at(-1)` is `undefined` in the source.

/// The last matched record of the route at setup time, by caller ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnRoute {
    own_record: Option<u64>,
}

/// Capture whether the route still shows the view that called this
/// during setup. Without logical tabs, the route already shows the
/// next page while the leaving view fades out, so its route watchers
/// must not load that page.
pub fn use_own_route(matched: &[u64]) -> OwnRoute {
    OwnRoute {
        own_record: matched.last().copied(),
    }
}

impl OwnRoute {
    /// Whether the route's current matched records still end in the
    /// record captured at setup.
    pub fn is_own_route(&self, matched: &[u64]) -> bool {
        matched.last().copied() == self.own_record
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_last_record_is_still_the_own_route() {
        let own = use_own_route(&[1, 2, 3]);
        assert!(own.is_own_route(&[1, 2, 3]));
        // Only the last record is compared, as in the source.
        assert!(own.is_own_route(&[9, 3]));
        assert!(own.is_own_route(&[3]));
    }

    #[test]
    fn a_different_last_record_is_not_the_own_route() {
        let own = use_own_route(&[1, 2, 3]);
        assert!(!own.is_own_route(&[1, 2, 4]));
        assert!(!own.is_own_route(&[1, 2]));
        assert!(!own.is_own_route(&[]));
    }

    #[test]
    fn no_matched_record_matches_no_matched_record() {
        // `undefined === undefined` in the source.
        let own = use_own_route(&[]);
        assert!(own.is_own_route(&[]));
        assert!(!own.is_own_route(&[1]));
    }
}
