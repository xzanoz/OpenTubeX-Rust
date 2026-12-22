//! Original feed titles, ported from
//! `src/renderer/helpers/originalFeedTitles.js`.
//!
//! Caller boundary: the JavaScript keys shown titles by the oEmbed cache
//! entry object itself (a `WeakMap`); the caller passes a stable ID per
//! cache entry instead and calls [`OriginalFeedTitles::forget_shown`]
//! when an entry leaves the cache, where the `WeakMap` would drop it on
//! its own. Reporting is batched for one second and handed to the
//! metadata history by the caller: [`OriginalFeedTitles::report`] takes
//! whether that bridge exists (the JavaScript checks
//! `window.ftElectron?.videoMetadataCache?.recordOriginalTitles`) and
//! the current time, and [`OriginalFeedTitles::take_due`] returns the
//! batch to send. No JavaScript unit test covers this module, so the
//! tests below are derived from the branches of the source.

use std::collections::HashMap;

/// How long reported titles are gathered before they are passed on.
pub const ORIGINAL_TITLE_FLUSH_DELAY_MS: u64 = 1000;

/// One reported original title, as passed to the metadata history.
#[derive(Debug, Clone, PartialEq)]
pub struct OriginalTitleReport {
    pub video_id: String,
    /// The title YouTube gave the card.
    pub feed_title: String,
    /// The original title.
    pub title: String,
    /// When the card looked it up, as it may predate a rename.
    pub looked_up_at: f64,
}

/// The shown-title notes and the pending report batch.
#[derive(Debug, Default)]
pub struct OriginalFeedTitles {
    /// The title YouTube gave the card that showed each cached original
    /// title, by cache entry ID.
    shown_feed_titles: HashMap<u64, String>,
    /// Pending reports in first-reported order, as a JavaScript `Map`
    /// keyed by video and feed title keeps them.
    pending_titles: Vec<OriginalTitleReport>,
    flush_deadline_ms: Option<u64>,
}

impl OriginalFeedTitles {
    pub fn new() -> Self {
        Self::default()
    }

    /// Remembers which title YouTube gave the card that showed a cached
    /// original title.
    pub fn note_shown(&mut self, cache_entry_id: u64, feed_title: &str) {
        self.shown_feed_titles
            .insert(cache_entry_id, feed_title.to_string());
    }

    /// Drops a cache entry's note, as the `WeakMap` does when the entry
    /// leaves the cache or is looked up again.
    pub fn forget_shown(&mut self, cache_entry_id: u64) {
        self.shown_feed_titles.remove(&cache_entry_id);
    }

    /// Whether a cached original title may predate a rename: YouTube
    /// gave the video another title since a card showed it, or only the
    /// watch page or the player looked it up.
    pub fn is_outdated(&self, cache_entry_id: u64, feed_title: &str) -> bool {
        self.shown_feed_titles
            .get(&cache_entry_id)
            .map(String::as_str)
            != Some(feed_title)
    }

    /// Queues an original title for the metadata history, which keeps
    /// original titles. Subscription feeds may carry translated titles,
    /// and while the cards look up the originals, the history waits for
    /// them instead of looking them up a second time. A feed page looks
    /// up many titles at once, so they are passed on together: the
    /// first report of a batch starts the one-second wait, and a repeat
    /// report for the same video and feed title replaces the pending
    /// one in place. Returns whether the report was queued; without the
    /// bridge nothing is queued, as in the JavaScript.
    pub fn report(
        &mut self,
        bridge_available: bool,
        now_ms: u64,
        report: OriginalTitleReport,
    ) -> bool {
        if !bridge_available {
            return false;
        }

        match self.pending_titles.iter_mut().find(|pending| {
            pending.video_id == report.video_id && pending.feed_title == report.feed_title
        }) {
            Some(pending) => *pending = report,
            None => self.pending_titles.push(report),
        }
        if self.flush_deadline_ms.is_none() {
            self.flush_deadline_ms = Some(now_ms + ORIGINAL_TITLE_FLUSH_DELAY_MS);
        }
        true
    }

    /// The pending batch once its wait has elapsed, clearing it for the
    /// next batch; `None` while the wait is still running or nothing is
    /// pending.
    pub fn take_due(&mut self, now_ms: u64) -> Option<Vec<OriginalTitleReport>> {
        match self.flush_deadline_ms {
            Some(deadline) if now_ms >= deadline => {
                self.flush_deadline_ms = None;
                Some(std::mem::take(&mut self.pending_titles))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(video_id: &str, feed_title: &str, title: &str, at: f64) -> OriginalTitleReport {
        OriginalTitleReport {
            video_id: video_id.to_string(),
            feed_title: feed_title.to_string(),
            title: title.to_string(),
            looked_up_at: at,
        }
    }

    #[test]
    fn unknown_entries_are_outdated() {
        let titles = OriginalFeedTitles::new();
        assert!(titles.is_outdated(1, "Feed title"));
    }

    #[test]
    fn shown_title_matches_until_it_changes() {
        let mut titles = OriginalFeedTitles::new();
        titles.note_shown(1, "Feed title");
        assert!(!titles.is_outdated(1, "Feed title"));
        assert!(titles.is_outdated(1, "Renamed title"));
        assert!(titles.is_outdated(2, "Feed title"));

        titles.note_shown(1, "Renamed title");
        assert!(!titles.is_outdated(1, "Renamed title"));

        titles.forget_shown(1);
        assert!(titles.is_outdated(1, "Renamed title"));
    }

    #[test]
    fn without_the_bridge_nothing_is_queued() {
        let mut titles = OriginalFeedTitles::new();
        assert!(!titles.report(false, 0, report("v1", "Feed", "Original", 1.0)));
        assert_eq!(titles.take_due(u64::MAX), None);
    }

    #[test]
    fn reports_flush_together_after_one_second() {
        let mut titles = OriginalFeedTitles::new();
        assert!(titles.report(true, 100, report("v1", "Feed", "Original", 1.0)));
        assert!(titles.report(true, 900, report("v2", "Feed", "Other", 2.0)));
        // The later report does not extend the first report's wait.
        assert_eq!(titles.take_due(1099), None);
        assert_eq!(
            titles.take_due(1100),
            Some(vec![
                report("v1", "Feed", "Original", 1.0),
                report("v2", "Feed", "Other", 2.0),
            ])
        );
        assert_eq!(titles.take_due(1100), None);
    }

    #[test]
    fn repeat_report_replaces_in_place() {
        let mut titles = OriginalFeedTitles::new();
        titles.report(true, 0, report("v1", "Feed", "First", 1.0));
        titles.report(true, 0, report("v2", "Feed", "Other", 2.0));
        titles.report(true, 0, report("v1", "Feed", "Second", 3.0));
        // The same video under another feed title is its own report.
        titles.report(true, 0, report("v1", "Renamed", "Third", 4.0));
        assert_eq!(
            titles.take_due(1000),
            Some(vec![
                report("v1", "Feed", "Second", 3.0),
                report("v2", "Feed", "Other", 2.0),
                report("v1", "Renamed", "Third", 4.0),
            ])
        );
    }

    #[test]
    fn a_new_batch_starts_a_new_wait() {
        let mut titles = OriginalFeedTitles::new();
        titles.report(true, 0, report("v1", "Feed", "Original", 1.0));
        assert!(titles.take_due(1000).is_some());
        titles.report(true, 5000, report("v2", "Feed", "Other", 2.0));
        assert_eq!(titles.take_due(5999), None);
        assert_eq!(
            titles.take_due(6000),
            Some(vec![report("v2", "Feed", "Other", 2.0)])
        );
    }
}
