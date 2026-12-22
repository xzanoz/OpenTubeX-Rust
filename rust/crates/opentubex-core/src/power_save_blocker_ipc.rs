//! Port of `src/main/powerSaveBlockerIpc.js`: keeping the display
//! awake while a window asks for it, for example during playback,
//! behind the `start-power-save-blocker` / `stop-power-save-blocker`
//! IPC channels.
//!
//! Caller boundary: registering the trusted IPC listeners
//! (`onTrusted` in `src/main/ipc.js`), resolving the sender's window
//! (`BrowserWindow.fromWebContents`, `None` here when there is none),
//! and Electron's `powerSaveBlocker.start` / `stop` stay with the
//! caller. This module owns which window holds which blocker ID, so a
//! window starts at most one blocker and stops only its own. There is
//! no JavaScript unit test for this module; the tests below come from
//! the source branches.

use std::collections::HashMap;

/// `IpcChannels.START_POWER_SAVE_BLOCKER` (`src/constants.js`).
pub const START_POWER_SAVE_BLOCKER_CHANNEL: &str = "start-power-save-blocker";

/// `IpcChannels.STOP_POWER_SAVE_BLOCKER` (`src/constants.js`).
pub const STOP_POWER_SAVE_BLOCKER_CHANNEL: &str = "stop-power-save-blocker";

/// The mode every blocker starts in: `powerSaveBlocker.start(
/// 'prevent-display-sleep')`.
pub const POWER_SAVE_BLOCKER_MODE: &str = "prevent-display-sleep";

/// What a start request from a window means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartPowerSaveBlocker {
    /// Start a blocker in [`POWER_SAVE_BLOCKER_MODE`] and record its
    /// ID with [`PowerSaveBlockers::record_started`].
    Start,
    /// The window already holds a blocker; start nothing.
    AlreadyActive,
    /// The sender resolved to no window; start nothing.
    NoWindow,
}

/// The active blockers by window ID (`activePowerSaveBlockers`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PowerSaveBlockers {
    active: HashMap<i64, i64>,
}

impl PowerSaveBlockers {
    pub fn new() -> Self {
        Self::default()
    }

    /// The blocker ID a window holds, if any.
    pub fn blocker_for_window(&self, window_id: i64) -> Option<i64> {
        self.active.get(&window_id).copied()
    }

    /// How many windows hold a blocker.
    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    /// A `start-power-save-blocker` request: start only for a real
    /// window that holds no blocker yet.
    pub fn start_request(&self, window_id: Option<i64>) -> StartPowerSaveBlocker {
        match window_id {
            None => StartPowerSaveBlocker::NoWindow,
            Some(window_id) if self.active.contains_key(&window_id) => {
                StartPowerSaveBlocker::AlreadyActive
            }
            Some(_) => StartPowerSaveBlocker::Start,
        }
    }

    /// Record the ID `powerSaveBlocker.start` returned for a window.
    /// Returns false, keeping the earlier ID, when the window already
    /// holds one.
    pub fn record_started(&mut self, window_id: i64, blocker_id: i64) -> bool {
        if self.active.contains_key(&window_id) {
            return false;
        }
        self.active.insert(window_id, blocker_id);
        true
    }

    /// `stopPowerSaveBlockerForWindow`: forget the window's blocker
    /// and return its ID for the caller to stop, or `None` when the
    /// window holds none (the JavaScript `typeof` check).
    pub fn stop_for_window(&mut self, window_id: i64) -> Option<i64> {
        self.active.remove(&window_id)
    }

    /// A `stop-power-save-blocker` request: like
    /// [`Self::stop_for_window`], and `None` when the sender resolved
    /// to no window.
    pub fn stop_request(&mut self, window_id: Option<i64>) -> Option<i64> {
        window_id.and_then(|window_id| self.stop_for_window(window_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_starts_at_most_one_blocker() {
        let mut blockers = PowerSaveBlockers::new();
        assert_eq!(
            blockers.start_request(None),
            StartPowerSaveBlocker::NoWindow
        );
        assert_eq!(
            blockers.start_request(Some(1)),
            StartPowerSaveBlocker::Start
        );
        assert!(blockers.record_started(1, 10));
        assert_eq!(
            blockers.start_request(Some(1)),
            StartPowerSaveBlocker::AlreadyActive
        );
        assert!(!blockers.record_started(1, 11));
        assert_eq!(blockers.blocker_for_window(1), Some(10));
        assert_eq!(blockers.active_count(), 1);
    }

    #[test]
    fn stopping_returns_only_that_windows_blocker() {
        let mut blockers = PowerSaveBlockers::new();
        assert!(blockers.record_started(1, 10));
        assert!(blockers.record_started(2, 20));
        assert_eq!(blockers.stop_request(None), None);
        assert_eq!(blockers.stop_for_window(1), Some(10));
        assert_eq!(blockers.stop_for_window(1), None);
        assert_eq!(blockers.blocker_for_window(2), Some(20));
        assert_eq!(blockers.stop_request(Some(2)), Some(20));
        assert_eq!(blockers.active_count(), 0);
        // A stopped window may start a blocker again.
        assert_eq!(
            blockers.start_request(Some(1)),
            StartPowerSaveBlocker::Start
        );
    }

    #[test]
    fn channels_and_mode_match_the_source() {
        assert_eq!(START_POWER_SAVE_BLOCKER_CHANNEL, "start-power-save-blocker");
        assert_eq!(STOP_POWER_SAVE_BLOCKER_CHANNEL, "stop-power-save-blocker");
        assert_eq!(POWER_SAVE_BLOCKER_MODE, "prevent-display-sleep");
    }
}
