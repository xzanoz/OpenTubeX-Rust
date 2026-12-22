//! Keeping the screen awake during presented playback, ported from
//! `src/renderer/helpers/playbackScreenWake.js`.
//!
//! Caller boundary: the Capacitor KeepAwake plugin, the video elements
//! and their event listeners, and the app-active signal stay with the
//! caller. It reports element events and state here, and performs the
//! [`WakeAction`]s this module hands out. Like the original's serialized
//! promise chain, the caller runs one action at a time and asks for the
//! next only after it settles, so a delayed acquisition reads the latest
//! state and cannot outlive pause or backgrounding; on a plugin failure
//! it calls [`PlaybackScreenWake::sync_failed`]. The tests below mirror
//! `tests/unit/playback-screen-wake.test.mjs`, with the plugin calls
//! replaced by the actions handed out.

use std::collections::{HashMap, HashSet};

/// One plugin call for the caller to make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WakeAction {
    KeepAwake,
    AllowSleep,
}

/// The media events a bound video reports. The initial report and a
/// manual refresh carry no event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoEvent {
    Play,
    Playing,
    Pause,
    Ended,
    Emptied,
    Error,
    LoadedMetadata,
}

#[derive(Default)]
struct Binding {
    destroyed: bool,
    failed: bool,
}

/// The screen-wake state: which videos are presented and playing, which
/// owners hold the screen, whether the app is in the foreground, and
/// what was last applied to the plugin.
#[derive(Default)]
pub struct PlaybackScreenWake {
    videos: HashSet<u64>,
    owners: HashSet<u64>,
    bindings: HashMap<u64, Binding>,
    app_active: bool,
    applied: Option<bool>,
    next_id: u64,
}

impl PlaybackScreenWake {
    pub fn new() -> Self {
        Self::default()
    }

    fn next_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Holds the screen awake while the app is active. The returned
    /// owner id is released with [`Self::release`]; each acquisition is
    /// its own owner, like the original's fresh symbol.
    pub fn acquire(&mut self) -> u64 {
        let owner = self.next_id();
        self.owners.insert(owner);
        owner
    }

    pub fn release(&mut self, owner: u64) {
        self.owners.remove(&owner);
    }

    pub fn set_app_active(&mut self, active: bool) {
        self.app_active = active;
    }

    /// Binds a video element and returns its binding id. The caller
    /// reports the element's current state at once, as the original's
    /// initial `update()` does, then on every media event.
    pub fn bind_video(&mut self) -> u64 {
        let owner = self.next_id();
        self.bindings.insert(owner, Binding::default());
        owner
    }

    /// One element report: the event that fired (or none), whether the
    /// element is paused or ended, and whether it is the presented
    /// video. Failure and source removal release the screen until
    /// playback or metadata proves the element healthy again. Reports
    /// after destruction are ignored.
    pub fn update_video(
        &mut self,
        binding: u64,
        event: Option<VideoEvent>,
        paused: bool,
        ended: bool,
        presented: bool,
    ) {
        let Some(state) = self.bindings.get_mut(&binding) else {
            return;
        };
        if state.destroyed {
            return;
        }
        match event {
            Some(VideoEvent::Error | VideoEvent::Emptied) => state.failed = true,
            Some(VideoEvent::Play | VideoEvent::Playing | VideoEvent::LoadedMetadata) => {
                state.failed = false;
            }
            _ => {}
        }
        if !state.failed && !paused && !ended && presented {
            self.videos.insert(binding);
        } else {
            self.videos.remove(&binding);
        }
    }

    /// Unbinds a video, releasing its hold. Removing an old player
    /// cannot release another playing video.
    pub fn destroy_video(&mut self, binding: u64) {
        if let Some(state) = self.bindings.get_mut(&binding) {
            state.destroyed = true;
        }
        self.videos.remove(&binding);
    }

    /// Whether the screen should be awake right now: the app is in the
    /// foreground and a presented video plays or an owner holds it.
    pub fn desired_awake(&self) -> bool {
        self.app_active && (!self.videos.is_empty() || !self.owners.is_empty())
    }

    /// The next plugin call, when the desired state differs from what
    /// was last applied. Nothing has been applied at first, so the
    /// first sync always hands out an action, even `AllowSleep`.
    pub fn take_sync_action(&mut self) -> Option<WakeAction> {
        let awake = self.desired_awake();
        if self.applied == Some(awake) {
            return None;
        }
        self.applied = Some(awake);
        Some(if awake {
            WakeAction::KeepAwake
        } else {
            WakeAction::AllowSleep
        })
    }

    /// A plugin call failed: forget what was applied, so the next sync
    /// retries the desired state instead of assuming it took.
    pub fn sync_failed(&mut self) {
        self.applied = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays the caller's part: after each state change, drain the one
    /// queued sync and record the plugin call it hands out.
    fn sync(wake: &mut PlaybackScreenWake, calls: &mut Vec<WakeAction>) {
        if let Some(action) = wake.take_sync_action() {
            calls.push(action);
        }
    }

    #[test]
    fn foreground_video_prevents_sleep_and_pause_releases_it() {
        let mut wake = PlaybackScreenWake::new();
        let mut calls = Vec::new();
        let video = wake.bind_video();
        wake.update_video(video, None, true, false, true);
        wake.set_app_active(true);
        wake.update_video(video, Some(VideoEvent::Playing), false, false, true);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::KeepAwake));

