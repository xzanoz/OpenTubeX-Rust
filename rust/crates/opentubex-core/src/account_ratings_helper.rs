//! Port of `src/renderer/helpers/accountRatings.js`.
//! Vue reactivity, the datastore, sync events, and YouTube requests stay
//! with the caller; this module holds the pure rating precedence rules.

/// Ratings read from YouTube that are kept, the oldest going first.
pub const MAX_FROM_ACCOUNT: usize = 5000;
/// Extra read attempts after a failed saved-ratings load in a read apply.
pub const READ_LOAD_RETRIES: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RatingValue {
    Like,
    Dislike,
    /// The choice's index for polls.
    Poll(i64),
}

impl RatingValue {
    /// The value sent to rate a video; taking a rating back is INDIFFERENT.
    pub fn video_send_value(value: Option<RatingValue>) -> &'static str {
        match value {
            Some(RatingValue::Like) => "LIKE",
            Some(RatingValue::Dislike) => "DISLIKE",
            _ => "INDIFFERENT",
        }
    }
}

/// Whether a rating adds to the count it is made with: any poll choice,
/// otherwise only a like.
pub fn adds_to_count(is_poll: bool, value: Option<RatingValue>) -> bool {
    if is_poll {
        value.is_some()
    } else {
        value == Some(RatingValue::Like)
    }
}

/// Rating the same again takes it back; the opposite replaces it.
pub fn toggle_rating(kind: RatingValue, previous: Option<RatingValue>) -> Option<RatingValue> {
    if previous == Some(kind) {
        None
    } else {
        Some(kind)
    }
}

/// The comment/post action that changes a rating.
pub fn rating_action(next: Option<RatingValue>, confirmed: Option<RatingValue>) -> &'static str {
    match next {
        Some(RatingValue::Like) => "like",
        Some(RatingValue::Dislike) => "dislike",
        _ if confirmed == Some(RatingValue::Like) => "unlike",
        _ => "undislike",
    }
}

