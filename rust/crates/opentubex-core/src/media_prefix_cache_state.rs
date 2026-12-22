//! The media-prefix cache's bookkeeping, ported from
//! `src/renderer/helpers/player/mediaPrefixCache.js`: LRU entry order
//! (`getOrCreateEntry`), eviction (`evictCacheIfNeeded`), range
//! waiters (`notifyRangeWaiters` / `waitForRangeBytes`), and the
//! intent/upcoming prefetch generations (`setMediaIntentVideo`,
//! `adoptUpcomingPrefetch`, `clearMediaPrefixCache`).
//!
//! Caller boundary: fetching, aborting controllers, and holding the
//! cached bytes stay with the caller, which executes the removals and
//! aborts planned here and reports each entry's received bytes and
//! range states. Times are the caller's clock in milliseconds. There
//! is no direct JavaScript unit test for this bookkeeping, so the
//! tests follow the source branches.

/// How long an entry may sit unused before eviction drops it.
pub const CACHE_TTL_MS: i64 = 10 * 60 * 1000;
/// The error a failed range rejects its waiters with.
pub const PREFETCH_FAILED: &str = "Prefetch failed";

/// The cache's byte budget: smaller on Capacitor.
pub fn max_cache_bytes(is_capacitor: bool) -> u64 {
    if is_capacitor {
        12 * 1024 * 1024
    } else {
        24 * 1024 * 1024
    }
}

/// One cached range's state, as far as eviction and waiters read it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RangeState {
    pub done: bool,
    pub failed: bool,
    pub received_bytes: u64,
}

/// One stream-cache entry, in the cache map's insertion order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheEntry {
    pub key: String,
    pub last_used_at: i64,
    pub ranges: Vec<RangeState>,
}

impl CacheEntry {
    /// Bytes this entry holds against the budget.
    pub fn received_bytes(&self) -> u64 {
        self.ranges.iter().map(|range| range.received_bytes).sum()
    }

    fn is_streaming(&self) -> bool {
        self.ranges.iter().any(|range| !range.done && !range.failed)
    }
}

/// The entry for `key`, created when missing. A hit moves to the end
/// of the order, as the source's delete-and-set does, so eviction
/// walks least recently used first. Returns its index.
pub fn get_or_create_entry(entries: &mut Vec<CacheEntry>, key: &str, now: i64) -> usize {
    if let Some(index) = entries.iter().position(|entry| entry.key == key) {
        let mut entry = entries.remove(index);
        entry.last_used_at = now;
        entries.push(entry);
        entries.len() - 1
    } else {
        entries.push(CacheEntry {
            key: key.to_string(),
            last_used_at: now,
            ranges: Vec::new(),
        });
        entries.len() - 1
    }
}

/// The keys `evictCacheIfNeeded` removes, in removal order: entries
/// past the TTL first, then, while over budget, entries that are not
/// actively streaming, then any entry left. The protected key is
/// never removed. `total_cached_bytes` is the caller's running total,
/// which each removal here lowers by the entry's received bytes.
pub fn eviction_plan(
    entries: &[CacheEntry],
    total_cached_bytes: u64,
    max_bytes: u64,
    now: i64,
    protected_key: Option<&str>,
) -> Vec<String> {
    let mut removed: Vec<String> = Vec::new();
    let mut total = total_cached_bytes;
    let remove = |entry: &CacheEntry, removed: &mut Vec<String>, total: &mut u64| {
        removed.push(entry.key.clone());
        *total = total.saturating_sub(entry.received_bytes());
    };

    for entry in entries {
        if now - entry.last_used_at > CACHE_TTL_MS && Some(entry.key.as_str()) != protected_key {
            remove(entry, &mut removed, &mut total);
        }
    }
    for pass in 0..2 {
        for entry in entries {
            if total <= max_bytes {
                break;
            }
            if removed.contains(&entry.key) || Some(entry.key.as_str()) == protected_key {
                continue;
            }
            // Prefer not evicting an entry that is actively
            // streaming right now; the second pass takes those too.
            if pass == 0 && entry.is_streaming() {
                continue;
            }
            remove(entry, &mut removed, &mut total);
        }
    }
    removed
}

