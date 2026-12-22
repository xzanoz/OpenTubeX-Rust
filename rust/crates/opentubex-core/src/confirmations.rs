//! Port of the pure prompt decisions in `src/main/confirmations.js`.
//!
//! Caller boundary: Electron dialogs and IPC, reading and writing settings,
//! translation, hiding the window to the tray, and counting running
//! downloads stay with the caller. This module holds the setting keys, the
//! prompt specifications (translation keys and button order), response
//! interpretation, and the once-at-a-time prompt bookkeeping. No JavaScript
//! unit test covers this file directly, so the tests follow the source.

/// Bulk tab actions at or above this count ask first
/// (`MULTIPLE_TABS_CONFIRM_THRESHOLD` in `src/constants.js`).
pub const MULTIPLE_TABS_CONFIRM_THRESHOLD: usize = 5;

/// Setting keys of the confirmation preferences.
pub const CONFIRM_CLOSE_APP_KEY: &str = "confirmCloseApp";
pub const CONFIRM_QUIT_WITH_RUNNING_DOWNLOADS_KEY: &str = "confirmQuitWithRunningDownloads";
pub const CONFIRM_CLOSE_WINDOW_WITH_MULTIPLE_TABS_KEY: &str = "confirmCloseWindowWithMultipleTabs";

/// Bulk tab actions that can ask for confirmation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultipleTabsAction {
    Close,
    Load,
    Unload,
}

impl MultipleTabsAction {
    pub fn as_str(self) -> &'static str {
        match self {
            MultipleTabsAction::Close => "close",
            MultipleTabsAction::Load => "load",
            MultipleTabsAction::Unload => "unload",
        }
    }

    pub fn setting_key(self) -> &'static str {
        match self {
            MultipleTabsAction::Close => "confirmCloseMultipleTabs",
            MultipleTabsAction::Load => "confirmLoadMultipleTabs",
            MultipleTabsAction::Unload => "confirmUnloadMultipleTabs",
        }
    }
}

/// A confirmation setting as read: only a stored boolean counts, anything
/// else (missing, wrong type, read failure) falls back to the default.
pub fn resolve_setting(stored: Option<bool>, default: bool) -> bool {
    stored.unwrap_or(default)
}

/// The multiple-tabs setting for a window: its active profile's own value
/// replaces the saved one when the profile has the key at all, even with a
/// non-boolean value, which then falls back to the default.
pub fn resolve_multiple_tabs_setting(
    profile_has_key: bool,
    profile_value: Option<bool>,
    saved: Option<bool>,
    default: bool,
) -> bool {
    if profile_has_key {
        resolve_setting(profile_value, default)
    } else {
        resolve_setting(saved, default)
    }
}

/// A native prompt as translation keys in button order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    pub title_key: &'static str,
    pub message_key: &'static str,
    pub detail_keys: Vec<&'static str>,
    pub button_keys: Vec<&'static str>,
    pub default_id: usize,
    pub cancel_id: usize,
}

/// What confirming closing the app does before any prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloseApp {
    /// Quitting already, quit already confirmed, or no confirmation applies.
    Allow,
    /// A quit prompt is already open; share its answer.
    JoinPrompt,
    /// Hiding keeps downloads running, so skip the prompt and hide.
    HideWindow,
    /// Show this prompt.
    Prompt(Prompt),
}

/// Inputs of the close-app decision, after the settings were read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloseAppInput {
    pub is_quitting: bool,
    pub is_quit_confirmed: bool,
    pub prompt_in_progress: bool,
    pub confirm_close: bool,
    pub confirm_downloads: bool,
    pub running_download_count: usize,
    pub allow_hide_window: bool,
    pub hide_without_prompt: bool,
}

pub fn close_app(input: CloseAppInput) -> CloseApp {
    if input.is_quitting || input.is_quit_confirmed {
        return CloseApp::Allow;
    }
    if input.prompt_in_progress {
        return CloseApp::JoinPrompt;
    }
    if !input.confirm_close && input.hide_without_prompt {
        return CloseApp::HideWindow;
    }
    if !input.confirm_close && !input.confirm_downloads {
        return CloseApp::Allow;
    }
    // The caller re-checks `prompt_in_progress` after reading the settings,
    // since another close may have opened the prompt meanwhile.
    let mut detail_keys = Vec::new();
    if input.confirm_downloads {
        detail_keys.push("Close Confirmation.Downloads Continue Later");
    }
    if input.allow_hide_window {
        detail_keys.push("Close Confirmation.Background Sync Warning");
    }
    detail_keys.push("Confirmations.Settings Hint");
    let button_keys = if input.allow_hide_window {
        vec![
            "Close Confirmation.Quit",
            "Close Confirmation.Hide Window",
            "Cancel",
            "Close Confirmation.Never Ask Again",
        ]
    } else {
        vec![
            "Close Confirmation.Quit",
            "Cancel",
            "Close Confirmation.Never Ask Again",
        ]
    };
    CloseApp::Prompt(Prompt {
        title_key: "Close Confirmation.Title",
        message_key: if input.confirm_downloads {
            "Close Confirmation.Running Downloads Message"
        } else {
            "Close Confirmation.Message"
        },
        detail_keys,
        button_keys,
        default_id: 1,
        cancel_id: if input.allow_hide_window { 2 } else { 1 },
    })
}

