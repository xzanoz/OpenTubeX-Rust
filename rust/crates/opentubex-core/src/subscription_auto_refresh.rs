//! The ownership rules of automatic subscription refresh
//! (`src/main/subscriptionAutoRefresh.js`): only one tab of any window
//! refreshes at a time, every window shows its progress and can ask
//! for cancellation, but only the owner can carry it out.
//!
//! Caller boundary: Electron IPC, `WebContents` lifecycle events, the
//! tab manager, IP-block recovery, and background-subscription
//! visibility stay with the caller; the tests below follow the rules
//! of `tests/unit/subscription-auto-refresh-owner.test.mjs`.
//! Preserved quirks: a renderer that reloads or crashes never
//! releases its refresh, so a generation counter invalidates an
//! acquisition that was queued before the reload (a reload keeps the
//! same `WebContents`), and a failed acquisition restores background
//! work only when no refresh is running, so it cannot undo the
//! background pause of a refresh another window just acquired.

/// The tab whose automatic downloads belong to the refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub web_contents_id: u64,
    pub tab_id: String,
    /// The feed tab shown to other windows, when the renderer sent a
    /// string for it.
    pub feed_tab: Option<String>,
}

/// The state broadcast to every window and returned on request.
#[derive(Debug, Clone, PartialEq)]
pub struct RefreshState {
    pub in_progress: bool,
    pub percentage: f64,
    pub tab: Option<String>,
}

/// Ownership plus progress, as the module keeps them.
#[derive(Debug, Default)]
pub struct AutoRefresh {
    pub owner: Option<Owner>,
    pub percentage: f64,
}

impl AutoRefresh {
    /// A refresh counts as running only while its owner's renderer
    /// lives; a destroyed owner leaves the slot looking free.
    pub fn in_progress(&self, owner_destroyed: bool) -> bool {
        self.owner.is_some() && !owner_destroyed
    }

    pub fn state(&self, owner_destroyed: bool) -> RefreshState {
        RefreshState {
            in_progress: self.in_progress(owner_destroyed),
            percentage: self.percentage,
            tab: self.owner.as_ref().and_then(|owner| owner.feed_tab.clone()),
        }
    }

    /// Any window may ask for cancellation; the request is forwarded
    /// to the owner only while a refresh is running.
    pub fn cancellation_target(&self, owner_destroyed: bool) -> Option<u64> {
        self.in_progress(owner_destroyed)
            .then(|| self.owner.as_ref().map(|owner| owner.web_contents_id))
            .flatten()
    }

    /// Releases ownership when the given renderer owns it, resetting
    /// progress. Returns whether it released (and so whether the
    /// caller broadcasts and restores background visibility).
    pub fn release_owner(&mut self, web_contents_id: u64) -> bool {
        if self.owner.as_ref().map(|owner| owner.web_contents_id) != Some(web_contents_id) {
            return false;
        }
        self.owner = None;
        self.percentage = 0.0;
        true
    }

    /// Progress counts only from the owning renderer and tab, and
    /// only when finite; it is clamped into 0..=100.
    pub fn set_progress(&mut self, web_contents_id: u64, tab_id: &str, percentage: f64) -> bool {
        let owned = self.owner.as_ref().is_some_and(|owner| {
            owner.web_contents_id == web_contents_id && owner.tab_id == tab_id
        });
        if !owned || !percentage.is_finite() {
            return false;
        }
        self.percentage = percentage.clamp(0.0, 100.0);
        true
    }

    /// An explicit release names its tab as well as its renderer.
    pub fn release(&mut self, web_contents_id: u64, tab_id: &str) -> bool {
        self.owner.as_ref().map(|owner| owner.tab_id.as_str()) == Some(tab_id)
            && self.release_owner(web_contents_id)
    }
}

/// A main-frame navigation to an OpenTubeX page that is not in place
/// (a reload) ends the refresh, as does the renderer going away;
/// in-page and subframe navigations keep it running.
pub fn navigation_releases(is_main_frame: bool, is_in_place: bool, is_opentubex_url: bool) -> bool {
    is_main_frame && !is_in_place && is_opentubex_url
}

/// What an acquiring renderer must still satisfy, checked before the
/// wait for IP-block recovery, again after it, and again after
/// background work pauses, since the frame can navigate away during
/// each wait.
#[derive(Debug, Clone, Copy)]
pub struct AcquireChecks {
    pub has_tab_manager: bool,
    /// The renderer's generation is unchanged since it asked.
    pub generation_current: bool,
    pub tab_id_is_string: bool,
    pub tab_is_active: bool,
    pub sender_destroyed: bool,
    pub sender_trusted: bool,
}

pub fn can_acquire(checks: &AcquireChecks) -> bool {
    checks.has_tab_manager
        && checks.generation_current
        && checks.tab_id_is_string
        && checks.tab_is_active
        && !checks.sender_destroyed
        && checks.sender_trusted
}