/// What happens to one range waiter when the range changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaiterOutcome {
    Resolve,
    Reject,
    Remain,
}

/// `notifyRangeWaiters`: a failed range rejects everyone, a finished
/// range or enough received bytes resolves, the rest keep waiting.
pub fn notify_range_waiters(range: &RangeState, need_bytes: &[u64]) -> Vec<WaiterOutcome> {
    need_bytes
        .iter()
        .map(|need| {
            if range.failed {
                WaiterOutcome::Reject
            } else if range.done || range.received_bytes >= *need {
                WaiterOutcome::Resolve
            } else {
                WaiterOutcome::Remain
            }
        })
        .collect()
}

/// Whether waiting for `need_bytes` settles at once, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeWait {
    Resolve,
    Reject,
    Wait,
}

pub fn wait_for_range_bytes(range: &RangeState, need_bytes: u64) -> RangeWait {
    if range.failed {
        RangeWait::Reject
    } else if range.done || range.received_bytes >= need_bytes {
        RangeWait::Resolve
    } else {
        RangeWait::Wait
    }
}

/// The intent and upcoming prefetch groups and their generations. A
/// newer prefetch of the same kind, or a cleared cache, supersedes
/// one still picking its formats; a response requested before the
/// cache was cleared must not fill it again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrefetchState {
    /// Video ID of the intent prefetch group, when one is active.
    pub intent: Option<String>,
    /// Video ID of the upcoming prefetch group, when one is active.
    pub upcoming: Option<String>,
    pub intent_generation: u64,
    pub upcoming_generation: u64,
    pub cache_generation: u64,
}

impl PrefetchState {
    /// Records the video the viewer opens, which also stops
    /// prefetching the one they left. Returns the video ID whose
    /// prefetch group the caller must abort, if any.
    pub fn set_media_intent_video(&mut self, video_id: &str) -> Option<String> {
        if self.intent.as_deref() == Some(video_id) {
            return None;
        }
        let aborted = self.intent.take();
        self.intent_generation += 1;
        self.adopt_upcoming_prefetch(video_id);
        aborted
    }

    /// Makes the prefetch of the upcoming video the one of the opened
    /// video when they match, so opening another one later aborts its
    /// requests too.
    fn adopt_upcoming_prefetch(&mut self, video_id: &str) {
        if self.upcoming.as_deref() != Some(video_id) {
            return;
        }
        self.intent = self.upcoming.take();
    }

    /// Clears all cached media bytes and aborts in-flight prefetches:
    /// every generation moves on, and the caller aborts the returned
    /// groups (intent first, then upcoming) and drops every entry.
    pub fn clear(&mut self) -> Vec<String> {
        self.cache_generation += 1;
        self.intent_generation += 1;
        self.upcoming_generation += 1;
        let mut aborted = Vec::new();
        if let Some(intent) = self.intent.take() {
            aborted.push(intent);
        }
        if let Some(upcoming) = self.upcoming.take() {
            aborted.push(upcoming);
        }
        aborted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str, last_used_at: i64, bytes: u64, streaming: bool) -> CacheEntry {
        CacheEntry {
            key: key.to_string(),
            last_used_at,
            ranges: vec![RangeState {
                done: !streaming,
                failed: false,
                received_bytes: bytes,
            }],
        }
    }

    #[test]
    fn budget_is_smaller_on_capacitor() {
        assert_eq!(max_cache_bytes(true), 12 * 1024 * 1024);
        assert_eq!(max_cache_bytes(false), 24 * 1024 * 1024);
    }

    #[test]
    fn touching_an_entry_moves_it_to_the_end() {
        let mut entries = vec![entry("a", 0, 0, false), entry("b", 0, 0, false)];
        assert_eq!(get_or_create_entry(&mut entries, "a", 100), 1);
        assert_eq!(entries[0].key, "b");
        assert_eq!(entries[1].last_used_at, 100);
        assert_eq!(get_or_create_entry(&mut entries, "c", 200), 2);
        assert_eq!(entries[2].key, "c");
        assert!(entries[2].ranges.is_empty());
    }