/// Whether the downloads confirmation applies: downloads are running and
/// its setting is on. Only quitting asks; hiding keeps them running.
pub fn confirm_downloads(running_download_count: usize, setting: bool) -> bool {
    running_download_count > 0 && setting
}

/// What a close-app prompt answer does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseAppResponse {
    /// Quit, and skip later quit prompts.
    Quit,
    /// Hide the window instead of quitting.
    HideWindow,
    /// Disable the setting that asked, then quit (or hide, when hiding was
    /// the no-prompt path). The other confirmation still applies later.
    NeverAskAgain {
        setting_key: &'static str,
        hide: bool,
    },
    /// Stay open.
    Cancel,
}

pub fn close_app_response(
    response: usize,
    allow_hide_window: bool,
    confirm_downloads: bool,
    hide_without_prompt: bool,
) -> CloseAppResponse {
    if allow_hide_window && response == 1 {
        return CloseAppResponse::HideWindow;
    }
    if response == if allow_hide_window { 3 } else { 2 } {
        return CloseAppResponse::NeverAskAgain {
            setting_key: if confirm_downloads {
                CONFIRM_QUIT_WITH_RUNNING_DOWNLOADS_KEY
            } else {
                CONFIRM_CLOSE_APP_KEY
            },
            hide: hide_without_prompt,
        };
    }
    if response == 0 {
        return CloseAppResponse::Quit;
    }
    CloseAppResponse::Cancel
}

/// Restart prompt, shown only when downloads are running and the setting
/// is on; cancelling keeps the setting that needed the restart unsaved.
pub fn restart_prompt(running_download_count: usize, setting: bool) -> Option<Prompt> {
    if running_download_count == 0 || !setting {
        return None;
    }
    Some(Prompt {
        title_key: "Restart Confirmation.Title",
        message_key: "Restart Confirmation.Message",
        detail_keys: vec![
            "Close Confirmation.Downloads Continue Later",
            "Confirmations.Settings Hint",
        ],
        button_keys: vec!["Yes, Restart", "Cancel", "Confirmations.Never Ask Again"],
        default_id: 1,
        cancel_id: 1,
    })
}

/// What a restart prompt answer does: anything but Cancel restarts, and
/// Never Ask Again also disables the downloads confirmation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestartResponse {
    pub restart: bool,
    pub disable_setting: bool,
}

pub fn restart_response(response: usize) -> RestartResponse {
    RestartResponse {
        restart: response != 1,
        disable_setting: response == 2,
    }
}

/// What confirming closing a window with multiple tabs does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloseWindow {
    Allow,
    JoinPrompt,
    Prompt(Prompt),
}

pub fn close_window(is_quitting: bool, setting: bool, prompt_in_progress: bool) -> CloseWindow {
    if is_quitting || !setting {
        return CloseWindow::Allow;
    }
    if prompt_in_progress {
        return CloseWindow::JoinPrompt;
    }
    CloseWindow::Prompt(Prompt {
        title_key: "Close Window Confirmation.Title",
        message_key: "Close Window Confirmation.Message",
        detail_keys: vec!["Confirmations.Settings Hint"],
        button_keys: vec![
            "Close Window Confirmation.Close Window",
            "Cancel",
            "Confirmations.Never Ask Again",
        ],
        default_id: 1,
        cancel_id: 1,
    })
}

/// What a close-window prompt answer does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloseWindowResponse {
    pub close: bool,
    pub disable_setting: bool,
}

pub fn close_window_response(response: usize) -> CloseWindowResponse {
    CloseWindowResponse {
        close: response == 0 || response == 2,
        disable_setting: response == 2,
    }
}

/// Windows with a close prompt already open, so each is asked once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowPrompts {
    window_ids: Vec<u64>,
}

impl WindowPrompts {
    pub fn new() -> WindowPrompts {
        WindowPrompts {
            window_ids: Vec::new(),
        }
    }

