//! Port of the pure decisions in `src/renderer/store/modules/ai-slop-list.js`.
//! The retry-after-coming-online behaviour mirrors the store test in
//! `tests/unit/ai-slop-list.test.mjs`.
//!
//! Caller boundary: Vuex, fetching the lists, the cache in local
//! storage, `online`/`visibilitychange` listeners and error logging
//! stay with the caller. The list URLs, maximum age and cache keys come
//! from the `aiSlopList` helper (ported as `ai_slop_list`); the values
//! below mirror what this module imports from it.

use std::collections::HashSet;
use std::sync::OnceLock;

/// Where the blocked list is downloaded from.
pub const BLOCKED_URL: &str =
    "https://raw.githubusercontent.com/Override92/AiSList/main/AiSList/aislist_blocklist_channelids.txt";
/// Where the warned list is downloaded from.
pub const WARNED_URL: &str =
    "https://raw.githubusercontent.com/Override92/AiSList/main/AiSList/aislist_warnlist_channelids.txt";
/// A downloaded list is fresh for a day.
pub const MAX_AGE_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;
/// Each list download times out after 30 seconds.
pub const FETCH_TIMEOUT_MS: u64 = 30_000;

fn empty_set() -> &'static HashSet<String> {
    static EMPTY: OnceLock<HashSet<String>> = OnceLock::new();
    EMPTY.get_or_init(HashSet::new)
}

/// The store module's state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiSlopListState {
    blocked: HashSet<String>,
    warned: HashSet<String>,
    /// When the lists were fetched; `None` mirrors `null`.
    pub fetched_at: Option<f64>,
    pub load_failed: bool,
}

impl AiSlopListState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Blocked channels, or the shared empty set while the list is
    /// disabled in settings.
    pub fn blocked_channels(&self, enabled: bool) -> &HashSet<String> {
        if enabled {
            &self.blocked
        } else {
            empty_set()
        }
    }

    /// Warned channels, likewise gated on the setting.
    pub fn warned_channels(&self, enabled: bool) -> &HashSet<String> {
        if enabled {
            &self.warned
        } else {
            empty_set()
        }
    }

    /// `setAiSlopListEntries`: duplicates collapse into the sets, and a
    /// successful set clears the failure flag.
    pub fn set_entries(&mut self, fetched_at: Option<f64>, blocked: &[String], warned: &[String]) {
        self.blocked = blocked.iter().cloned().collect();
        self.warned = warned.iter().cloned().collect();
        self.fetched_at = fetched_at;
        self.load_failed = false;
    }

    /// `setAiSlopListLoadFailed`.
    pub fn set_load_failed(&mut self, value: bool) {
        self.load_failed = value;
    }

    /// `clearAiSlopList`'s commit; removing the cache is the caller's.
    pub fn clear(&mut self) {
        self.set_entries(None, &[], &[]);
    }
}

/// What `loadAiSlopList` decides before any download starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadDecision {
    /// Download both lists now.
    StartDownload,
    /// A download is already pending; return it.
    WaitPending,
    /// The list is still fresh; do nothing.
    Fresh,
}

/// The load decision. `cached_fetched_at` is the cached list's fetch
/// time when the caller found one in storage: it is committed first
/// (the returned flag says so) when nothing has been fetched yet, and
/// its age then decides freshness. A pending download wins over
/// freshness, as in the source's single early return.
pub fn load_decision(
    state: &AiSlopListState,
    cached_fetched_at: Option<f64>,
    pending: bool,
    now_ms: f64,
) -> (bool, LoadDecision) {
    let commit_cached = state.fetched_at.is_none() && cached_fetched_at.is_some();
    let fetched_at = state.fetched_at.or(cached_fetched_at);
    let decision = if pending {
        LoadDecision::WaitPending
    } else if fetched_at.is_some_and(|fetched_at| now_ms - fetched_at < MAX_AGE_MS) {
        LoadDecision::Fresh
    } else {
        LoadDecision::StartDownload
    };
    (commit_cached, decision)
}

/// What the `online`/`visibilitychange` refresh listener does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshDecision {
    /// Disabled or hidden: nothing.
    Ignore,
    /// A download that started before the connection came back may
    /// still fail, so retry once it settles.
    RetryAfterPending,
    /// Dispatch `loadAiSlopList` now (which itself returns early while
    /// the list is fresh).
    DispatchLoad,
}

pub fn refresh_decision(enabled: bool, hidden: bool, pending: bool) -> RefreshDecision {
    if !enabled || hidden {
        RefreshDecision::Ignore
    } else if pending {
        RefreshDecision::RetryAfterPending
    } else {
        RefreshDecision::DispatchLoad
    }
}

/// How a settled download ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FinishOutcome {
    /// Commit the lists and save them to the cache. False when the
    /// download failed, or when the list was disabled while it was
    /// downloading.
    pub commit: bool,
    /// Dispatch `loadAiSlopList` again because a refresh arrived while
    /// this download was pending and the app is enabled and visible.
    pub retry: bool,
}

