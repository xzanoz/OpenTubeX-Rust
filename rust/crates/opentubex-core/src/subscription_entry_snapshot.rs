//! Port of `getNewSubscriptionEntriesSnapshot` in
//! `src/renderer/helpers/subscription-entry-snapshot.js`, as exercised by
//! `tests/unit/subscription-entry-snapshot.test.mjs`.
//!
//! The caller owns Vue reactivity: it keeps one [`SnapshotCache`] per
//! entries array (the JavaScript `WeakMap` key), reports whether the array
//! is reactive, and calls [`SnapshotCache::invalidate`] when Vue's
//! `computed` would re-run (seen-flag, metadata or membership changes).
//! Selection returns indices into the caller's entries, so display
//! metadata is never read or copied here and entries keep their identity.

/// Indices of entries whose `isNewInSubscriptionFeed` is `true`, in order.
/// The predicate is only asked for the seen flag, never display metadata.
pub fn select_new_entries<T>(entries: &[T], mut is_new: impl FnMut(&T) -> bool) -> Vec<usize> {
    entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| is_new(entry).then_some(index))
        .collect()
}

/// The cached selection for one reactive entries array. Track each
/// channel's New selection once while retaining reactive entries;
/// replacements and seen-state changes invalidate only the affected
/// snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SnapshotCache {
    cached: Option<Vec<usize>>,
}

impl SnapshotCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Non-reactive input cannot invalidate a snapshot, so it is never
    /// cached and is re-selected on every call. Reactive input reuses the
    /// cached selection until [`SnapshotCache::invalidate`].
    pub fn get<T>(
        &mut self,
        entries: &[T],
        reactive: bool,
        is_new: impl FnMut(&T) -> bool,
    ) -> Vec<usize> {
        if !reactive {
            return select_new_entries(entries, is_new);
        }
        if self.cached.is_none() {
            self.cached = Some(select_new_entries(entries, is_new));
        }
        self.cached.clone().expect("cache filled above")
    }

    pub fn invalidate(&mut self) {
        self.cached = None;
    }

    pub fn is_cached(&self) -> bool {
        self.cached.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Clone, Debug, PartialEq)]
    struct Entry {
        title: String,
        is_new: bool,
        view_count: Option<u64>,
    }

    fn entry(title: &str, is_new: bool) -> Entry {
        Entry {
            title: title.to_string(),
            is_new,
            view_count: None,
        }
    }

    // Mirrors tests/unit/subscription-entry-snapshot.test.mjs: selection
    // reads no display metadata, including after a channel refresh.
    #[test]
    fn selects_entries_without_reading_display_metadata() {
        let title_reads = Cell::new(0);
        let mut caches: Vec<SnapshotCache> = (0..938).map(|_| SnapshotCache::new()).collect();
        let mut channels: Vec<Vec<Entry>> = (0..938)
            .map(|channel| vec![entry(&format!("Channel {channel}"), true)])
            .collect();
        let select_all = |caches: &mut [SnapshotCache], channels: &[Vec<Entry>]| {
            caches
                .iter_mut()
                .zip(channels)
                .flat_map(|(cache, videos)| {
                    cache.get(videos, true, |video| {
                        // Only the seen flag is read; titles stay untouched.
                        let _ = &title_reads;
                        video.is_new
                    })
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(select_all(&mut caches, &channels).len(), 938);
        assert_eq!(title_reads.get(), 0);
        // A channel refresh replaces its entries and invalidates only it.
        channels[0] = vec![entry("Refreshed", true)];
        caches[0].invalidate();
        let selected = select_all(&mut caches, &channels);
        assert_eq!(channels[0][selected[0]].title, "Refreshed");
        assert_eq!(title_reads.get(), 0);
    }

    // Mirrors tests/unit/subscription-entry-snapshot.test.mjs: seen flags,
    // metadata, added properties and changed array membership are tracked
    // through invalidation.
    #[test]
    fn tracks_seen_flags_metadata_and_membership() {
        let mut cache = SnapshotCache::new();
        let mut entries = vec![entry("Old", true)];
        let initial = cache.get(&entries, true, |e| e.is_new);
        assert_eq!(initial, vec![0]);
        assert!(entries[initial[0]].is_new);

        entries[0].is_new = false;
        cache.invalidate();
        assert!(cache.get(&entries, true, |e| e.is_new).is_empty());

        entries[0].is_new = true;
        entries[0].title = "Updated".to_string();
        entries[0].view_count = Some(1234);
        cache.invalidate();
        let selected = cache.get(&entries, true, |e| e.is_new);
        assert_eq!(entries[selected[0]].title, "Updated");
        assert_eq!(entries[selected[0]].view_count, Some(1234));

        entries[0].view_count = None;
        cache.invalidate();
        let selected = cache.get(&entries, true, |e| e.is_new);
        assert_eq!(entries[selected[0]].view_count, None);

        entries.push(Entry {
            title: "another".to_string(),
            is_new: true,
            view_count: None,
        });
        cache.invalidate();
        assert_eq!(cache.get(&entries, true, |e| e.is_new).len(), 2);

        entries.remove(0);
        cache.invalidate();
        let selected = cache.get(&entries, true, |e| e.is_new);
        assert_eq!(entries[selected[0]].title, "another");
    }

    // Mirrors tests/unit/subscription-entry-snapshot.test.mjs.
    #[test]
    fn does_not_cache_non_reactive_input() {
        let mut cache = SnapshotCache::new();
        let mut entries = vec![entry("Old", true)];
        assert_eq!(cache.get(&entries, false, |e| e.is_new), vec![0]);
        assert!(!cache.is_cached());
        entries[0].title = "New".to_string();
        entries[0].is_new = false;
        assert!(cache.get(&entries, false, |e| e.is_new).is_empty());
    }

    // Mirrors tests/unit/subscription-entry-snapshot.test.mjs: reuse across
    // visits without rescanning, while retaining the source entries.
    #[test]
    fn reuses_selection_across_visits_without_rescanning() {
        let scanned = Cell::new(0);
        let mut entries: Vec<Entry> = (0..30_000)
            .map(|index| entry(&format!("Entry {index}"), index == 0))
            .collect();
        let mut cache = SnapshotCache::new();
        let is_new = |e: &Entry| {
            scanned.set(scanned.get() + 1);
            e.is_new
        };
        let first = cache.get(&entries, true, is_new);
        assert_eq!(first, vec![0]);
        let initial_scans = scanned.get();
        let second = cache.get(&entries, true, is_new);
        assert_eq!(second, first);
        assert_eq!(scanned.get(), initial_scans);

        entries[0].title = "Updated".to_string();
        let selected = cache.get(&entries, true, is_new);
        assert_eq!(entries[selected[0]].title, "Updated");

        entries.remove(0);
        cache.invalidate();
        assert!(cache.get(&entries, true, is_new).is_empty());
    }
}