    /// Whether this window already has a prompt open.
    pub fn in_progress(&self, window_id: u64) -> bool {
        self.window_ids.contains(&window_id)
    }

    pub fn begin(&mut self, window_id: u64) {
        if !self.in_progress(window_id) {
            self.window_ids.push(window_id);
        }
    }

    pub fn finish(&mut self, window_id: u64) {
        self.window_ids.retain(|id| *id != window_id);
    }
}

/// What confirming a bulk tab action does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultipleTabs {
    /// Below the threshold, setting off, or no live window to ask.
    Allow,
    /// Ask the renderer.
    Prompt,
}

pub fn multiple_tabs(count: usize, setting: bool, window_live: bool) -> MultipleTabs {
    if count < MULTIPLE_TABS_CONFIRM_THRESHOLD || !setting || !window_live {
        MultipleTabs::Allow
    } else {
        MultipleTabs::Prompt
    }
}

/// Sequential request IDs for renderer prompts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestIds {
    count: u64,
}

impl RequestIds {
    pub fn new() -> RequestIds {
        RequestIds { count: 0 }
    }

    pub fn next(&mut self, action: MultipleTabsAction) -> String {
        self.count += 1;
        format!("{}-multiple-tabs-{}", action.as_str(), self.count)
    }
}

/// Whether a renderer answer finishes the prompt, and with what. Only the
/// window that was asked may answer, with its request ID; only a literal
/// `true` confirms.
pub fn multiple_tabs_answer(
    sender_matches: bool,
    request_id_matches: bool,
    confirmed: Option<bool>,
) -> Option<bool> {
    if sender_matches && request_id_matches {
        Some(confirmed == Some(true))
    } else {
        None
    }
}