/// The known rating: one read from YouTube wins while reading is allowed
/// (`from_account` is `Some` when present, holding `None` for no rating),
/// otherwise the saved rating, otherwise none.
pub fn known_rating(
    reads_from_account: bool,
    from_account: Option<Option<RatingValue>>,
    stored: Option<RatingValue>,
) -> Option<RatingValue> {
    if reads_from_account {
        if let Some(value) = from_account {
            return value;
        }
    }
    stored
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnownCountSource {
    /// The count the rating made here was made with.
    Shown,
    /// Loaded after YouTube had the rating, so it already includes it.
    LoadedIncludesOwn,
    /// The saved rating's count, if any.
    Stored,
}

pub fn known_count_source(
    has_shown_count: bool,
    reads_from_account: bool,
    has_from_account: bool,
) -> KnownCountSource {
    if has_shown_count {
        KnownCountSource::Shown
    } else if reads_from_account && has_from_account {
        KnownCountSource::LoadedIncludesOwn
    } else {
        KnownCountSource::Stored
    }
}

/// Refreshing after a change elsewhere clears the shown counts unless a
/// change is still going out, which keeps the count it was made with.
pub fn refresh_clears_counts(is_pending: bool) -> bool {
    !is_pending
}

/// A limit eviction refreshes only when no change is still going out;
/// YouTube still has the rating either way.
pub fn evict_refreshes(is_pending: bool) -> bool {
    !is_pending
}

/// On sign-out deletion, counts of ratings still going out are kept.
pub fn delete_all_clears_count(is_pending: bool) -> bool {
    !is_pending
}

/// A snapshot rating is applied unless a newer change during the read
/// saved or removed it, the whole sign-in was deleted, or it belongs to
/// another sign-in.
pub fn snapshot_rating_applies(
    rating_sign_in_id: &str,
    loaded_sign_in_id: &str,
    changed_saved: bool,
    changed_removed: bool,
    changed_all: bool,
) -> bool {
    !changed_all && rating_sign_in_id == loaded_sign_in_id && !changed_saved && !changed_removed
}

/// Snapshot loading drops previously stored ratings that were not saved
/// again during the read.
pub fn snapshot_drops_stored(changed_saved: bool) -> bool {
    !changed_saved
}

/// A read entry is skipped when a change is still going out or was made
/// after the read started, as those are newer than the read.
pub fn read_entry_skipped(is_pending: bool, changed_at: u64, read_started_at: u64) -> bool {
    is_pending || changed_at > read_started_at
}

/// A saved rating YouTube no longer has (or has differently) is deleted
/// when a read applies, so it cannot show again once reading stops.
pub fn read_deletes_stored(stored: Option<RatingValue>, read: Option<RatingValue>) -> bool {
    stored.is_some() && stored != read
}

/// How many oldest from-account entries to drop to fit the limit.
pub fn from_account_excess(size: usize) -> usize {
    size.saturating_sub(MAX_FROM_ACCOUNT)
}

pub fn should_retry_read_load(failed: bool, attempt: u32) -> bool {
    failed && attempt < READ_LOAD_RETRIES
}

/// Saving a confirmed rating is skipped when the sign-in changed meanwhile
/// (signing out already deleted the ratings).
pub fn save_confirmed_applies(current_sign_in_id: Option<&str>, account_sign_in_id: &str) -> bool {
    current_sign_in_id == Some(account_sign_in_id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveConfirmedAction {
    Delete,
    Save,
}

pub fn save_confirmed_action(value: Option<RatingValue>) -> SaveConfirmedAction {
    if value.is_none() {
        SaveConfirmedAction::Delete
    } else {
        SaveConfirmedAction::Save
    }
}

/// An externally started rating record is dropped when a change is pending
/// or was made/saved after it started.
pub fn started_record_applies(is_pending: bool, changed_at: u64, started_at: u64) -> bool {
    !read_entry_skipped(is_pending, changed_at, started_at)
}

/// Reading ratings from YouTube starts only when the setting allows it and
/// an account with a sign-in is in use.
pub fn can_start_read(reads_from_account: bool, has_sign_in_id: bool) -> bool {
    reads_from_account && has_sign_in_id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_and_action() {
        assert_eq!(
            toggle_rating(RatingValue::Like, Some(RatingValue::Like)),
            None
        );
        assert_eq!(
            toggle_rating(RatingValue::Like, Some(RatingValue::Dislike)),
            Some(RatingValue::Like)
        );
        assert_eq!(
            toggle_rating(RatingValue::Dislike, None),
            Some(RatingValue::Dislike)
        );
        assert_eq!(rating_action(Some(RatingValue::Like), None), "like");
        assert_eq!(rating_action(Some(RatingValue::Dislike), None), "dislike");
        assert_eq!(rating_action(None, Some(RatingValue::Like)), "unlike");
        assert_eq!(rating_action(None, Some(RatingValue::Dislike)), "undislike");
        assert_eq!(
            RatingValue::video_send_value(Some(RatingValue::Like)),
            "LIKE"
        );
        assert_eq!(RatingValue::video_send_value(None), "INDIFFERENT");
    }

    #[test]
    fn counts_and_precedence() {
        assert!(adds_to_count(true, Some(RatingValue::Poll(0))));
        assert!(!adds_to_count(true, None));
        assert!(adds_to_count(false, Some(RatingValue::Like)));
        assert!(!adds_to_count(false, Some(RatingValue::Dislike)));
        assert_eq!(
            known_rating(true, Some(None), Some(RatingValue::Like)),
            None
        );
        assert_eq!(
            known_rating(
                false,
                Some(Some(RatingValue::Dislike)),
                Some(RatingValue::Like)
            ),
            Some(RatingValue::Like)
        );
        assert_eq!(known_rating(true, None, None), None);
        assert_eq!(
            known_count_source(true, true, true),
            KnownCountSource::Shown
        );
        assert_eq!(
            known_count_source(false, true, true),
            KnownCountSource::LoadedIncludesOwn
        );
        assert_eq!(
            known_count_source(false, false, true),
            KnownCountSource::Stored
        );
    }

    #[test]
    fn snapshot_and_read_rules() {
        assert!(snapshot_rating_applies("a", "a", false, false, false));
        assert!(!snapshot_rating_applies("b", "a", false, false, false));
        assert!(!snapshot_rating_applies("a", "a", true, false, false));
        assert!(!snapshot_rating_applies("a", "a", false, true, false));
        assert!(!snapshot_rating_applies("a", "a", false, false, true));
        assert!(snapshot_drops_stored(false));
        assert!(!snapshot_drops_stored(true));
        assert!(read_entry_skipped(true, 0, 5));
        assert!(read_entry_skipped(false, 6, 5));
        assert!(!read_entry_skipped(false, 5, 5));
        assert!(read_deletes_stored(Some(RatingValue::Like), None));
        assert!(!read_deletes_stored(
            Some(RatingValue::Like),
            Some(RatingValue::Like)
        ));
        assert!(!read_deletes_stored(None, Some(RatingValue::Like)));
        assert_eq!(from_account_excess(MAX_FROM_ACCOUNT + 3), 3);
        assert_eq!(from_account_excess(10), 0);
        assert!(should_retry_read_load(true, 1));
        assert!(!should_retry_read_load(true, 2));
        assert!(!should_retry_read_load(false, 0));
    }

    #[test]
    fn pending_and_save_rules() {
        assert!(refresh_clears_counts(false));
        assert!(!evict_refreshes(true));
        assert!(delete_all_clears_count(false));
        assert!(save_confirmed_applies(Some("a"), "a"));
        assert!(!save_confirmed_applies(Some("b"), "a"));
        assert!(!save_confirmed_applies(None, "a"));
        assert_eq!(save_confirmed_action(None), SaveConfirmedAction::Delete);
        assert_eq!(
            save_confirmed_action(Some(RatingValue::Poll(2))),
            SaveConfirmedAction::Save
        );
        assert!(started_record_applies(false, 3, 3));
        assert!(!started_record_applies(false, 4, 3));
        assert!(can_start_read(true, true));
        assert!(!can_start_read(true, false));
    }
}
