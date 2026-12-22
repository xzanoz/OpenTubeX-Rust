//! Seen-marks store state decisions, ported from
//! `src/renderer/helpers/seenMarksState.js` (pure logic).
//!
//! Caller boundary: Vue reactivity (`markRaw`, `shallowReactive`),
//! indexing retained marks, and applying changes to the `byId` map
//! (`indexRetainedSeenMarks`, `applySeenMarkChanges`, `isUnseenMark`,
//! `isSeenMarksState` in `src/seenMarks.js`) stay with the caller. It
//! feeds in whether the saved value already is a state, which entries
//! are unseen, whether applying changes changed anything, and the
//! current `unseenCount` when it is a number. This module owns the
//! counting and the keep-or-replace decisions. There is no JavaScript
//! unit test for this module; the tests below follow the source
//! branches.

/// What `seenMarksState` does with a saved value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeenMarksStateSource {
    /// `isSeenMarksState(value)`: the value is returned as it is.
    AlreadyState,
    /// A fresh state is built from the retained marks, counting the
    /// unseen ones.
    BuildFromSaved,
}

/// Whether a saved value is kept as the state or rebuilt.
pub fn seen_marks_state_source(is_seen_marks_state: bool) -> SeenMarksStateSource {
    if is_seen_marks_state {
        SeenMarksStateSource::AlreadyState
    } else {
        SeenMarksStateSource::BuildFromSaved
    }
}

/// The `unseenCount` of a freshly built state: how many retained
/// entries `isUnseenMark` accepts. The caller passes one flag per
/// retained entry, in map order.
pub fn count_unseen_marks(is_unseen: &[bool]) -> usize {
    is_unseen.iter().filter(|unseen| **unseen).count()
}

/// What `withSeenMarkChanges` returns after applying a merge's
/// changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SeenMarkChangesOutcome {
    /// Nothing changed: the same state object is returned, so
    /// watchers do not fire.
    KeepState,
    /// A replacement state object sharing `byId` and `dropped`, so
    /// watchers learn the marks changed. `unseen_count` is present
    /// only when the previous state carried a numeric count, as the
    /// source spreads `stats` only then.
    ReplaceState { unseen_count: Option<f64> },
}

/// The stats object the source builds before applying changes:
/// present exactly when `marks.unseenCount` is a number. JavaScript
/// `typeof NaN === 'number'`, so a NaN count still counts as present
/// and is carried through; the caller passes `None` for a missing or
/// non-number count.
pub fn seen_mark_stats(unseen_count: Option<f64>) -> Option<f64> {
    unseen_count
}

/// Keep-or-replace after `applySeenMarkChanges`: unchanged marks
/// keep the state; changed marks replace it, carrying the (possibly
/// updated) numeric `unseenCount` when there was one.
pub fn with_seen_mark_changes(changed: bool, unseen_count: Option<f64>) -> SeenMarkChangesOutcome {
    if !changed {
        SeenMarkChangesOutcome::KeepState
    } else {
        SeenMarkChangesOutcome::ReplaceState {
            unseen_count: seen_mark_stats(unseen_count),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_state_is_returned_as_is() {
        assert_eq!(
            seen_marks_state_source(true),
            SeenMarksStateSource::AlreadyState
        );
        assert_eq!(
            seen_marks_state_source(false),
            SeenMarksStateSource::BuildFromSaved
        );
    }

    #[test]
    fn unseen_count_counts_only_unseen_entries() {
        assert_eq!(count_unseen_marks(&[]), 0);
        assert_eq!(count_unseen_marks(&[false, false]), 0);
        assert_eq!(count_unseen_marks(&[true, false, true, true]), 3);
        assert_eq!(count_unseen_marks(&[true]), 1);
    }

    #[test]
    fn unchanged_marks_keep_the_state() {
        assert_eq!(
            with_seen_mark_changes(false, Some(2.0)),
            SeenMarkChangesOutcome::KeepState
        );
        assert_eq!(
            with_seen_mark_changes(false, None),
            SeenMarkChangesOutcome::KeepState
        );
    }

    #[test]
    fn changed_marks_replace_the_state_with_the_count() {
        assert_eq!(
            with_seen_mark_changes(true, Some(2.0)),
            SeenMarkChangesOutcome::ReplaceState {
                unseen_count: Some(2.0)
            }
        );
        assert_eq!(
            with_seen_mark_changes(true, Some(0.0)),
            SeenMarkChangesOutcome::ReplaceState {
                unseen_count: Some(0.0)
            }
        );
    }

    #[test]
    fn changed_marks_without_a_numeric_count_omit_it() {
        assert_eq!(
            with_seen_mark_changes(true, None),
            SeenMarkChangesOutcome::ReplaceState { unseen_count: None }
        );
        assert_eq!(seen_mark_stats(None), None);
    }

    #[test]
    fn nan_count_is_still_a_number_and_is_carried() {
        // typeof NaN === 'number' in JavaScript, so stats exist.
        let stats = seen_mark_stats(Some(f64::NAN)).expect("NaN is a number");
        assert!(stats.is_nan());
        match with_seen_mark_changes(true, Some(f64::NAN)) {
            SeenMarkChangesOutcome::ReplaceState {
                unseen_count: Some(count),
            } => assert!(count.is_nan()),
            other => panic!("expected replacement with NaN count, got {other:?}"),
        }
    }
}