/// Whether a navigation finishes the prompt unconfirmed: a crashed or
/// reloaded renderer loses it. Other documents are blocked and keep the
/// current renderer, so only a main-frame, non-in-place navigation to an
/// app URL counts.
pub fn navigation_cancels_prompt(is_main_frame: bool, is_in_place: bool, is_app_url: bool) -> bool {
    is_main_frame && !is_in_place && is_app_url
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close_input() -> CloseAppInput {
        CloseAppInput {
            is_quitting: false,
            is_quit_confirmed: false,
            prompt_in_progress: false,
            confirm_close: true,
            confirm_downloads: false,
            running_download_count: 0,
            allow_hide_window: false,
            hide_without_prompt: false,
        }
    }

    #[test]
    fn settings_fall_back_to_the_default() {
        assert!(resolve_setting(Some(true), false));
        assert!(!resolve_setting(Some(false), true));
        assert!(resolve_setting(None, true));
        // A profile key replaces the saved value even when non-boolean.
        assert!(resolve_multiple_tabs_setting(true, None, Some(false), true));
        assert!(!resolve_multiple_tabs_setting(
            true,
            Some(false),
            Some(true),
            true
        ));
        assert!(resolve_multiple_tabs_setting(
            false,
            Some(false),
            Some(true),
            false
        ));
    }

    #[test]
    fn close_app_short_circuits() {
        let mut input = close_input();
        input.is_quitting = true;
        assert_eq!(close_app(input), CloseApp::Allow);
        input.is_quitting = false;
        input.is_quit_confirmed = true;
        assert_eq!(close_app(input), CloseApp::Allow);
        input.is_quit_confirmed = false;
        input.prompt_in_progress = true;
        assert_eq!(close_app(input), CloseApp::JoinPrompt);
        input.prompt_in_progress = false;
        input.confirm_close = false;
        input.hide_without_prompt = true;
        assert_eq!(close_app(input), CloseApp::HideWindow);
        input.hide_without_prompt = false;
        assert_eq!(close_app(input), CloseApp::Allow);
        // Downloads alone still prompt, unless hiding without a prompt.
        input.confirm_downloads = true;
        input.hide_without_prompt = true;
        assert_eq!(close_app(input), CloseApp::HideWindow);
    }

    #[test]
    fn close_app_prompt_shape() {
        let mut input = close_input();
        input.allow_hide_window = true;
        input.confirm_downloads = true;
        input.running_download_count = 2;
        match close_app(input) {
            CloseApp::Prompt(prompt) => {
                assert_eq!(
                    prompt.message_key,
                    "Close Confirmation.Running Downloads Message"
                );
                assert_eq!(prompt.detail_keys.len(), 3);
                assert_eq!(prompt.button_keys.len(), 4);
                assert_eq!(prompt.default_id, 1);
                assert_eq!(prompt.cancel_id, 2);
            }
            other => panic!("expected prompt, got {other:?}"),
        }
        match close_app(close_input()) {
            CloseApp::Prompt(prompt) => {
                assert_eq!(prompt.message_key, "Close Confirmation.Message");
                assert_eq!(prompt.detail_keys, vec!["Confirmations.Settings Hint"]);
                assert_eq!(prompt.button_keys.len(), 3);
                assert_eq!(prompt.cancel_id, 1);
            }
            other => panic!("expected prompt, got {other:?}"),
        }
        assert!(confirm_downloads(1, true));
        assert!(!confirm_downloads(0, true));
        assert!(!confirm_downloads(1, false));
    }

    #[test]
    fn close_app_responses() {
        assert_eq!(
            close_app_response(0, false, false, false),
            CloseAppResponse::Quit
        );
        assert_eq!(
            close_app_response(1, false, false, false),
            CloseAppResponse::Cancel
        );
        assert_eq!(
            close_app_response(2, false, false, false),
            CloseAppResponse::NeverAskAgain {
                setting_key: CONFIRM_CLOSE_APP_KEY,
                hide: false
            }
        );
        assert_eq!(
            close_app_response(1, true, false, false),
            CloseAppResponse::HideWindow
        );
        assert_eq!(
            close_app_response(2, true, false, false),
            CloseAppResponse::Cancel
        );
        assert_eq!(
            close_app_response(3, true, true, true),
            CloseAppResponse::NeverAskAgain {
                setting_key: CONFIRM_QUIT_WITH_RUNNING_DOWNLOADS_KEY,
                hide: true
            }
        );
    }

    #[test]
    fn restart_and_close_window_prompts() {
        assert_eq!(restart_prompt(0, true), None);
        assert_eq!(restart_prompt(1, false), None);
        assert!(restart_prompt(1, true).is_some());
        assert_eq!(
            restart_response(0),
            RestartResponse {
                restart: true,
                disable_setting: false
            }
        );
        assert_eq!(
            restart_response(1),
            RestartResponse {
                restart: false,
                disable_setting: false
            }
        );
        assert_eq!(
            restart_response(2),
            RestartResponse {
                restart: true,
                disable_setting: true
            }
        );

        assert_eq!(close_window(true, true, false), CloseWindow::Allow);
        assert_eq!(close_window(false, false, false), CloseWindow::Allow);
        assert_eq!(close_window(false, true, true), CloseWindow::JoinPrompt);
        assert!(matches!(
            close_window(false, true, false),
            CloseWindow::Prompt(_)
        ));
        assert!(close_window_response(0).close);
        assert!(!close_window_response(1).close);
        assert_eq!(
            close_window_response(2),
            CloseWindowResponse {
                close: true,
                disable_setting: true
            }
        );
    }

    #[test]
    fn window_prompts_are_once_at_a_time() {
        let mut prompts = WindowPrompts::new();
        assert!(!prompts.in_progress(1));
        prompts.begin(1);
        prompts.begin(1);
        prompts.begin(2);
        assert!(prompts.in_progress(1));
        prompts.finish(1);
        assert!(!prompts.in_progress(1));
        assert!(prompts.in_progress(2));
    }

    #[test]
    fn multiple_tabs_threshold_and_answers() {
        assert_eq!(multiple_tabs(4, true, true), MultipleTabs::Allow);
        assert_eq!(multiple_tabs(5, false, true), MultipleTabs::Allow);
        assert_eq!(multiple_tabs(5, true, false), MultipleTabs::Allow);
        assert_eq!(multiple_tabs(5, true, true), MultipleTabs::Prompt);

        let mut ids = RequestIds::new();
        assert_eq!(ids.next(MultipleTabsAction::Close), "close-multiple-tabs-1");
        assert_eq!(ids.next(MultipleTabsAction::Load), "load-multiple-tabs-2");
        assert_eq!(
            MultipleTabsAction::Unload.setting_key(),
            "confirmUnloadMultipleTabs"
        );

        assert_eq!(multiple_tabs_answer(true, true, Some(true)), Some(true));
        assert_eq!(multiple_tabs_answer(true, true, None), Some(false));
        assert_eq!(multiple_tabs_answer(false, true, Some(true)), None);
        assert_eq!(multiple_tabs_answer(true, false, Some(true)), None);

        assert!(navigation_cancels_prompt(true, false, true));
        assert!(!navigation_cancels_prompt(true, true, true));
        assert!(!navigation_cancels_prompt(false, false, true));
        assert!(!navigation_cancels_prompt(true, false, false));
    }
}