/// After recovery finishes (even when it failed), acquisition proceeds
/// only if the renderer still qualifies and no live owner holds the
/// refresh; a destroyed owner does not block it.
pub fn acquire_after_recovery(
    can_acquire: bool,
    owner_present: bool,
    owner_destroyed: bool,
) -> bool {
    (owner_destroyed || !owner_present) && can_acquire
}

/// After background work pauses, a failed acquisition restores its
/// visibility, unless another window's refresh is now running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcquireOutcome {
    Acquired,
    /// Restore background visibility; no release will do it for a
    /// refresh that never started.
    FailedRestoreBackground,
    /// Another refresh owns the pause; leave background work alone.
    FailedKeepBackgroundPaused,
}

pub fn acquire_after_background_pause(
    can_acquire: bool,
    refresh_in_progress: bool,
) -> AcquireOutcome {
    if can_acquire && !refresh_in_progress {
        AcquireOutcome::Acquired
    } else if refresh_in_progress {
        AcquireOutcome::FailedKeepBackgroundPaused
    } else {
        AcquireOutcome::FailedRestoreBackground
    }
}

/// The feed tab is kept only when the renderer sent a string.
pub fn feed_tab(value: Option<&str>) -> Option<String> {
    value.map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned() -> AutoRefresh {
        AutoRefresh {
            owner: Some(Owner {
                web_contents_id: 7,
                tab_id: "tab-1".to_string(),
                feed_tab: Some("videos".to_string()),
            }),
            percentage: 40.0,
        }
    }

    #[test]
    fn destroyed_owner_is_not_in_progress_but_still_named() {
        let refresh = owned();
        assert!(refresh.in_progress(false));
        assert!(!refresh.in_progress(true));
        assert_eq!(refresh.cancellation_target(false), Some(7));
        assert_eq!(refresh.cancellation_target(true), None);
        let state = refresh.state(true);
        assert!(!state.in_progress);
        assert_eq!(state.tab.as_deref(), Some("videos"));
        assert_eq!(AutoRefresh::default().state(false).tab, None);
    }

    #[test]
    fn only_the_owner_releases_and_progress_resets() {
        let mut refresh = owned();
        assert!(!refresh.release_owner(8));
        assert!(!refresh.release(7, "other-tab"));
        assert!(refresh.release(7, "tab-1"));
        assert_eq!(refresh.percentage, 0.0);
        assert!(refresh.owner.is_none());
    }

    #[test]
    fn progress_needs_the_owning_tab_and_clamps() {
        let mut refresh = owned();
        assert!(!refresh.set_progress(8, "tab-1", 10.0));
        assert!(!refresh.set_progress(7, "other", 10.0));
        assert!(!refresh.set_progress(7, "tab-1", f64::NAN));
        assert!(!refresh.set_progress(7, "tab-1", f64::INFINITY));
        assert!(refresh.set_progress(7, "tab-1", 140.0));
        assert_eq!(refresh.percentage, 100.0);
        assert!(refresh.set_progress(7, "tab-1", -5.0));
        assert_eq!(refresh.percentage, 0.0);
    }

    #[test]
    fn reload_releases_in_page_navigation_does_not() {
        assert!(navigation_releases(true, false, true));
        assert!(!navigation_releases(true, true, true));
        assert!(!navigation_releases(false, false, true));
        assert!(!navigation_releases(true, false, false));
    }

    #[test]
    fn acquisition_checks_every_condition_each_time() {
        let good = AcquireChecks {
            has_tab_manager: true,
            generation_current: true,
            tab_id_is_string: true,
            tab_is_active: true,
            sender_destroyed: false,
            sender_trusted: true,
        };
        assert!(can_acquire(&good));
        assert!(!can_acquire(&AcquireChecks {
            generation_current: false,
            ..good
        }));
        assert!(!can_acquire(&AcquireChecks {
            sender_destroyed: true,
            ..good
        }));
        assert!(!can_acquire(&AcquireChecks {
            sender_trusted: false,
            ..good
        }));
        // A destroyed owner does not block; a live one does.
        assert!(acquire_after_recovery(true, true, true));
        assert!(!acquire_after_recovery(true, true, false));
        assert!(!acquire_after_recovery(false, false, false));
    }

    #[test]
    fn failed_acquisition_restores_background_only_without_a_refresh() {
        assert_eq!(
            acquire_after_background_pause(true, false),
            AcquireOutcome::Acquired
        );
        assert_eq!(
            acquire_after_background_pause(false, false),
            AcquireOutcome::FailedRestoreBackground
        );
        assert_eq!(
            acquire_after_background_pause(false, true),
            AcquireOutcome::FailedKeepBackgroundPaused
        );
        assert_eq!(feed_tab(Some("live")).as_deref(), Some("live"));
        assert_eq!(feed_tab(None), None);
    }
}
