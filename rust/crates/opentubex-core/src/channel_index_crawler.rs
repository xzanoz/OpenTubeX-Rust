//! Pure scheduling and page-walk parts of
//! `src/renderer/helpers/channelIndexCrawler.js`.
//!
//! Caller boundary: requests, timers, locks, and the datastore stay with
//! the caller. Times are JS milliseconds as `f64`; a page is handed over as
//! its items' IDs (`None` for an item without an ID, as
//! `channelIndexItemId` returns null for those).

use std::collections::HashSet;

pub const LOCK_NAME: &str = "opentubex-channel-index-crawler";
pub const REQUEST_PAUSE_MS: f64 = 3000.0;
pub const CHANNEL_PAUSE_MS: f64 = 10_000.0;
pub const START_DELAY_MS: f64 = 60_000.0;
pub const REQUEST_TIMEOUT_MS: f64 = 60_000.0;
pub const SAVE_EVERY_ITEMS: usize = 300;
pub const SAVE_EVERY_MS: f64 = 15.0 * 60.0 * 1000.0;
pub const MAX_STALE_PAGES: usize = 3;
pub const RECRAWL_INTERVAL_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;
pub const FAILED_RETRY_MS: f64 = 6.0 * 60.0 * 60.0 * 1000.0;
pub const MAX_IDLE_MS: f64 = 60.0 * 60.0 * 1000.0;
pub const PLAYLIST_REFRESH_MS: f64 = 30.0 * 24.0 * 60.0 * 60.0 * 1000.0;
pub const TABS: [&str; 5] = ["videos", "shorts", "live", "playlists", "community"];

/// The error a request that takes too long fails with.
pub fn request_timeout_message() -> String {
    format!("No response within {} seconds", REQUEST_TIMEOUT_MS / 1000.0)
}

/// /^UC[\w-]{22}$/ — JS `\w` is ASCII letters, digits, and underscore.
pub fn is_channel_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 24
        && &bytes[..2] == b"UC"
        && bytes[2..]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
}

/// `indexedSubscriptionIds`: deduplicated, first occurrence wins, and only
/// real channel IDs are indexed.
pub fn indexed_subscription_ids(ids: &[&str]) -> Vec<String> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for id in ids {
        if seen.insert(id) && is_channel_id(id) {
            out.push(id.to_string());
        }
    }
    out
}

/// One channel's crawl state, as the datastore records it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CrawlState {
    pub crawled_at: Option<f64>,
    pub crawl_failed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NextChannel {
    pub channel_id: Option<String>,
    pub wait_ms: f64,
}

/// `nextChannelToIndex`: never-indexed first, then the one indexed longest
/// ago; a failed crawl retries sooner. Ties keep the earlier channel.
/// `states` is parallel to `channel_ids`, `None` for no recorded state.
pub fn next_channel_to_index(
    channel_ids: &[&str],
    states: &[Option<CrawlState>],
    now: f64,
) -> NextChannel {
    let mut next: Option<&str> = None;
    let mut next_due = f64::INFINITY;
    for (index, channel_id) in channel_ids.iter().enumerate() {
        let state = states.get(index).copied().flatten();
        let due = match state.and_then(|state| state.crawled_at) {
            Some(crawled_at) => {
                crawled_at
                    + if state.is_some_and(|state| state.crawl_failed) {
                        FAILED_RETRY_MS
                    } else {
                        RECRAWL_INTERVAL_MS
                    }
            }
            None => 0.0,
        };
        if due < next_due {
            next = Some(channel_id);
            next_due = due;
        }
    }
    match next {
        None => NextChannel {
            channel_id: None,
            wait_ms: MAX_IDLE_MS,
        },
        Some(channel_id) if next_due <= now => NextChannel {
            channel_id: Some(channel_id.to_string()),
            wait_ms: 0.0,
        },
        Some(_) => NextChannel {
            channel_id: None,
            wait_ms: (next_due - now).min(MAX_IDLE_MS),
        },
    }
}

/// The outcome of feeding one page to a tab walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageOutcome {
    /// Items on this page that were new to the walk.
    pub added: usize,
    /// The page had no continuation.
    pub complete: bool,
    /// The walk stops after this page.
    pub done: bool,
    /// How many unsaved items the caller must save now (0 for no save).
    /// The walk has already counted them as saved.
    pub save_count: usize,
    /// The `complete` flag to pass to that save.
    pub save_complete: bool,
}

/// The state of `walkChannelIndexTab` between pages.
#[derive(Clone, Debug)]
pub struct TabWalk {
    was_complete: bool,
    seen: HashSet<String>,
    item_ids: Vec<String>,
    unsaved: usize,
    saved_count: usize,
    saved_at: f64,
    stale_pages: usize,
}

