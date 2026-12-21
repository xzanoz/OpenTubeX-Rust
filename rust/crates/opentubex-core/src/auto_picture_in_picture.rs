//! Port of
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/autoPictureInPictureState.js`
//! (tested by `tests/unit/auto-picture-in-picture.test.mjs`).
//!
//! Pure state machine behind the automatic Picture-in-Picture triggers.
//! Toggling PiP is asynchronous (in Electron it round-trips through the main
//! process) and several triggers can fire within the same window transition,
//! so the decisions live here instead of being derived ad-hoc from the DOM.
//! The caller (Vue/Electron/Android) reports window, tab, and PiP events,
//! performs the toggles this module resolves, and owns the recheck timer.

/// How long a restore may still produce a stale blur before the blur trigger
/// is re-evaluated, in case the window never emits a focus event afterwards.
pub const BLUR_TRIGGER_RECHECK_DELAY_MS: u64 = 750;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoState {
    pub paused: bool,
    pub ended: bool,
}

pub fn can_enable_android_auto_picture_in_picture(
    enabled: bool,
    format: &str,
    video: Option<VideoState>,
) -> bool {
    enabled && format != "audio" && video.is_some_and(|video| !video.paused && !video.ended)
}

/// `None` means a background player must not update the global auto PiP
/// state; leaving a playing tab that was presented clears it (`Some(false)`).
pub fn resolve_android_auto_picture_in_picture_update(
    is_presented: bool,
    enabled: bool,
    format: &str,
    video: Option<VideoState>,
    was_presented: bool,
) -> Option<bool> {
    if !is_presented {
        return if was_presented { Some(false) } else { None };
    }
    Some(can_enable_android_auto_picture_in_picture(
        enabled, format, video,
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoPictureInPictureState {
    pub window_minimized: bool,
    pub window_focused: bool,
    /// Whether the current PiP window was opened automatically. Only then
    /// may it be closed again automatically, so a manually opened one is
    /// left alone.
    pub auto_pip_active: bool,
    /// Desired PiP state of a toggle that was requested but not observed yet.
    pub pending_pip_target: Option<bool>,
    /// A blur only counts as a trigger once the document has been focused
    /// since the last restore, see `apply_minimized_state`.
    pub blur_trigger_armed: bool,
    /// Whether the user closed an automatically opened PiP window while its
    /// trigger still applies, see `apply_picture_in_picture_state`.
    pub picture_in_picture_dismissed: bool,
}

impl Default for AutoPictureInPictureState {
    fn default() -> Self {
        Self {
            window_minimized: false,
            window_focused: true,
            auto_pip_active: false,
            pending_pip_target: None,
            blur_trigger_armed: true,
            picture_in_picture_dismissed: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerOptions {
    pub can_auto_pip: bool,
    pub is_active_tab: bool,
    pub trigger_on_tab_change: bool,
    pub trigger_on_minimize: bool,
    pub trigger_on_blur: bool,
}

pub fn should_auto_picture_in_picture(
    state: &AutoPictureInPictureState,
    options: TriggerOptions,
) -> bool {
    if !options.can_auto_pip {
        return false;
    }

    // An in-app tab change is handled by the 'tab' trigger. Window minimize /
    // blur only apply while this is the presented tab, so background tabs
    // don't spuriously enter PiP.
    let tab_hidden = options.trigger_on_tab_change && !options.is_active_tab;
    let minimized = options.is_active_tab && options.trigger_on_minimize && state.window_minimized;
    let blurred = options.is_active_tab
        && options.trigger_on_blur
        && !state.window_focused
        && state.blur_trigger_armed;

    tab_hidden || minimized || blurred
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoPictureInPictureAction {
    Enter,
    Exit,
    Wait,
    None,
}

pub fn resolve_auto_picture_in_picture_action(
    state: &mut AutoPictureInPictureState,
    want_pip: bool,
    in_pip: bool,
) -> AutoPictureInPictureAction {
    if let Some(pending) = state.pending_pip_target {
        // Requesting another toggle before the previous one landed would
        // cancel it out, e.g. when blur and minimize both fire while
        // minimizing the window.
        if pending != in_pip {
            return AutoPictureInPictureAction::Wait;
        }
        state.pending_pip_target = None;
    }

    // Once the trigger stops applying, a dismissal from that trigger is spent.
    if !want_pip {
        state.picture_in_picture_dismissed = false;
    }

    if want_pip && !in_pip {
        return if state.picture_in_picture_dismissed {
            AutoPictureInPictureAction::None
        } else {
            AutoPictureInPictureAction::Enter
        };
    }

    if !want_pip && in_pip && state.auto_pip_active {
        return AutoPictureInPictureAction::Exit;
    }

    AutoPictureInPictureAction::None
}

/// `automatic` defaults to `target` in the JS options object; pass it
/// explicitly here.
pub fn mark_picture_in_picture_requested(
    state: &mut AutoPictureInPictureState,
    target: bool,
    automatic: bool,
) {
    state.pending_pip_target = Some(target);
    state.auto_pip_active = target && automatic;
}

pub fn mark_picture_in_picture_request_failed(state: &mut AutoPictureInPictureState) {
    state.pending_pip_target = None;
    state.auto_pip_active = false;
}

pub fn apply_focus_state(state: &mut AutoPictureInPictureState, focused: bool) {
    state.window_focused = focused;
    if focused {
        state.blur_trigger_armed = true;
    }
}

pub fn apply_minimized_state(state: &mut AutoPictureInPictureState, minimized: bool) {
    state.window_minimized = minimized;
    if !minimized {
        // Restoring/showing the app makes its document the active
        // application surface. Keep the stale blur emitted while minimizing
        // (or while the PiP window that is being closed hands focus back)
        // from holding an automatically opened PiP window open forever, or
        // from reopening it right after the restore closed it.
        state.window_focused = true;
        state.blur_trigger_armed = false;
    }
}

/// Records an observed PiP transition. `trigger_active` is whether an
/// automatic trigger applies at the time of the transition. Returns whether
/// the triggers should be re-evaluated.
pub fn apply_picture_in_picture_state(
    state: &mut AutoPictureInPictureState,
    in_pip: bool,
    trigger_active: bool,
) -> bool {
    let was_requested = state.pending_pip_target == Some(in_pip);
    state.pending_pip_target = None;

    if !in_pip {
        state.auto_pip_active = false;
        // A PiP window closed by the user must not be reopened by a trigger
        // that is still active, so remember the dismissal until that trigger
        // stops applying and let only a requested close settle the state
        // right away. Without an active trigger there is nothing to dismiss:
        // "Back to tab" focuses the window before the close is reported, and
        // a dismissal recorded then would swallow the next blur.
        state.picture_in_picture_dismissed = !was_requested && trigger_active;

        return was_requested;
    }

    state.picture_in_picture_dismissed = false;

    true
}

#[cfg(test)]
mod tests {
    use super::AutoPictureInPictureAction::*;
    use super::*;

    const ALL_TRIGGERS: TriggerOptions = TriggerOptions {
        can_auto_pip: true,
        is_active_tab: true,
        trigger_on_tab_change: true,
        trigger_on_minimize: true,
        trigger_on_blur: true,
    };

    /// Mirrors the composable: resolve an action, request the matching
    /// toggle and report which toggles the player would have been asked to
    /// perform.
    struct Player {
        state: AutoPictureInPictureState,
        options: TriggerOptions,
        in_pip: bool,
        toggles: Vec<AutoPictureInPictureAction>,
    }

    impl Player {
        fn new(state: AutoPictureInPictureState) -> Self {
            Self {
                state,
                options: ALL_TRIGGERS,
                in_pip: false,
                toggles: Vec::new(),
            }
        }

        fn update(&mut self) -> AutoPictureInPictureAction {
            let want_pip = should_auto_picture_in_picture(&self.state, self.options);
            let action =
                resolve_auto_picture_in_picture_action(&mut self.state, want_pip, self.in_pip);
            if action == Enter || action == Exit {
                mark_picture_in_picture_requested(
                    &mut self.state,
                    action == Enter,
                    action == Enter,
                );
                self.toggles.push(action);
            }
            action
        }

        /// Applies a previously requested toggle, as the async PiP
        /// transition would.
        fn settle(&mut self) -> bool {
            self.in_pip = !self.in_pip;
            let trigger_active = should_auto_picture_in_picture(&self.state, self.options);
            if apply_picture_in_picture_state(&mut self.state, self.in_pip, trigger_active) {
                self.update();
            }
            self.in_pip
        }

        fn closed_by_user(&mut self) {
            self.in_pip = false;
            let trigger_active = should_auto_picture_in_picture(&self.state, self.options);
            if apply_picture_in_picture_state(&mut self.state, false, trigger_active) {
                self.update();
            }
        }
    }

    #[test]
    fn android_auto_pip_is_enabled_only_while_a_video_is_actively_playing() {
        let playing = Some(VideoState {
            paused: false,
            ended: false,
        });
        assert!(!can_enable_android_auto_picture_in_picture(
            true,
            "video",
            Option::None
        ));
        assert!(!can_enable_android_auto_picture_in_picture(
            true,
            "video",
            Some(VideoState {
                paused: true,
                ended: false
            })
        ));
        assert!(!can_enable_android_auto_picture_in_picture(
            true,
            "video",
            Some(VideoState {
                paused: false,
                ended: true
            })
        ));
        assert!(!can_enable_android_auto_picture_in_picture(
            false, "video", playing
        ));
        assert!(!can_enable_android_auto_picture_in_picture(
            true, "audio", playing
        ));
        assert!(can_enable_android_auto_picture_in_picture(
            true, "video", playing
        ));
    }

    #[test]
    fn background_android_players_cannot_update_the_global_auto_pip_state() {
        let playing = Some(VideoState {
            paused: false,
            ended: false,
        });
        assert_eq!(
            resolve_android_auto_picture_in_picture_update(false, true, "video", playing, false),
            Option::None
        );
        assert_eq!(
            resolve_android_auto_picture_in_picture_update(true, true, "video", playing, false),
            Some(true)
        );
    }

    #[test]
    fn leaving_a_playing_android_video_tab_clears_its_automatic_pip_state() {
        let playing = Some(VideoState {
            paused: false,
            ended: false,
        });
        assert_eq!(
            resolve_android_auto_picture_in_picture_update(false, true, "video", playing, true),
            Some(false)
        );
    }

    // Regression (#492, #265): with the blur trigger enabled, restoring the
    // window closed the PiP window but a stale blur reopened it right away.
    #[test]
    fn restoring_the_window_does_not_let_a_stale_blur_reopen_pip() {
        let mut player = Player::new(AutoPictureInPictureState::default());

        // Minimizing blurs the window first, which opens PiP.
        apply_focus_state(&mut player.state, false);
        player.update();
        apply_minimized_state(&mut player.state, true);
        player.update();
        player.settle();
        assert!(player.in_pip);
        assert_eq!(player.toggles, [Enter]);

        // Restoring closes it again.
        apply_minimized_state(&mut player.state, false);
        player.update();
        player.settle();
        assert!(!player.in_pip);
        assert_eq!(player.toggles, [Enter, Exit]);

        // A blur delivered while the window manager hands focus back must
        // not count.
        apply_focus_state(&mut player.state, false);
        player.update();
        assert!(!player.in_pip);
        assert_eq!(player.toggles, [Enter, Exit]);
    }

    #[test]
    fn the_blur_trigger_works_again_once_the_window_was_really_focused() {
        let mut player = Player::new(AutoPictureInPictureState::default());

        apply_minimized_state(&mut player.state, true);
        player.update();
        player.settle();
        apply_minimized_state(&mut player.state, false);
        player.update();
        player.settle();
        assert!(!player.in_pip);

        apply_focus_state(&mut player.state, true);
        apply_focus_state(&mut player.state, false);
        player.update();
        player.settle();
        assert!(player.in_pip);
        assert_eq!(player.toggles, [Enter, Exit, Enter]);
    }

    // Regression (#492): blur and minimize fire within the same window
    // transition, and PiP toggling is asynchronous, so both triggers used to
    // request a toggle.
    #[test]
    fn a_second_trigger_does_not_cancel_out_the_requested_toggle() {
        let mut player = Player::new(AutoPictureInPictureState::default());

        apply_focus_state(&mut player.state, false);
        assert_eq!(player.update(), Enter);

        // The window is reported as minimized before the PiP window has
        // opened.
        apply_minimized_state(&mut player.state, true);
        assert_eq!(player.update(), Wait);
        assert_eq!(player.toggles, [Enter]);

        player.settle();
        assert!(player.in_pip);
        assert_eq!(player.toggles, [Enter]);
    }

    #[test]
    fn a_restore_while_the_pip_request_is_still_in_flight_closes_pip_once() {
        let mut player = Player::new(AutoPictureInPictureState::default());

        apply_minimized_state(&mut player.state, true);
        assert_eq!(player.update(), Enter);

        apply_minimized_state(&mut player.state, false);
        assert_eq!(player.update(), Wait);

        // The pending enter lands, so the settled state re-evaluates and
        // closes it.
        player.settle();
        assert!(player.in_pip);
        assert_eq!(player.toggles, [Enter, Exit]);

        player.settle();
        assert!(!player.in_pip);
    }

    #[test]
    fn pip_closed_by_the_user_is_not_reopened_by_an_active_trigger() {
        let mut player = Player::new(AutoPictureInPictureState::default());

        apply_minimized_state(&mut player.state, true);
        player.update();
        player.settle();
        assert!(player.in_pip);

        player.closed_by_user();
        assert!(!player.in_pip);
        assert_eq!(player.toggles, [Enter]);

        // A later re-evaluation (the player refreshes on `canplay`, focus
        // changes and tab switches) must not reopen what the user just
        // closed.
        player.update();
        assert!(!player.in_pip);
        assert_eq!(player.toggles, [Enter]);

        // Restoring ends the trigger, so the next one may open PiP again.
        apply_minimized_state(&mut player.state, false);
        player.update();
        apply_minimized_state(&mut player.state, true);
        player.update();
        player.settle();
        assert!(player.in_pip);
        assert_eq!(player.toggles, [Enter, Enter]);
    }

    // Regression: "Back to tab" focuses the window before the PiP close is
    // reported, so the close counted as a dismissal of the blur trigger and
    // the next window switch did not open PiP.
    #[test]
    fn closing_pip_after_the_window_regained_focus_does_not_block_the_next_blur() {
        let mut player = Player::new(AutoPictureInPictureState::default());

        // The user opens PiP and clicks into its window.
        player.settle();
        apply_focus_state(&mut player.state, false);
        player.update();
        assert_eq!(player.toggles, []);

        // "Back to tab" focuses the main window, then closes PiP.
        apply_focus_state(&mut player.state, true);
        player.update();
        player.closed_by_user();
        assert!(!player.in_pip);

        apply_focus_state(&mut player.state, false);
        player.update();
        player.settle();
        assert!(player.in_pip);
        assert_eq!(player.toggles, [Enter]);
    }

    #[test]
    fn pip_opened_by_the_user_is_not_closed_on_restore() {
        let mut player = Player::new(AutoPictureInPictureState::default());

        // A manual PiP transition arrives without a matching request.
        player.settle();
        assert!(player.in_pip);
        assert_eq!(player.toggles, []);

        apply_minimized_state(&mut player.state, true);
        player.update();
        apply_minimized_state(&mut player.state, false);
        player.update();
        assert!(player.in_pip);
        assert_eq!(player.toggles, []);
    }

    #[test]
    fn window_minimize_and_blur_only_trigger_for_the_presented_tab() {
        let state = AutoPictureInPictureState {
            window_minimized: true,
            window_focused: false,
            ..Default::default()
        };
        let options = TriggerOptions {
            is_active_tab: false,
            trigger_on_tab_change: false,
            ..ALL_TRIGGERS
        };
        assert!(!should_auto_picture_in_picture(&state, options));
        assert!(should_auto_picture_in_picture(
            &state,
            TriggerOptions {
                trigger_on_tab_change: true,
                ..options
            }
        ));
    }
}
