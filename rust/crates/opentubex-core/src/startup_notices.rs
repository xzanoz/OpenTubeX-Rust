//! Port of `src/renderer/startup/startupNotices.js`: the previous
//! auto-sync notice and the outdated-WebView report.
//!
//! Caller boundary: showing the toast, translating its keys,
//! dispatching `setSyncServerAutoSync`, dismissing the notice, and
//! telling MainActivity through the Android bridge stay with the
//! caller, which also resolves `process.env.IS_ANDROID` and
//! `process.env.MIN_CHROME_VERSION` and hands over
//! `navigator.userAgent`. No JavaScript test covers this file, so
//! the tests follow the branches of the source.

/// i18n key of the notice message.
pub const NOTICE_MESSAGE_KEY: &str = "Settings.Sync Settings.Previous Auto Sync Notice";
/// i18n key of the dismiss button.
pub const DISMISS_LABEL_KEY: &str = "Dismiss";
/// i18n key of the enable button.
pub const ENABLE_LABEL_KEY: &str = "Settings.Sync Settings.Enable Automatic Sync";

/// One button of the notice toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoticeButton {
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    pub primary: bool,
}

/// The toast `showPreviousAutoSyncNotice` shows: it stays until the
/// user picks a button (`time: Infinity`, not dismissible), with
/// vertical buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoticeToast {
    pub message_key: &'static str,
    pub icon: [&'static str; 2],
    pub dismissible: bool,
    pub vertical_buttons: bool,
    pub buttons: [NoticeButton; 2],
}

pub fn notice_toast() -> NoticeToast {
    NoticeToast {
        message_key: NOTICE_MESSAGE_KEY,
        icon: ["fas", "arrows-rotate"],
        dismissible: false,
        vertical_buttons: true,
        buttons: [
            NoticeButton {
                label_key: DISMISS_LABEL_KEY,
                icon: ["fas", "xmark"],
                primary: false,
            },
            NoticeButton {
                label_key: ENABLE_LABEL_KEY,
                icon: ["fas", "arrows-rotate"],
                primary: true,
            },
        ],
    }
}

/// One effect of pressing a notice button, in source order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeEffect {
    /// `dismissAutoSyncNotice()`.
    DismissNotice,
    /// The `release` callback of `showAutoSyncNoticeOnce`.
    Release,
    /// `store.dispatch('setSyncServerAutoSync', true)`.
    EnableAutoSync,
    /// The error toast, carrying the caught error's message.
    ShowErrorToast {
        message: String,
        icon: [&'static str; 2],
    },
}

/// The dismiss button: dismiss, then release.
pub fn dismiss_effects() -> Vec<NoticeEffect> {
    vec![NoticeEffect::DismissNotice, NoticeEffect::Release]
}

/// The enable button once its dispatch settles. On success it
/// dismisses (which releases) and the `finally` releases again; on
/// failure it shows the error and the `finally` releases.
pub fn enable_effects(result: Result<(), String>) -> Vec<NoticeEffect> {
    match result {
        Ok(()) => vec![
            NoticeEffect::EnableAutoSync,
            NoticeEffect::DismissNotice,
            NoticeEffect::Release,
            NoticeEffect::Release,
        ],
        Err(message) => vec![
            NoticeEffect::EnableAutoSync,
            NoticeEffect::ShowErrorToast {
                message,
                icon: ["fas", "circle-exclamation"],
            },
            NoticeEffect::Release,
        ],
    }
}

/// Whether the WebView is older than the build targets, from
/// `/\bChrome\/(\d+)\./` on the user agent. MainActivity warns on
/// every launch until the renderer has started on it, because the
/// oldest ones cannot run the renderer at all.
pub fn is_outdated_web_view(is_android: bool, user_agent: &str, min_chrome_version: u64) -> bool {
    if !is_android {
        return false;
    }
    match chrome_major_version(user_agent) {
        Some(version) => version > 0 && version < min_chrome_version,
        None => false,
    }
}

fn chrome_major_version(user_agent: &str) -> Option<u64> {
    let bytes = user_agent.as_bytes();
    let mut start = 0;
    while let Some(found) = user_agent[start..].find("Chrome/") {
        let at = start + found;
        // `\b`: the character before must not be a word character.
        let boundary = at == 0 || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_');
        if boundary {
            let digits_start = at + "Chrome/".len();
            let digits_end = bytes[digits_start..]
                .iter()
                .position(|byte| !byte.is_ascii_digit())
                .map(|offset| digits_start + offset)
                .unwrap_or(bytes.len());
            if digits_end > digits_start && bytes.get(digits_end) == Some(&b'.') {
                return user_agent[digits_start..digits_end].parse().ok();
            }
        }
        start = at + 1;
    }
    None
}

/// What `reportOutdatedWebViewStart` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportPlan {
    /// Not an outdated WebView: stay silent.
    Nothing,
    /// Tell MainActivity, so it warns only once. A failed report is
    /// logged with this warning prefix and otherwise ignored.
    Report { failure_warning: &'static str },
}

pub fn report_plan(outdated_web_view: bool) -> ReportPlan {
    if outdated_web_view {
        ReportPlan::Report {
            failure_warning: "Could not report the outdated WebView",
        }
    } else {
        ReportPlan::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toast_shape_matches_the_source() {
        let toast = notice_toast();
        assert_eq!(toast.message_key, NOTICE_MESSAGE_KEY);
        assert!(!toast.dismissible && toast.vertical_buttons);
        assert!(!toast.buttons[0].primary && toast.buttons[1].primary);
        assert_eq!(toast.buttons[0].icon, ["fas", "xmark"]);
    }

    #[test]
    fn button_effects_follow_the_source_order() {
        assert_eq!(
            dismiss_effects(),
            vec![NoticeEffect::DismissNotice, NoticeEffect::Release]
        );
        assert_eq!(
            enable_effects(Ok(())),
            vec![
                NoticeEffect::EnableAutoSync,
                NoticeEffect::DismissNotice,
                NoticeEffect::Release,
                NoticeEffect::Release,
            ]
        );
        assert_eq!(
            enable_effects(Err("nope".to_string())),
            vec![
                NoticeEffect::EnableAutoSync,
                NoticeEffect::ShowErrorToast {
                    message: "nope".to_string(),
                    icon: ["fas", "circle-exclamation"],
                },
                NoticeEffect::Release,
            ]
        );
    }

    #[test]
    fn outdated_web_view_needs_android_and_an_old_chrome() {
        let old = "Mozilla/5.0 (Linux; Android 10) Chrome/90.0.4430.210 Mobile";
        let new = "Mozilla/5.0 (Linux; Android 14) Chrome/130.0.0.0 Mobile";
        assert!(is_outdated_web_view(true, old, 114));
        assert!(!is_outdated_web_view(true, new, 114));
        assert!(!is_outdated_web_view(false, old, 114));
        assert!(!is_outdated_web_view(true, "no browser here", 114));
        // No word boundary, no version, or no trailing dot: no match.
        assert!(!is_outdated_web_view(true, "xChrome/90.0", 114));
        assert!(!is_outdated_web_view(true, "Chrome/90", 114));
        assert!(!is_outdated_web_view(true, "Chrome/0.1", 114));
    }

    #[test]
    fn report_only_for_an_outdated_web_view() {
        assert_eq!(report_plan(false), ReportPlan::Nothing);
        assert!(matches!(report_plan(true), ReportPlan::Report { .. }));
    }
}