pub fn finish_download(
    succeeded: bool,
    enabled: bool,
    hidden: bool,
    refresh_after_pending: bool,
) -> FinishOutcome {
    FinishOutcome {
        commit: succeeded && enabled,
        retry: refresh_after_pending && enabled && !hidden,
    }
}

/// The error a non-OK list response throws.
pub fn fetch_error_message(url: &str, status: u16) -> String {
    format!("{url} returned HTTP {status}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn getters_are_gated_on_the_setting() {
        let mut state = AiSlopListState::new();
        assert!(state.blocked_channels(true).is_empty());
        state.set_entries(
            Some(123.0),
            &strings(&["UCa", "UCa", "UCb"]),
            &strings(&["UCc"]),
        );
        assert_eq!(state.blocked_channels(true).len(), 2);
        assert!(state.blocked_channels(true).contains("UCa"));
        assert!(state.warned_channels(true).contains("UCc"));
        assert!(state.blocked_channels(false).is_empty());
        assert!(state.warned_channels(false).is_empty());
        assert_eq!(state.fetched_at, Some(123.0));
    }

    #[test]
    fn setting_entries_and_clearing_reset_the_failure_flag() {
        let mut state = AiSlopListState::new();
        state.set_load_failed(true);
        state.set_entries(Some(1.0), &strings(&["UCa"]), &[]);
        assert!(!state.load_failed);
        state.set_load_failed(true);
        state.clear();
        assert_eq!(state, AiSlopListState::new());
    }

    #[test]
    fn fresh_lists_do_not_download_again() {
        let mut state = AiSlopListState::new();
        state.set_entries(Some(1_000.0), &[], &[]);
        let just_fresh = 1_000.0 + MAX_AGE_MS - 1.0;
        assert_eq!(
            load_decision(&state, None, false, just_fresh),
            (false, LoadDecision::Fresh)
        );
        // Exactly at the maximum age the list is stale: the check is `<`.
        let exactly_stale = 1_000.0 + MAX_AGE_MS;
        assert_eq!(
            load_decision(&state, None, false, exactly_stale),
            (false, LoadDecision::StartDownload)
        );
        // A fetch time in the future has a negative age, so it is fresh.
        assert_eq!(
            load_decision(&state, None, false, 0.0),
            (false, LoadDecision::Fresh)
        );
    }

    #[test]
    fn cached_lists_commit_first_and_then_decide_freshness() {
        let state = AiSlopListState::new();
        assert_eq!(
            load_decision(&state, Some(1_000.0), false, 2_000.0),
            (true, LoadDecision::Fresh)
        );
        assert_eq!(
            load_decision(&state, Some(1_000.0), false, 1_000.0 + MAX_AGE_MS),
            (true, LoadDecision::StartDownload)
        );
        assert_eq!(
            load_decision(&state, None, false, 2_000.0),
            (false, LoadDecision::StartDownload)
        );
        // Once fetched, the cache is not consulted again.
        let mut fetched = AiSlopListState::new();
        fetched.set_entries(Some(1_000.0), &[], &[]);
        assert_eq!(
            load_decision(&fetched, Some(9_999.0), false, 2_000.0),
            (false, LoadDecision::Fresh)
        );
    }

    #[test]
    fn a_pending_download_is_returned_instead_of_starting_another() {
        let state = AiSlopListState::new();
        assert_eq!(
            load_decision(&state, None, true, 0.0),
            (false, LoadDecision::WaitPending)
        );
        let mut fresh = AiSlopListState::new();
        fresh.set_entries(Some(1_000.0), &[], &[]);
        assert_eq!(
            load_decision(&fresh, None, true, 2_000.0),
            (false, LoadDecision::WaitPending)
        );
    }

    #[test]
    fn refresh_only_acts_when_enabled_and_visible() {
        assert_eq!(
            refresh_decision(false, false, false),
            RefreshDecision::Ignore
        );
        assert_eq!(refresh_decision(true, true, true), RefreshDecision::Ignore);
        assert_eq!(
            refresh_decision(true, false, true),
            RefreshDecision::RetryAfterPending
        );
        assert_eq!(
            refresh_decision(true, false, false),
            RefreshDecision::DispatchLoad
        );
    }

    #[test]
    fn finishing_commits_only_enabled_successes_and_retries_when_asked() {
        assert_eq!(
            finish_download(true, true, false, false),
            FinishOutcome {
                commit: true,
                retry: false
            }
        );
        // Disabled while downloading: the result is dropped.
        assert_eq!(
            finish_download(true, false, false, true),
            FinishOutcome {
                commit: false,
                retry: false
            }
        );
        // A failed download that a refresh waited on retries at once,
        // unless the app is hidden, which retries when shown again.
        assert_eq!(
            finish_download(false, true, false, true),
            FinishOutcome {
                commit: false,
                retry: true
            }
        );
        assert_eq!(
            finish_download(false, true, true, true),
            FinishOutcome {
                commit: false,
                retry: false
            }
        );
    }

    #[test]
    fn fetch_errors_name_the_url_and_status() {
        assert_eq!(
            fetch_error_message(BLOCKED_URL, 404),
            format!("{BLOCKED_URL} returned HTTP 404")
        );
    }
}
