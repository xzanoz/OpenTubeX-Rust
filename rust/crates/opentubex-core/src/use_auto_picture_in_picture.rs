//! Port of
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/useAutoPictureInPicture.js`
//! (pure logic only).
//!
//! Caller boundary: Vue/store state, the Shaka UI controls (the documented
//! JS bridge), Electron/Capacitor/iOS PiP calls, DOM listeners, timers, and
//! the `autoPictureInPictureState` machine stay with the caller. It supplies
//! trigger/platform/video facts and performs the action returned here.

/// `HTMLMediaElement.HAVE_METADATA`, the stale-PiP recovery ready floor.
pub const HAVE_METADATA: u16 = 1;

/// Which automatic PiP triggers the setting enables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoPictureInPictureTriggers {
    pub tab: bool,
    pub minimize: bool,
    pub blur: bool,
}

impl AutoPictureInPictureTriggers {
    pub fn from_setting(triggers: &[&str]) -> Self {
        Self {
            tab: triggers.contains(&"tab"),
            minimize: triggers.contains(&"minimize"),
            blur: triggers.contains(&"blur"),
        }
    }

    /// `autoPipEnabled`: any trigger at all.
    pub fn enabled(self) -> bool {
        self.tab || self.minimize || self.blur
    }

    /// Tab changes only trigger when playback does not keep playing across
    /// navigation.
    pub fn trigger_on_tab_change(self, keep_playing_on_navigation: bool) -> bool {
        !keep_playing_on_navigation && self.tab
    }
}

/// `isActiveTab`: only an explicit `false` presentation deactivates it.
pub fn is_active_tab(tab_presented: Option<bool>) -> bool {
    tab_presented != Some(false)
}

/// `isPictureInPictureTabActive`: watch navigation wins when present.
pub fn is_picture_in_picture_tab_active(
    watch_navigation_presented: Option<bool>,
    active_tab: bool,
) -> bool {
    watch_navigation_presented.unwrap_or(active_tab)
}

/// `isAndroidPictureInPictureTarget`.
pub fn is_android_picture_in_picture_target(
    active_tab: bool,
    cross_tab_mini_player_presented: Option<bool>,
) -> bool {
    active_tab || cross_tab_mini_player_presented == Some(true)
}

/// `canAutoPipNow`. An automatic PiP window stays open when its video
/// pauses or ends, so `auto_pip_active` alone keeps it eligible.
pub fn can_auto_picture_in_picture_now(
    triggers_enabled: bool,
    format: &str,
    has_video_element: bool,
    auto_pip_active: bool,
    video_ended: bool,
    video_paused: bool,
) -> bool {
    triggers_enabled
        && format != "audio"
        && has_video_element
        && (auto_pip_active || (!video_ended && !video_paused))
}

/// iOS background-PiP enablement passed to `bindIosAutoPictureInPicture`.
pub fn ios_auto_picture_in_picture_enabled(
    mobile_auto_picture_in_picture: bool,
    android_picture_in_picture_target: bool,
    format: &str,
) -> bool {
    mobile_auto_picture_in_picture && android_picture_in_picture_target && format != "audio"
}

/// Initial minimized state when no saved state is handed over: Electron
/// starts un-minimized and follows native window events; other platforms
/// use app visibility.
pub fn initial_window_minimized(is_electron: bool, app_hidden: bool) -> bool {
    !is_electron && app_hidden
}

/// Which platform wiring `setupAutoPictureInPicture` installs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoPictureInPictureSetup {
    Ios,
    Capacitor,
    Electron,
    Web,
}

pub fn auto_picture_in_picture_setup(
    is_ios: bool,
    is_capacitor: bool,
    is_electron: bool,
) -> AutoPictureInPictureSetup {
    if is_ios {
        AutoPictureInPictureSetup::Ios
    } else if is_capacitor {
        AutoPictureInPictureSetup::Capacitor
    } else if is_electron {
        AutoPictureInPictureSetup::Electron
    } else {
        AutoPictureInPictureSetup::Web
    }
}

/// `updateAutoPip` platform gate: iOS is driven by UIKit before WebKit
/// visibility events, Android by the native auto-PiP configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoPictureInPictureUpdatePath {
    Skip,
    Android,
    Standard,
}

pub fn auto_picture_in_picture_update_path(
    is_ios: bool,
    is_android: bool,
) -> AutoPictureInPictureUpdatePath {
    if is_ios {
        AutoPictureInPictureUpdatePath::Skip
    } else if is_android {
        AutoPictureInPictureUpdatePath::Android
    } else {
        AutoPictureInPictureUpdatePath::Standard
    }
}

/// How `requestPictureInPicture` reaches the requested state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureInPictureRequest {
    /// Electron IPC `requestPiP(tabId, enabled)`.
    ElectronIpc,
    /// Shaka controls already match; nothing to toggle, still success.
    AlreadyInState,
    /// Shaka `togglePiP()`.
    ToggleControls,
    /// No Shaka UI: the request fails.
    NoUi,
}

pub fn picture_in_picture_request(
    is_electron: bool,
    has_electron_request_pip: bool,
    has_ui: bool,
    controls_pip_enabled: bool,
    enabled: bool,
) -> PictureInPictureRequest {
    if is_electron && has_electron_request_pip {
        PictureInPictureRequest::ElectronIpc
    } else if !has_ui {
        PictureInPictureRequest::NoUi
    } else if controls_pip_enabled == enabled {
        PictureInPictureRequest::AlreadyInState
    } else {
        PictureInPictureRequest::ToggleControls
    }
}

/// Whether an enter/exit action from the state machine may be requested.
/// Entering additionally requires `controls.isPiPAllowed()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureInPictureAction {
    Enter,
    Exit,
    None,
}

