//! Seen marks applied to cached subscription feeds, ported from
//! `src/renderer/helpers/subscription-seen-videos.js`.
//!
//! Caller boundary: Vue reactivity, the selector cache and its
//! proxy, merging raw marks into the by-ID index, feed-scope
//! projection (`feedEntryInScope`/`isNewInFeedScope`), and the
//! sync round-trips stay with the caller. This module owns the
//! pure mark rules: how one mark changes an entry's new flag,
//! whether an entry counts as new, whether any unseen mark
//! exists, and the copy-on-first-change channel application.
//! Preserved quirks: an unseen mark (`unseenAt >= seenAt`, ties
//! included) always wins, a members-only upload that became
//! public stays new, and an unchanged channel is returned as-is.

use std::collections::HashMap;

/// One seen mark, as the merge modules produce it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeenMark {
    pub seen_at: f64,
    pub unseen_at: f64,
    pub is_members_only: Option<bool>,
}

/// The new-flag fields of a cached feed entry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntryFlags {
    /// `None` when the entry has no boolean new flag (not a cached
    /// feed entry); such entries have no seen state.
    pub is_new: Option<bool>,
    pub is_members_only: Option<bool>,
}

/// `applySeenMark`: the entry's new flag after its mark, or the
/// entry unchanged (`None` here means no change) without a mark.
pub fn apply_seen_mark(flags: EntryFlags, seen: Option<&SeenMark>) -> Option<bool> {
    let seen = seen?;
    let is_new = flags.is_new == Some(true);
    if seen.unseen_at >= seen.seen_at {
        return if is_new { None } else { Some(true) };
    }
    // A members-only upload becoming public is new content again.
    if !is_new || (seen.is_members_only == Some(true) && flags.is_members_only == Some(false)) {
        return None;
    }
    Some(false)
}

/// `isSubscriptionEntryNew`: whether a cached entry is new in a
/// scope. `scoped_is_new` is the caller's `isNewInFeedScope`.
pub fn is_entry_new(flags: EntryFlags, scoped_is_new: bool, seen: Option<&SeenMark>) -> bool {
    if flags.is_new.is_none() {
        return false;
    }
    match seen {
        None => scoped_is_new,
        Some(seen) if seen.unseen_at >= seen.seen_at => true,
        Some(seen) => {
            scoped_is_new
                && seen.is_members_only == Some(true)
                && flags.is_members_only == Some(false)
        }
    }
}

/// Whether any mark is an unseen override. A stored unseen count,
/// when the caller has one, decides instead of scanning.
pub fn has_unseen<'a>(
    unseen_count: Option<f64>,
    marks: impl IntoIterator<Item = &'a SeenMark>,
) -> bool {
    if let Some(count) = unseen_count {
        return count > 0.0;
    }
    marks.into_iter().any(|mark| mark.unseen_at >= mark.seen_at)
}

/// Whether the cached view can be reused: only reactive inputs can
/// invalidate computed results, so plain mutable inputs stay
/// uncached. `seen_is_string` covers the serialized-marks form.
pub fn can_cache(
    cache_is_reactive: bool,
    seen_is_string: bool,
    seen_is_reactive: bool,
    seen_is_marks_state: bool,
) -> bool {
    cache_is_reactive && (seen_is_string || seen_is_reactive || seen_is_marks_state)
}

/// Whether selectors must be rebuilt for a different entries key
/// (`videos` vs `posts`) or data scope.
pub fn selectors_stale(
    existing: Option<(&str, Option<&str>)>,
    entries_key: &str,
    scope: Option<&str>,
) -> bool {
    match existing {
        None => true,
        Some((key, existing_scope)) => key != entries_key || existing_scope != scope,
    }
}

/// Apply marks to one channel's entries. `scoped` is each entry
/// after the caller's scope projection (identity for the shared
/// scope); identity comparison with the cached entry is the
/// caller's, passed as `scoped_changed`. Returns the new flags per
/// entry only when something changed, mirroring the source's
/// copy-on-first-change and unchanged-channel reuse. An empty
/// index on the shared scope changes nothing.
pub fn apply_to_channel(
    entries: &[EntryFlags],
    scoped: &[EntryFlags],
    scoped_changed: &[bool],
    marks_by_id: &HashMap<String, SeenMark>,
    ids: &[Option<String>],
    scope: Option<&str>,
) -> Option<Vec<Option<bool>>> {
    if marks_by_id.is_empty() && scope.is_none() {
        return None;
    }
    let mut out: Option<Vec<Option<bool>>> = None;
    for (index, cached) in entries.iter().enumerate() {
        let seen = ids
            .get(index)
            .and_then(|id| id.as_ref())
            .and_then(|id| marks_by_id.get(id));
        let scoped_flags = scoped.get(index).copied().unwrap_or(*cached);
        let changed_flag = apply_seen_mark(scoped_flags, seen);
        let entry_changed = scoped_changed.get(index).copied().unwrap_or(false)
            || changed_flag.is_some_and(|flag| Some(flag) != cached.is_new);
        if entry_changed {
            let list = out
                .get_or_insert_with(|| entries[..index].iter().map(|entry| entry.is_new).collect());
            list.push(changed_flag.or(scoped_flags.is_new));
        } else if let Some(list) = &mut out {
            list.push(cached.is_new);
        }
    }
    out
}