impl TabWalk {
    pub fn new(was_complete: bool, started_at: f64) -> Self {
        TabWalk {
            was_complete,
            seen: HashSet::new(),
            item_ids: Vec::new(),
            unsaved: 0,
            saved_count: 0,
            saved_at: started_at,
            stale_pages: 0,
        }
    }

    /// Every new item the walk has collected, in page order.
    pub fn item_ids(&self) -> &[String] {
        &self.item_ids
    }

    pub fn unsaved_count(&self) -> usize {
        self.unsaved
    }

    /// Feed one page. `known` holds the tab's saved item IDs and `has_next`
    /// whether the page has a continuation. A tab that was complete before
    /// stops at the first page that only repeats saved items, and saves
    /// only then; an incomplete tab saves in growing batches so a stopped
    /// walk keeps what it loaded.
    pub fn process_page(
        &mut self,
        page_item_ids: &[Option<&str>],
        has_next: bool,
        known: &HashSet<&str>,
        now: f64,
    ) -> PageOutcome {
        let mut added = 0;
        for id in page_item_ids.iter().flatten() {
            if self.seen.insert(id.to_string()) {
                added += 1;
                self.item_ids.push(id.to_string());
                self.unsaved += 1;
            }
        }
        self.stale_pages = if added == 0 { self.stale_pages + 1 } else { 0 };
        let complete = !has_next;
        let done = complete
            || self.stale_pages >= MAX_STALE_PAGES
            || (self.was_complete
                && page_item_ids
                    .iter()
                    .all(|id| id.is_some_and(|id| known.contains(id))));
        let batch_due = !self.was_complete
            && (self.unsaved >= SAVE_EVERY_ITEMS.max(self.saved_count)
                || (self.unsaved > 0 && now - self.saved_at >= SAVE_EVERY_MS));
        let mut save_count = 0;
        if done || batch_due {
            save_count = self.unsaved;
            self.saved_count += self.unsaved;
            self.saved_at = now;
            self.unsaved = 0;
        }
        PageOutcome {
            added,
            complete,
            done,
            save_count,
            save_complete: complete,
        }
    }
}

/// Whether a playlist's videos need loading again: its listed count
/// changed since they were saved, or they were saved long ago. `counts` is
/// the saved `(complete, saved_at, listed_count)`; a missing or non-finite
/// listed count is `None`, as is a missing saved one.
pub fn playlist_needs_refresh(
    counts: Option<(bool, f64, Option<f64>)>,
    listed_count: Option<f64>,
    now: f64,
) -> bool {
    let current = counts
        .is_some_and(|(complete, saved_at, _)| complete && now - saved_at < PLAYLIST_REFRESH_MS);
    if current {
        let saved_listed = counts.and_then(|(_, _, listed)| listed);
        if listed_count.is_none() || saved_listed == listed_count {
            return false;
        }
    }
    true
}

/// A tab counts as previously complete except playlists, since adding
/// videos to one doesn't move it up the tab.
pub fn tab_was_complete(tab: &str, complete_flags: &[(&str, bool)]) -> bool {
    tab != "playlists"
        && complete_flags
            .iter()
            .any(|(name, complete)| *name == tab && *complete)
}

/// The local API's tab list for a channel, from its `has_*` flags.
pub fn local_channel_tabs(
    has_about: bool,
    has_videos: bool,
    has_shorts: bool,
    has_live_streams: bool,
    has_playlists: bool,
    has_community: bool,
) -> Vec<&'static str> {
    let flags = [
        (has_about, "about"),
        (has_videos, "videos"),
        (has_shorts, "shorts"),
        (has_live_streams, "live"),
        (has_playlists, "playlists"),
        (has_community, "community"),
    ];
    flags
        .into_iter()
        .filter(|(has, _)| *has)
        .map(|(_, name)| name)
        .collect()
}

/// A protocol-relative thumbnail address gets its scheme.
pub fn fix_thumbnail_url(url: Option<&str>) -> Option<String> {
    url.map(|url| {
        if url.starts_with("//") {
            format!("https:{url}")
        } else {
            url.to_string()
        }
    })
}

/// A parsed subscriber count; NaN (unparsable) becomes null.
pub fn subscriber_count(parsed: Option<f64>) -> Option<f64> {
    parsed.filter(|count| !count.is_nan())
}

