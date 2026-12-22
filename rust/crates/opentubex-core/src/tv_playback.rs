//! Port of the decisions in `src/renderer/helpers/tvPlayback.js`.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source function.
//!
//! Navigation stays with the caller: the tab service, the web router
//! and the browser history are the caller's, which also supplies, for
//! each history entry, whether its route is a player route. Back from
//! the TV layout's full window returns to the page that the first of
//! the videos played one after another opened from; without one, such
//! as after opening a link to a video, the landing page takes the
//! video's place.

/// Where leaving TV playback goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TvPlaybackExit {
    /// Move within the tab's history by this (negative) delta.
    GoInTabHistory(i64),
    /// Replace the current entry with this route.
    ReplaceWithLandingPage(String),
    /// No logical tab to move in: walk the browser history instead,
    /// driven by [`browser_back_decision`] and [`browser_back_landed`].
    WalkBrowserHistory,
}

/// The re-entry guard: another Back while the page leaves would go back
/// further. The caller calls [`TvPlaybackLeaver::finish`] when the
/// leave settles, as the source's `finally` does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TvPlaybackLeaver {
    leaving: bool,
}

impl TvPlaybackLeaver {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start leaving, or `false` when a leave is already running and
    /// this Back does nothing.
    pub fn begin(&mut self) -> bool {
        if self.leaving {
            return false;
        }
        self.leaving = true;
        true
    }

    pub fn finish(&mut self) {
        self.leaving = false;
    }
}

/// Decide the exit. With logical tabs and a tab ID, `history_is_player`
/// holds whether each of the tab's history entries is a player route
/// and `history_index` is the current entry; a missing tab is `None`
/// for both, which lands on the landing page. The caller passes a valid
/// index for a present tab, as the source dereferences it.
pub fn tv_playback_exit(
    uses_logical_tabs: bool,
    has_tab_id: bool,
    history_is_player: Option<&[bool]>,
    history_index: Option<usize>,
    landing_page: &str,
) -> TvPlaybackExit {
    if uses_logical_tabs && has_tab_id {
        let history = history_is_player.unwrap_or(&[]);
        let current = history_index.unwrap_or(0);
        let mut index = current;
        while index > 0 && history.get(index).copied().unwrap_or(false) {
            index -= 1;
        }
        if history_is_player.is_some()
            && index < current
            && !history.get(index).copied().unwrap_or(false)
        {
            return TvPlaybackExit::GoInTabHistory(index as i64 - current as i64);
        }
        return TvPlaybackExit::ReplaceWithLandingPage(format!("/{landing_page}"));
    }
    TvPlaybackExit::WalkBrowserHistory
}

/// One step of the browser-history walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserBackStep {
    /// Go back one entry, then report where it landed.
    GoBack,
    /// No entry before this one: replace it with the landing page.
    ReplaceWithLandingPage,
    /// Landed off the player: the leave is done.
    Done,
}

/// The browser's history only tells whether there is an entry before.
pub fn browser_back_decision(has_back_entry: bool) -> BrowserBackStep {
    if has_back_entry {
        BrowserBackStep::GoBack
    } else {
        BrowserBackStep::ReplaceWithLandingPage
    }
}

/// After going back: still on a player route means checking for another
/// entry before, anything else ends the leave.
pub fn browser_back_landed(current_is_player: bool) -> BrowserBackStep {
    if current_is_player {
        BrowserBackStep::GoBack
    } else {
        BrowserBackStep::Done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_back_while_leaving_does_nothing() {
        let mut leaver = TvPlaybackLeaver::new();
        assert!(leaver.begin());
        assert!(!leaver.begin());
        leaver.finish();
        assert!(leaver.begin());
    }

    #[test]
    fn logical_tabs_go_back_past_consecutive_videos() {
        // Landing page, then two videos played one after another.
        let history = [false, true, true];
        assert_eq!(
            tv_playback_exit(true, true, Some(&history), Some(2), "subscriptions"),
            TvPlaybackExit::GoInTabHistory(-2)
        );
        // A single video goes back one entry.
        assert_eq!(
            tv_playback_exit(true, true, Some(&history), Some(1), "subscriptions"),
            TvPlaybackExit::GoInTabHistory(-1)
        );
    }

    #[test]
    fn logical_tabs_without_a_page_before_the_videos_land() {
        // Opened from a link: every entry is a video.
        let history = [true, true];
        assert_eq!(
            tv_playback_exit(true, true, Some(&history), Some(1), "home"),
            TvPlaybackExit::ReplaceWithLandingPage("/home".to_owned())
        );
        // Already off the player at the current entry.
        let history = [false, false];
        assert_eq!(
            tv_playback_exit(true, true, Some(&history), Some(1), "home"),
            TvPlaybackExit::ReplaceWithLandingPage("/home".to_owned())
        );
        // The first entry is the current one.
        assert_eq!(
            tv_playback_exit(true, true, Some(&[true]), Some(0), "home"),
            TvPlaybackExit::ReplaceWithLandingPage("/home".to_owned())
        );
        // The tab is gone.
        assert_eq!(
            tv_playback_exit(true, true, None, None, "home"),
            TvPlaybackExit::ReplaceWithLandingPage("/home".to_owned())
        );
    }

    #[test]
    fn without_logical_tabs_or_a_tab_id_the_browser_history_is_walked() {
        assert_eq!(
            tv_playback_exit(false, true, Some(&[false, true]), Some(1), "home"),
            TvPlaybackExit::WalkBrowserHistory
        );
        assert_eq!(
            tv_playback_exit(true, false, None, None, "home"),
            TvPlaybackExit::WalkBrowserHistory
        );
    }

    #[test]
    fn the_browser_walk_steps_back_until_off_the_player() {
        assert_eq!(browser_back_decision(true), BrowserBackStep::GoBack);
        assert_eq!(browser_back_landed(true), BrowserBackStep::GoBack);
        assert_eq!(browser_back_decision(true), BrowserBackStep::GoBack);
        assert_eq!(browser_back_landed(false), BrowserBackStep::Done);
        assert_eq!(
            browser_back_decision(false),
            BrowserBackStep::ReplaceWithLandingPage
        );
    }
}