        wake.update_video(video, Some(VideoEvent::Pause), true, false, true);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::AllowSleep));

        wake.update_video(video, Some(VideoEvent::Playing), false, false, true);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::KeepAwake));

        wake.update_video(video, Some(VideoEvent::Ended), false, true, true);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::AllowSleep));
    }

    #[test]
    fn background_playback_does_not_keep_the_screen_awake() {
        let mut wake = PlaybackScreenWake::new();
        let mut calls = Vec::new();
        let video = wake.bind_video();
        wake.set_app_active(true);
        wake.update_video(video, Some(VideoEvent::Playing), false, false, true);
        sync(&mut wake, &mut calls);

        wake.set_app_active(false);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::AllowSleep));

        // Still playing in the background: no reacquisition.
        wake.update_video(video, Some(VideoEvent::Playing), false, false, true);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::AllowSleep));

        wake.set_app_active(true);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::KeepAwake));
    }

    #[test]
    fn hidden_video_does_not_retain_wake_and_destroy_releases_it() {
        let mut wake = PlaybackScreenWake::new();
        let mut calls = Vec::new();
        let video = wake.bind_video();
        wake.set_app_active(true);
        wake.update_video(video, Some(VideoEvent::Playing), false, false, true);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::KeepAwake));

        wake.update_video(video, None, false, false, false);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::AllowSleep));

        wake.update_video(video, None, false, false, true);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::KeepAwake));

        wake.destroy_video(video);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::AllowSleep));

        // Reports after destruction change nothing.
        wake.update_video(video, Some(VideoEvent::Playing), false, false, true);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::AllowSleep));
    }

    #[test]
    fn removing_an_old_player_cannot_release_another_video() {
        let mut wake = PlaybackScreenWake::new();
        let mut calls = Vec::new();
        let first = wake.bind_video();
        wake.set_app_active(true);
        wake.update_video(first, Some(VideoEvent::Playing), false, false, true);
        let second = wake.bind_video();
        wake.update_video(second, None, false, false, true);
        sync(&mut wake, &mut calls);

        wake.destroy_video(first);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::KeepAwake));

        wake.destroy_video(second);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::AllowSleep));
    }

    #[test]
    fn backgrounding_during_an_in_flight_acquire_leaves_sleep_allowed() {
        let mut wake = PlaybackScreenWake::new();
        let video = wake.bind_video();
        wake.set_app_active(true);
        wake.update_video(video, Some(VideoEvent::Playing), false, false, true);
        // The acquire is handed out and still in flight...
        assert_eq!(wake.take_sync_action(), Some(WakeAction::KeepAwake));
        // ...when the app backgrounds and the player goes away. The next
        // queued sync reads the latest state and allows sleep.
        wake.set_app_active(false);
        wake.destroy_video(video);
        assert_eq!(wake.take_sync_action(), Some(WakeAction::AllowSleep));
    }

    #[test]
    fn failure_and_source_removal_release_until_playback_recovers() {
        let mut wake = PlaybackScreenWake::new();
        let mut calls = Vec::new();
        let video = wake.bind_video();
        wake.set_app_active(true);
        wake.update_video(video, Some(VideoEvent::Playing), false, false, true);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::KeepAwake));

        for event in [VideoEvent::Error, VideoEvent::Emptied] {
            wake.update_video(video, Some(event), false, false, true);
            // A plain refresh does not clear the failure.
            wake.update_video(video, None, false, false, true);
            sync(&mut wake, &mut calls);
            assert_eq!(calls.last(), Some(&WakeAction::AllowSleep));
            wake.update_video(video, Some(VideoEvent::Playing), false, false, true);
            sync(&mut wake, &mut calls);
            assert_eq!(calls.last(), Some(&WakeAction::KeepAwake));
        }
    }

    #[test]
    fn paused_or_not_yet_foreground_never_acquires() {
        let mut wake = PlaybackScreenWake::new();
        let mut calls = Vec::new();
        let video = wake.bind_video();
        // Playing before the foreground state arrives.
        wake.update_video(video, Some(VideoEvent::Playing), false, false, true);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::AllowSleep));

        wake.update_video(video, Some(VideoEvent::Pause), true, false, true);
        wake.set_app_active(true);
        sync(&mut wake, &mut calls);
        assert_eq!(calls.last(), Some(&WakeAction::AllowSleep));
        assert!(!calls.contains(&WakeAction::KeepAwake));
    }

    #[test]
    fn owners_hold_the_screen_and_a_failed_sync_retries() {
        let mut wake = PlaybackScreenWake::new();
        wake.set_app_active(true);
        let owner = wake.acquire();
        assert_eq!(wake.take_sync_action(), Some(WakeAction::KeepAwake));
        assert_eq!(wake.take_sync_action(), None);

        wake.sync_failed();
        assert_eq!(wake.take_sync_action(), Some(WakeAction::KeepAwake));

        wake.release(owner);
        assert_eq!(wake.take_sync_action(), Some(WakeAction::AllowSleep));
    }
}
