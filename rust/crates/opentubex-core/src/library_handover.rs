//! Port of `src/datastores/libraryHandover.js`.
//!
//! Caller boundary: the Web Locks request, `sessionStorage`, the
//! reload, and the promises stay with the caller. This module owns the
//! decisions around them: whether this tab handed the library over,
//! whether it may claim it, and what a failed claim or handover does
//! next. The web build's library opens every database file
//! exclusively, so only one tab can use it; a tab that opens it takes
//! it over, and the tab that had it saves what it was doing, closes
//! the library, and reloads to a page that offers to take it back.
//! There is no direct JavaScript unit test for this module; the tests
//! below follow the branches of the source.

/// Held by the tab that may use the library, from before the previous
/// tab releases it until the page ends. The SQLite worker holds its
/// own lock while the library is open.
pub const OWNER_LOCK: &str = "opentubex-library-owner";

/// The `sessionStorage` key marking a tab that handed the library over.
pub const HANDED_OVER_KEY: &str = "opentubex-library-handed-over";

/// Console error when claiming the library fails for a reason other
/// than another tab stealing the lock.
pub const CLAIM_FAILED_ERROR: &str = "Failed to claim the library:";

/// Console error when saving before a handover fails; the handover
/// still goes ahead.
pub const SAVE_BEFORE_HANDOVER_FAILED_ERROR: &str =
    "Failed to save before another tab opened the library:";

/// `readHandedOver`: whether the handed-over key is stored. Storage
/// that throws (blocked cookies and the like) reads as not handed over.
pub fn read_handed_over(stored_value: Option<&str>, storage_threw: bool) -> bool {
    !storage_threw && stored_value.is_some()
}

/// What `libraryInUseElsewhere` decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LibraryInUse {
    /// Another tab still has the library.
    pub in_use_elsewhere: bool,
    /// The handed-over mark is stale and must be cleared, which also
    /// settles the availability promise.
    pub clear_handed_over: bool,
}

/// Whether this tab handed the library over and another tab still has
/// it, from the names of the locks `navigator.locks.query()` reports
/// held. Otherwise this tab may take it again, for example after the
/// other tab closed, and the stale mark is cleared.
pub fn library_in_use_elsewhere(handed_over: bool, held_lock_names: &[&str]) -> LibraryInUse {
    if !handed_over {
        return LibraryInUse {
            in_use_elsewhere: false,
            clear_handed_over: false,
        };
    }
    if held_lock_names.contains(&OWNER_LOCK) {
        return LibraryInUse {
            in_use_elsewhere: true,
            clear_handed_over: false,
        };
    }
    LibraryInUse {
        in_use_elsewhere: false,
        clear_handed_over: true,
    }
}

/// What a `claimLibrary` call does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimLibrary {
    /// This tab already claimed; claiming again does nothing.
    AlreadyClaimed,
    /// Without locks (plain `http://` addresses) the worker reports why
    /// it cannot open the library instead. The tab is not marked as
    /// claimed, so a later call may still claim.
    NoLocks,
    /// Request [`OWNER_LOCK`] with `steal: true` and hold it until the
    /// page ends. Of tabs that claim at the same time, the last one
    /// keeps the library.
    RequestOwnerLock,
}

/// What a failed owner-lock request means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimFailure {
    /// `AbortError`: another tab stole the lock, so this tab hands the
    /// library over.
    HandOver,
    /// Anything else is logged with [`CLAIM_FAILED_ERROR`].
    LogError,
}

/// Classifies the rejection of the owner-lock request by the error's
/// `name`; a rejection without one is logged, as in the original.
pub fn claim_failure(error_name: Option<&str>) -> ClaimFailure {
    if error_name == Some("AbortError") {
        ClaimFailure::HandOver
    } else {
        ClaimFailure::LogError
    }
}

/// The handover sequence after another tab steals the lock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandOver {
    /// The save-before-handover callback failed and is logged with
    /// [`SAVE_BEFORE_HANDOVER_FAILED_ERROR`]; releasing still happens.
    pub log_save_error: Option<String>,
    /// The value stored under [`HANDED_OVER_KEY`] before reloading; a
    /// storage failure there is swallowed.
    pub handed_over_value: &'static str,
}

/// One tab's handover state: whether it claimed the library, and
/// whether its availability promise has settled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryHandover {
    claimed: bool,
    available: bool,
}

impl LibraryHandover {
    /// A tab that starts handed over waits for the library; any other
    /// tab may open it at once.
    pub fn new(handed_over_at_start: bool) -> Self {
        LibraryHandover {
            claimed: false,
            available: !handed_over_at_start,
        }
    }

