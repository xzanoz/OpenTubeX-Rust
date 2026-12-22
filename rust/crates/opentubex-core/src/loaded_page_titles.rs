//! Loaded page titles, ported from
//! `src/renderer/helpers/loadedPageTitles.js`.
//!
//! Caller boundary: promises and `AbortSignal` stay with the caller,
//! which gives each waiter an ID, resolves the waiters
//! [`LoadedPageTitles::report`] hands back with the title, and
//! resolves a waiter with `undefined` when [`LoadedPageTitles::wait`]
//! or [`LoadedPageTitles::abort`] says so. Keys are `video:<id>` or
//! `channel:<url>`, as in the JS. No JS unit test covers this module
//! directly; the tests below cover the branches of its source.

/// How many recently reported titles are remembered, because opening
/// a page that is already open does not load it again.
pub const MAX_RECENT_TITLES: usize = 50;

/// JavaScript `String.prototype.trim`: WhiteSpace plus line
/// terminators, which is wider than Rust's `char::is_whitespace`.
fn js_trim(value: &str) -> &str {
    value.trim_matches(|c: char| {
        matches!(
            c,
            '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200a}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202f}'
                    | '\u{205f}'
                    | '\u{3000}'
                    | '\u{feff}'
        )
    })
}

/// What waiting for a title means right away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitOutcome {
    /// A recent title is already known; resolve with it.
    Recent(String),
    /// The signal already aborted; resolve with `undefined`.
    Aborted,
    /// Registered: a later report or abort resolves this waiter.
    Waiting,
}

/// Recent titles (oldest first) and the waiters per key, as the JS
/// maps keep them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoadedPageTitles {
    recent: Vec<(String, String)>,
    waiting: Vec<(String, Vec<u64>)>,
}

impl LoadedPageTitles {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reports a loaded page's title. A missing or blank title is
    /// ignored (`None` is a non-string title in the JS). Returns the
    /// waiter IDs to resolve with the title; the title itself is
    /// stored untrimmed.
    pub fn report(&mut self, key: &str, title: Option<&str>) -> Vec<u64> {
        let Some(title) = title else {
            return Vec::new();
        };
        if js_trim(title).is_empty() {
            return Vec::new();
        }
        self.recent.retain(|(known, _)| known != key);
        self.recent.push((key.to_string(), title.to_string()));
        if self.recent.len() > MAX_RECENT_TITLES {
            self.recent.remove(0);
        }
        match self.waiting.iter().position(|(known, _)| known == key) {
            Some(index) => self.waiting.remove(index).1,
            None => Vec::new(),
        }
    }

    /// Waits for a key's title. A recent title wins even over an
    /// already-aborted signal, as in the JS order of checks.
    pub fn wait(&mut self, key: &str, waiter: u64, aborted: bool) -> WaitOutcome {
        if let Some((_, title)) = self.recent.iter().find(|(known, _)| known == key) {
            return WaitOutcome::Recent(title.clone());
        }
        if aborted {
            return WaitOutcome::Aborted;
        }
        match self.waiting.iter_mut().find(|(known, _)| known == key) {
            Some((_, waiters)) => {
                if !waiters.contains(&waiter) {
                    waiters.push(waiter);
                }
            }
            None => self.waiting.push((key.to_string(), vec![waiter])),
        }
        WaitOutcome::Waiting
    }

    /// A waiter's signal aborted: removes it and reports whether it
    /// was still waiting, in which case the caller resolves it with
    /// `undefined`.
    pub fn abort(&mut self, key: &str, waiter: u64) -> bool {
        let Some(index) = self.waiting.iter().position(|(known, _)| known == key) else {
            return false;
        };
        let waiters = &mut self.waiting[index].1;
        let Some(position) = waiters.iter().position(|known| *known == waiter) else {
            return false;
        };
        waiters.remove(position);
        if waiters.is_empty() {
            self.waiting.remove(index);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_and_missing_titles_are_ignored() {
        let mut titles = LoadedPageTitles::new();
        assert_eq!(titles.wait("video:a", 1, false), WaitOutcome::Waiting);
        assert!(titles.report("video:a", None).is_empty());
        assert!(titles.report("video:a", Some("")).is_empty());
        assert!(titles.report("video:a", Some("  \n ")).is_empty());
        // The waiter is still waiting for a real title.
        assert_eq!(titles.report("video:a", Some("Title")), vec![1]);
    }

    #[test]
    fn report_resolves_waiters_and_remembers_the_title() {
        let mut titles = LoadedPageTitles::new();
        assert_eq!(titles.wait("video:a", 1, false), WaitOutcome::Waiting);
        assert_eq!(titles.wait("video:a", 2, false), WaitOutcome::Waiting);
        assert_eq!(titles.wait("channel:b", 3, false), WaitOutcome::Waiting);
        assert_eq!(titles.report("video:a", Some("  Title  ")), vec![1, 2]);
        // Stored untrimmed, and a recent title beats an aborted signal.
        assert_eq!(
            titles.wait("video:a", 4, true),
            WaitOutcome::Recent("  Title  ".to_string())
        );
        // The other key's waiter is untouched.
        assert_eq!(titles.report("channel:b", Some("Channel")), vec![3]);
        // Reporting with no waiters resolves nobody.
        assert!(titles.report("video:z", Some("Zed")).is_empty());
    }

    #[test]
    fn aborted_waiters_are_not_registered_and_abort_cleans_up() {
        let mut titles = LoadedPageTitles::new();
        assert_eq!(titles.wait("video:a", 1, true), WaitOutcome::Aborted);
        assert!(titles.report("video:a", Some("Title")).is_empty());

        let mut titles = LoadedPageTitles::new();
        titles.wait("video:a", 1, false);
        titles.wait("video:a", 2, false);
        assert!(titles.abort("video:a", 1));
        assert!(!titles.abort("video:a", 1));
        assert!(!titles.abort("video:missing", 2));
        assert_eq!(titles.report("video:a", Some("Title")), vec![2]);
        // Already resolved waiters no longer abort.
        assert!(!titles.abort("video:a", 2));
    }

    #[test]
    fn recent_titles_evict_the_oldest_and_refresh_on_report() {
        let mut titles = LoadedPageTitles::new();
        for index in 0..MAX_RECENT_TITLES {
            titles.report(&format!("video:{index}"), Some("Title"));
        }
        // Re-reporting the oldest makes it the newest.
        titles.report("video:0", Some("Again"));
        titles.report("video:new", Some("New"));
        assert_eq!(
            titles.wait("video:0", 1, true),
            WaitOutcome::Recent("Again".to_string())
        );
        // video:1 was the oldest left and got evicted.
        assert_eq!(titles.wait("video:1", 2, true), WaitOutcome::Aborted);
        assert_eq!(
            titles.wait("video:new", 3, true),
            WaitOutcome::Recent("New".to_string())
        );
    }
}