pub fn picture_in_picture_action_allowed(
    action: PictureInPictureAction,
    pip_allowed: bool,
) -> bool {
    match action {
        PictureInPictureAction::Enter => pip_allowed,
        PictureInPictureAction::Exit => true,
        PictureInPictureAction::None => false,
    }
}

/// Stale-PiP recovery decision in `recoverStalePictureInPicture`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StalePictureInPictureRecovery {
    /// No stale element, or another mounted tab owns it: keep updating.
    NotStale,
    /// Stale, but recovery must wait (already recovering, or no usable
    /// video yet); `updateAutoPip` returns without acting.
    Wait,
    /// Re-request PiP on the current video element.
    Recover,
}

/// `pip_element_connected` is `document.pictureInPictureElement?.isConnected`:
/// `None` (no element) and `Some(true)` are both not stale.
#[allow(clippy::too_many_arguments)]
pub fn stale_picture_in_picture_recovery(
    restore_pending: bool,
    pip_element_connected: Option<bool>,
    owner_tab_id: Option<&str>,
    tab_id: Option<&str>,
    owner_tab_still_mounted: bool,
    recovery_in_progress: bool,
    has_video_element: bool,
    video_ready_state: u16,
) -> StalePictureInPictureRecovery {
    if restore_pending
        || pip_element_connected != Some(false)
        || (owner_tab_id != tab_id && owner_tab_still_mounted)
    {
        return StalePictureInPictureRecovery::NotStale;
    }
    if recovery_in_progress || !has_video_element || video_ready_state < HAVE_METADATA {
        return StalePictureInPictureRecovery::Wait;
    }
    StalePictureInPictureRecovery::Recover
}

/// After a recovered PiP request: keep it only for an active automatic
/// trigger that was not torn down meanwhile, otherwise exit PiP again.
pub fn keep_recovered_picture_in_picture(keep_picture_in_picture: bool, torn_down: bool) -> bool {
    keep_picture_in_picture && !torn_down
}