/// The Invidious channel's joined date: seconds to milliseconds, 0 when
/// absent (the JS `info.joined ? info.joined * 1000 : 0`).
pub fn joined_ms(joined_seconds: Option<f64>) -> f64 {
    match joined_seconds {
        Some(seconds) if seconds != 0.0 && !seconds.is_nan() => seconds * 1000.0,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID_A: &str = "UCaaaaaaaaaaaaaaaaaaaaaa";
    const ID_B: &str = "UCbbbbbbbbbbbbbbbbbbbbbb";
    const ID_C: &str = "UCcccccccccccccccccccccc";

    #[test]
    fn channel_id_shape() {
        assert!(is_channel_id(ID_A));
        assert!(is_channel_id("UCa_b-c0123456789ABCDEFG"));
        assert!(!is_channel_id("UCshort"));
        assert!(!is_channel_id("UCaaaaaaaaaaaaaaaaaaaaaaa"));
        assert!(!is_channel_id("ucaaaaaaaaaaaaaaaaaaaaaa"));
        assert!(!is_channel_id("UCaaaaaaaaaaaaaaaaaaaaa!"));
        assert_eq!(
            indexed_subscription_ids(&[ID_B, "nope", ID_A, ID_B]),
            vec![ID_B.to_string(), ID_A.to_string()]
        );
        assert!(indexed_subscription_ids(&[]).is_empty());
    }

    #[test]
    fn next_channel_scheduling() {
        let now = 100.0 * RECRAWL_INTERVAL_MS;
        // Never indexed wins over long-ago indexed.
        let states = [
            Some(CrawlState {
                crawled_at: Some(0.0),
                crawl_failed: false,
            }),
            None,
        ];
        let next = next_channel_to_index(&[ID_A, ID_B], &states, now);
        assert_eq!(next.channel_id.as_deref(), Some(ID_B));
        assert_eq!(next.wait_ms, 0.0);

        // A failed crawl is due after the shorter retry interval.
        let states = [
            Some(CrawlState {
                crawled_at: Some(now - FAILED_RETRY_MS),
                crawl_failed: true,
            }),
            Some(CrawlState {
                crawled_at: Some(now - FAILED_RETRY_MS),
                crawl_failed: false,
            }),
        ];
        let next = next_channel_to_index(&[ID_A, ID_B], &states, now);
        assert_eq!(next.channel_id.as_deref(), Some(ID_A));

        // Nothing due: wait for the earliest, capped at the idle maximum.
        let states = [Some(CrawlState {
            crawled_at: Some(now),
            crawl_failed: false,
        })];
        let next = next_channel_to_index(&[ID_A], &states, now);
        assert_eq!(next.channel_id, None);
        assert_eq!(next.wait_ms, MAX_IDLE_MS);

        let states = [Some(CrawlState {
            crawled_at: Some(now - RECRAWL_INTERVAL_MS + 5000.0),
            crawl_failed: false,
        })];
        let next = next_channel_to_index(&[ID_A], &states, now);
        assert_eq!(next.wait_ms, 5000.0);

        // No channels at all, and a state without a crawl time.
        let next = next_channel_to_index(&[], &[], now);
        assert_eq!(next.channel_id, None);
        assert_eq!(next.wait_ms, MAX_IDLE_MS);
        let next = next_channel_to_index(&[ID_C], &[Some(CrawlState::default())], now);
        assert_eq!(next.channel_id.as_deref(), Some(ID_C));
    }

    #[test]
    fn walk_incomplete_tab_batches_saves() {
        let known: HashSet<&str> = HashSet::new();
        let mut walk = TabWalk::new(false, 0.0);
        let page: Vec<Option<&str>> = (0..200).map(|_| Some("x")).collect();
        // Duplicates and ID-less items are skipped.
        let outcome = walk.process_page(&page, true, &known, 0.0);
        assert_eq!(outcome.added, 1);
        assert!(!outcome.done);
        assert_eq!(outcome.save_count, 0);

        let ids: Vec<String> = (0..299).map(|i| format!("v{i}")).collect();
        let page: Vec<Option<&str>> = ids.iter().map(|id| Some(id.as_str())).collect();
        let outcome = walk.process_page(&page, true, &known, 0.0);
        assert_eq!(outcome.added, 299);
        // 300 unsaved reaches the first batch size.
        assert_eq!(outcome.save_count, 300);
        assert!(!outcome.save_complete);
        assert_eq!(walk.unsaved_count(), 0);
        assert_eq!(walk.item_ids().len(), 300);
    }

    #[test]
    fn walk_time_based_save_and_completion() {
        let known: HashSet<&str> = HashSet::new();
        let mut walk = TabWalk::new(false, 0.0);
        let outcome = walk.process_page(&[Some("a")], true, &known, SAVE_EVERY_MS);
        assert_eq!(outcome.save_count, 1);
        // Nothing unsaved, so the timer alone does not save again.
        let outcome = walk.process_page(&[Some("a")], true, &known, SAVE_EVERY_MS * 2.0);
        assert_eq!(outcome.save_count, 0);
        assert!(!outcome.done);
        // The last page completes and saves what is left.
        let outcome = walk.process_page(&[Some("b")], false, &known, SAVE_EVERY_MS * 2.0);
        assert!(outcome.complete && outcome.done);
        assert_eq!(outcome.save_count, 1);
        assert!(outcome.save_complete);
    }

    #[test]
    fn walk_stale_pages_stop() {
        let known: HashSet<&str> = HashSet::new();
        let mut walk = TabWalk::new(false, 0.0);
        walk.process_page(&[Some("a")], true, &known, 0.0);
        for _ in 0..MAX_STALE_PAGES - 1 {
            let outcome = walk.process_page(&[Some("a"), None], true, &known, 0.0);
            assert!(!outcome.done);
        }
        let outcome = walk.process_page(&[Some("a")], true, &known, 0.0);
        assert!(outcome.done);
        assert!(!outcome.complete);
        // The final save still happens, carrying the first page's item.
        assert_eq!(outcome.save_count, 1);
    }

    #[test]
    fn walk_complete_tab_stops_at_saved_items() {
        let known: HashSet<&str> = ["old1", "old2"].into_iter().collect();
        let mut walk = TabWalk::new(true, 0.0);
        // A page mixing new and saved items keeps walking, without saving.
        let outcome = walk.process_page(&[Some("new"), Some("old1")], true, &known, 0.0);
        assert!(!outcome.done);
        assert_eq!(outcome.save_count, 0);
        // A page of only saved items ends the walk and saves the new one.
        let outcome = walk.process_page(&[Some("old1"), Some("old2")], true, &known, 0.0);
        assert!(outcome.done);
        assert!(!outcome.complete);
        // Both pages' items were new to the walk, so all three save.
        assert_eq!(outcome.save_count, 3);

        // An empty page trivially repeats saved items; an ID-less item
        // does not, since null is not a saved ID.
        let mut walk = TabWalk::new(true, 0.0);
        assert!(walk.process_page(&[], true, &known, 0.0).done);
        let mut walk = TabWalk::new(true, 0.0);
        assert!(!walk.process_page(&[None], true, &known, 0.0).done);
    }

    #[test]
    fn playlist_refresh_decision() {
        let now = PLAYLIST_REFRESH_MS * 2.0;
        assert!(playlist_needs_refresh(None, Some(5.0), now));
        // Current and unchanged: skip. Unknown listed count: also skip.
        assert!(!playlist_needs_refresh(
            Some((true, now - 1.0, Some(5.0))),
            Some(5.0),
            now
        ));
        assert!(!playlist_needs_refresh(
            Some((true, now - 1.0, Some(5.0))),
            None,
            now
        ));
        // Changed count, incomplete save, or stale save: refresh.
        assert!(playlist_needs_refresh(
            Some((true, now - 1.0, Some(5.0))),
            Some(6.0),
            now
        ));
        assert!(playlist_needs_refresh(
            Some((false, now - 1.0, Some(5.0))),
            Some(5.0),
            now
        ));
        assert!(playlist_needs_refresh(
            Some((true, now - PLAYLIST_REFRESH_MS, Some(5.0))),
            Some(5.0),
            now
        ));
    }

    #[test]
    fn channel_detail_helpers() {
        assert!(tab_was_complete("videos", &[("videos", true)]));
        assert!(!tab_was_complete("playlists", &[("playlists", true)]));
        assert!(!tab_was_complete("videos", &[("shorts", true)]));
        assert_eq!(
            local_channel_tabs(true, true, false, true, false, false),
            vec!["about", "videos", "live"]
        );
        assert_eq!(
            fix_thumbnail_url(Some("//i.ytimg.com/x.jpg")).as_deref(),
            Some("https://i.ytimg.com/x.jpg")
        );
        assert_eq!(fix_thumbnail_url(None), None);
        assert_eq!(subscriber_count(Some(42.0)), Some(42.0));
        assert_eq!(subscriber_count(Some(f64::NAN)), None);
        assert_eq!(joined_ms(Some(1_700_000_000.0)), 1_700_000_000_000.0);
        assert_eq!(joined_ms(Some(0.0)), 0.0);
        assert_eq!(joined_ms(None), 0.0);
        assert_eq!(request_timeout_message(), "No response within 60 seconds");
    }
}