    #[test]
    fn eviction_drops_expired_entries_first() {
        let entries = vec![
            entry("old", -1, 10, false),
            entry("fresh", CACHE_TTL_MS, 10, false),
            entry("protected-old", -1, 10, false),
        ];
        // Exactly at the TTL is not past it.
        assert_eq!(
            eviction_plan(&entries, 30, 1_000, CACHE_TTL_MS, Some("protected-old")),
            ["old"]
        );
        assert_eq!(
            eviction_plan(&entries, 30, 1_000, CACHE_TTL_MS + 1, None),
            ["old", "protected-old"]
        );
    }

    #[test]
    fn eviction_spares_streaming_entries_until_it_must() {
        let entries = vec![
            entry("streaming", 0, 60, true),
            entry("idle", 0, 60, false),
            entry("protected", 0, 60, false),
        ];
        // Dropping the idle entry alone gets under budget.
        assert_eq!(
            eviction_plan(&entries, 180, 120, 0, Some("protected")),
            ["idle"]
        );
        // A tighter budget takes the streaming entry in the next pass.
        assert_eq!(
            eviction_plan(&entries, 180, 60, 0, Some("protected")),
            ["idle", "streaming"]
        );
        // Under budget already: nothing goes, TTL aside.
        assert!(eviction_plan(&entries, 60, 60, 0, None).is_empty());
    }

    #[test]
    fn waiters_resolve_reject_or_remain() {
        let needs = [10, 50, 100];
        let partial = RangeState {
            done: false,
            failed: false,
            received_bytes: 50,
        };
        assert_eq!(
            notify_range_waiters(&partial, &needs),
            [
                WaiterOutcome::Resolve,
                WaiterOutcome::Resolve,
                WaiterOutcome::Remain
            ]
        );
        let done = RangeState {
            done: true,
            ..partial
        };
        assert_eq!(
            notify_range_waiters(&done, &needs),
            [WaiterOutcome::Resolve; 3]
        );
        let failed = RangeState {
            failed: true,
            ..done
        };
        assert_eq!(
            notify_range_waiters(&failed, &needs),
            [WaiterOutcome::Reject; 3]
        );
        assert!(notify_range_waiters(&failed, &[]).is_empty());

        assert_eq!(wait_for_range_bytes(&partial, 50), RangeWait::Resolve);
        assert_eq!(wait_for_range_bytes(&partial, 51), RangeWait::Wait);
        assert_eq!(wait_for_range_bytes(&done, 10_000), RangeWait::Resolve);
        assert_eq!(wait_for_range_bytes(&failed, 0), RangeWait::Reject);
    }

    #[test]
    fn intent_switch_aborts_and_adopts() {
        let mut state = PrefetchState {
            intent: Some("a".to_string()),
            upcoming: Some("b".to_string()),
            ..Default::default()
        };
        // Opening the same video changes nothing.
        assert_eq!(state.set_media_intent_video("a"), None);
        assert_eq!(state.intent_generation, 0);
        // Opening the upcoming video aborts the old intent and adopts it.
        assert_eq!(state.set_media_intent_video("b"), Some("a".to_string()));
        assert_eq!(state.intent.as_deref(), Some("b"));
        assert_eq!(state.upcoming, None);
        assert_eq!(state.intent_generation, 1);
        // Opening a third video aborts the adopted group.
        assert_eq!(state.set_media_intent_video("c"), Some("b".to_string()));
        assert_eq!(state.intent, None);
        assert_eq!(state.intent_generation, 2);
    }

    #[test]
    fn clear_bumps_every_generation_and_aborts_both() {
        let mut state = PrefetchState {
            intent: Some("a".to_string()),
            upcoming: Some("b".to_string()),
            intent_generation: 3,
            upcoming_generation: 4,
            cache_generation: 5,
        };
        assert_eq!(state.clear(), ["a", "b"]);
        assert_eq!(state.intent, None);
        assert_eq!(state.upcoming, None);
        assert_eq!(
            (
                state.intent_generation,
                state.upcoming_generation,
                state.cache_generation
            ),
            (4, 5, 6)
        );
        assert!(state.clear().is_empty());
    }
}