/// Teardown disables Android auto-PiP when this tab is or was the target.
pub fn teardown_disables_android_auto_picture_in_picture(
    is_capacitor: bool,
    is_android_target: bool,
    was_android_target: bool,
) -> bool {
    is_capacitor && (is_android_target || was_android_target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triggers_from_setting() {
        let triggers = AutoPictureInPictureTriggers::from_setting(&["tab", "blur"]);
        assert!(triggers.enabled());
        assert!(triggers.trigger_on_tab_change(false));
        assert!(!triggers.trigger_on_tab_change(true));
        assert!(!AutoPictureInPictureTriggers::from_setting(&[]).enabled());
        assert!(AutoPictureInPictureTriggers::from_setting(&["minimize"]).enabled());
    }

    #[test]
    fn tab_activity() {
        assert!(is_active_tab(None));
        assert!(is_active_tab(Some(true)));
        assert!(!is_active_tab(Some(false)));
        assert!(!is_picture_in_picture_tab_active(Some(false), true));
        assert!(is_picture_in_picture_tab_active(None, true));
        assert!(is_android_picture_in_picture_target(false, Some(true)));
        assert!(!is_android_picture_in_picture_target(false, Some(false)));
        assert!(!is_android_picture_in_picture_target(false, None));
    }

    #[test]
    fn can_auto_pip_now() {
        assert!(can_auto_picture_in_picture_now(
            true, "video", true, false, false, false
        ));
        assert!(!can_auto_picture_in_picture_now(
            true, "audio", true, true, false, false
        ));
        assert!(!can_auto_picture_in_picture_now(
            false, "video", true, true, false, false
        ));
        assert!(!can_auto_picture_in_picture_now(
            true, "video", false, true, false, false
        ));
        // Paused/ended only blocks a fresh automatic PiP, not an open one.
        assert!(!can_auto_picture_in_picture_now(
            true, "video", true, false, false, true
        ));
        assert!(can_auto_picture_in_picture_now(
            true, "video", true, true, true, true
        ));
        assert!(ios_auto_picture_in_picture_enabled(true, true, "video"));
        assert!(!ios_auto_picture_in_picture_enabled(true, true, "audio"));
    }

    #[test]
    fn platform_paths() {
        assert!(!initial_window_minimized(true, true));
        assert!(initial_window_minimized(false, true));
        assert_eq!(
            auto_picture_in_picture_setup(true, true, true),
            AutoPictureInPictureSetup::Ios
        );
        assert_eq!(
            auto_picture_in_picture_setup(false, true, true),
            AutoPictureInPictureSetup::Capacitor
        );
        assert_eq!(
            auto_picture_in_picture_setup(false, false, true),
            AutoPictureInPictureSetup::Electron
        );
        assert_eq!(
            auto_picture_in_picture_setup(false, false, false),
            AutoPictureInPictureSetup::Web
        );
        assert_eq!(
            auto_picture_in_picture_update_path(true, true),
            AutoPictureInPictureUpdatePath::Skip
        );
        assert_eq!(
            auto_picture_in_picture_update_path(false, true),
            AutoPictureInPictureUpdatePath::Android
        );
        assert_eq!(
            auto_picture_in_picture_update_path(false, false),
            AutoPictureInPictureUpdatePath::Standard
        );
    }

    #[test]
    fn requests_and_actions() {
        assert_eq!(
            picture_in_picture_request(true, true, false, false, true),
            PictureInPictureRequest::ElectronIpc
        );
        assert_eq!(
            picture_in_picture_request(false, false, false, false, true),
            PictureInPictureRequest::NoUi
        );
        assert_eq!(
            picture_in_picture_request(false, false, true, true, true),
            PictureInPictureRequest::AlreadyInState
        );
        assert_eq!(
            picture_in_picture_request(false, false, true, false, true),
            PictureInPictureRequest::ToggleControls
        );
        assert!(!picture_in_picture_action_allowed(
            PictureInPictureAction::Enter,
            false
        ));
        assert!(picture_in_picture_action_allowed(
            PictureInPictureAction::Exit,
            false
        ));
        assert!(!picture_in_picture_action_allowed(
            PictureInPictureAction::None,
            true
        ));
    }

    #[test]
    fn stale_recovery() {
        let stale = |restore, connected, owner, mounted, busy, video, ready| {
            stale_picture_in_picture_recovery(
                restore,
                connected,
                owner,
                Some("me"),
                mounted,
                busy,
                video,
                ready,
            )
        };
        assert_eq!(
            stale(false, None, None, false, false, true, 4),
            StalePictureInPictureRecovery::NotStale
        );
        assert_eq!(
            stale(true, Some(false), None, false, false, true, 4),
            StalePictureInPictureRecovery::NotStale
        );
        assert_eq!(
            stale(false, Some(false), Some("other"), true, false, true, 4),
            StalePictureInPictureRecovery::NotStale
        );
        assert_eq!(
            stale(false, Some(false), Some("me"), true, false, true, 0),
            StalePictureInPictureRecovery::Wait
        );
        assert_eq!(
            stale(false, Some(false), None, false, true, true, 4),
            StalePictureInPictureRecovery::Wait
        );
        assert_eq!(
            stale(false, Some(false), None, false, false, true, 1),
            StalePictureInPictureRecovery::Recover
        );
        assert!(keep_recovered_picture_in_picture(true, false));
        assert!(!keep_recovered_picture_in_picture(true, true));
        assert!(teardown_disables_android_auto_picture_in_picture(
            true, false, true
        ));
        assert!(!teardown_disables_android_auto_picture_in_picture(
            false, true, true
        ));
    }
}