    /// Whether `whenLibraryAvailable()` has settled: this tab may open
    /// the library.
    pub fn is_available(&self) -> bool {
        self.available
    }

    /// `clearHandedOver`: the caller removes [`HANDED_OVER_KEY`] from
    /// storage (a failure there is swallowed) and the availability
    /// promise settles.
    pub fn clear_handed_over(&mut self) {
        self.available = true;
    }

    /// `useLibraryHere`: takes the library back from the tab that has
    /// it. The caller clears the mark, then reloads.
    pub fn use_library_here(&mut self) {
        self.clear_handed_over();
    }

    /// `claimLibrary`: takes the library from the tab that has it,
    /// which hands it over once this tab steals its lock. The caller's
    /// `release` must finish that tab's requests and close the library,
    /// which ends its worker's lock.
    pub fn claim_library(&mut self, locks_available: bool) -> ClaimLibrary {
        if self.claimed {
            return ClaimLibrary::AlreadyClaimed;
        }
        if !locks_available {
            return ClaimLibrary::NoLocks;
        }
        self.claimed = true;
        ClaimLibrary::RequestOwnerLock
    }

    /// `handOver`: availability stops settling, the save callback runs
    /// (its failure is logged, not fatal), then the caller releases
    /// the library, stores the handed-over mark, and reloads.
    pub fn hand_over(&mut self, save_error: Option<String>) -> HandOver {
        self.available = false;
        HandOver {
            log_save_error: save_error,
            handed_over_value: "",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handed_over_reads_the_stored_key_and_swallows_storage_errors() {
        assert!(read_handed_over(Some(""), false));
        assert!(read_handed_over(Some("anything"), false));
        assert!(!read_handed_over(None, false));
        assert!(!read_handed_over(Some(""), true));
        assert!(!read_handed_over(None, true));
    }

    #[test]
    fn in_use_elsewhere_needs_the_mark_and_the_owner_lock() {
        assert_eq!(
            library_in_use_elsewhere(false, &[OWNER_LOCK]),
            LibraryInUse {
                in_use_elsewhere: false,
                clear_handed_over: false
            }
        );
        assert_eq!(
            library_in_use_elsewhere(true, &["other-lock", OWNER_LOCK]),
            LibraryInUse {
                in_use_elsewhere: true,
                clear_handed_over: false
            }
        );
        // The other tab closed: the mark is stale and gets cleared.
        assert_eq!(
            library_in_use_elsewhere(true, &["other-lock"]),
            LibraryInUse {
                in_use_elsewhere: false,
                clear_handed_over: true
            }
        );
        assert_eq!(
            library_in_use_elsewhere(true, &[]),
            LibraryInUse {
                in_use_elsewhere: false,
                clear_handed_over: true
            }
        );
    }

    #[test]
    fn claiming_once_and_only_with_locks() {
        let mut tab = LibraryHandover::new(false);
        assert_eq!(tab.claim_library(false), ClaimLibrary::NoLocks);
        // Not marked claimed, so a later call with locks still claims.
        assert_eq!(tab.claim_library(true), ClaimLibrary::RequestOwnerLock);
        assert_eq!(tab.claim_library(true), ClaimLibrary::AlreadyClaimed);
        assert_eq!(tab.claim_library(false), ClaimLibrary::AlreadyClaimed);
    }

    #[test]
    fn only_an_abort_hands_over() {
        assert_eq!(claim_failure(Some("AbortError")), ClaimFailure::HandOver);
        assert_eq!(claim_failure(Some("SecurityError")), ClaimFailure::LogError);
        assert_eq!(claim_failure(Some("aborterror")), ClaimFailure::LogError);
        assert_eq!(claim_failure(None), ClaimFailure::LogError);
    }

    #[test]
    fn availability_follows_the_mark_and_the_handover() {
        let mut waiting = LibraryHandover::new(true);
        assert!(!waiting.is_available());
        waiting.clear_handed_over();
        assert!(waiting.is_available());

        let mut tab = LibraryHandover::new(false);
        assert!(tab.is_available());
        let hand_over = tab.hand_over(Some("disk full".to_string()));
        assert!(!tab.is_available());
        assert_eq!(hand_over.log_save_error.as_deref(), Some("disk full"));
        assert_eq!(hand_over.handed_over_value, "");
        // Taking it back settles availability again before the reload.
        tab.use_library_here();
        assert!(tab.is_available());

        let mut tab = LibraryHandover::new(false);
        assert_eq!(tab.hand_over(None).log_save_error, None);
    }
}