/// Whether two relevant-mark maps are equivalent for a channel:
/// same IDs with equal seen/unseen/members-only fields, so the
/// channel object can be kept across unrelated mark edits.
pub fn relevant_marks_equal(
    previous: &HashMap<String, SeenMark>,
    relevant: &HashMap<String, SeenMark>,
) -> bool {
    previous.len() == relevant.len()
        && relevant.iter().all(|(id, seen)| {
            previous.get(id).is_some_and(|old| {
                old.seen_at == seen.seen_at
                    && old.unseen_at == seen.unseen_at
                    && old.is_members_only == seen.is_members_only
            })
        })
}

/// The marks relevant to a channel's entry IDs.
pub fn relevant_marks(
    ids: &[Option<String>],
    marks_by_id: &HashMap<String, SeenMark>,
) -> HashMap<String, SeenMark> {
    ids.iter()
        .filter_map(|id| id.as_ref())
        .filter_map(|id| marks_by_id.get(id).map(|mark| (id.clone(), *mark)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(seen_at: f64, unseen_at: f64, members: Option<bool>) -> SeenMark {
        SeenMark {
            seen_at,
            unseen_at,
            is_members_only: members,
        }
    }

    fn flags(is_new: Option<bool>, members: Option<bool>) -> EntryFlags {
        EntryFlags {
            is_new,
            is_members_only: members,
        }
    }

    #[test]
    fn unseen_tie_wins_and_seen_clears_new() {
        assert_eq!(
            apply_seen_mark(flags(Some(false), None), Some(&mark(5.0, 5.0, None))),
            Some(true)
        );
        assert_eq!(
            apply_seen_mark(flags(Some(true), None), Some(&mark(5.0, 5.0, None))),
            None
        );
        assert_eq!(
            apply_seen_mark(flags(Some(true), None), Some(&mark(6.0, 5.0, None))),
            Some(false)
        );
        assert_eq!(apply_seen_mark(flags(Some(true), None), None), None);
    }

    #[test]
    fn members_only_becoming_public_stays_new() {
        let seen = mark(6.0, 5.0, Some(true));
        assert_eq!(
            apply_seen_mark(flags(Some(true), Some(false)), Some(&seen)),
            None
        );
        assert!(is_entry_new(
            flags(Some(true), Some(false)),
            true,
            Some(&seen)
        ));
        assert!(!is_entry_new(
            flags(Some(true), Some(true)),
            true,
            Some(&seen)
        ));
    }

    #[test]
    fn entry_new_without_flag_or_mark() {
        assert!(!is_entry_new(flags(None, None), true, None));
        assert!(is_entry_new(flags(Some(false), None), true, None));
        assert!(is_entry_new(
            flags(Some(false), None),
            false,
            Some(&mark(1.0, 2.0, None))
        ));
    }

    #[test]
    fn has_unseen_prefers_stored_count() {
        let marks = [mark(6.0, 5.0, None)];
        assert!(!has_unseen(None, marks.iter()));
        assert!(has_unseen(Some(1.0), marks.iter()));
        assert!(!has_unseen(Some(0.0), [mark(1.0, 2.0, None)].iter()));
    }

    #[test]
    fn channel_copy_on_first_change() {
        let entries = vec![flags(Some(true), None), flags(Some(true), None)];
        let ids = vec![Some("a".to_string()), Some("b".to_string())];
        let mut marks = HashMap::new();
        marks.insert("b".to_string(), mark(6.0, 5.0, None));
        assert_eq!(
            apply_to_channel(&entries, &entries, &[false, false], &marks, &ids, None),
            Some(vec![Some(true), Some(false)])
        );
        // Empty index on the shared scope: unchanged channel.
        assert_eq!(
            apply_to_channel(
                &entries,
                &entries,
                &[false, false],
                &HashMap::new(),
                &ids,
                None
            ),
            None
        );
        // No relevant mark: unchanged.
        let mut other = HashMap::new();
        other.insert("z".to_string(), mark(6.0, 5.0, None));
        assert_eq!(
            apply_to_channel(&entries, &entries, &[false, false], &other, &ids, None),
            None
        );
    }

    #[test]
    fn cache_and_selector_rules() {
        assert!(can_cache(true, true, false, false));
        assert!(!can_cache(false, true, true, true));
        assert!(!can_cache(true, false, false, false));
        assert!(selectors_stale(None, "videos", None));
        assert!(!selectors_stale(Some(("videos", None)), "videos", None));
        assert!(selectors_stale(Some(("videos", None)), "posts", None));
    }
}
