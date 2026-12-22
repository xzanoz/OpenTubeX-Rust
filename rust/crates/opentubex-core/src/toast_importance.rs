//! Port of `src/renderer/helpers/toastImportance.js`.
//!
//! Caller boundary: `src/renderer/components/FtToast/FtToast.vue` owns the
//! toast event and the "only show important toasts" setting; this module only
//! classifies a toast from the fields the JS destructures.
//! No JS unit test imports this module directly, so the tests below are
//! derived from the branches of the source.

/// A toast button; only its icon matters here.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ToastButton<'a> {
    pub icon: Option<(&'a str, &'a str)>,
}

/// The toast fields the classification reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Toast<'a> {
    pub icon: Option<(&'a str, &'a str)>,
    pub buttons: Option<&'a [ToastButton<'a>]>,
    pub button_action: Option<&'a str>,
    pub important: Option<bool>,
}

/// Whether a toast still appears when the user only wants important
/// notifications: errors and warnings, toasts that ask for a decision through
/// buttons, and toasts marked important, such as reminders the user set up.
/// Confirmations that only offer Undo, by clicking the toast or an Undo
/// button, are routine.
pub fn is_important_toast(toast: &Toast) -> bool {
    toast.important == Some(true)
        // As in JS, a button without an icon counts: its icon name is
        // `undefined`, which is not the Undo icon.
        || toast
            .buttons
            .unwrap_or_default()
            .iter()
            .any(|button| button.icon.map(|icon| icon.1) != Some("arrow-rotate-left"))
        || toast.button_action.is_some()
        || matches!(
            toast.icon.map(|icon| icon.1),
            Some("circle-exclamation" | "triangle-exclamation")
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_and_undo_only_toasts_are_routine() {
        assert!(!is_important_toast(&Toast::default()));
        let undo = [ToastButton {
            icon: Some(("fas", "arrow-rotate-left")),
        }];
        assert!(!is_important_toast(&Toast {
            buttons: Some(&undo),
            ..Toast::default()
        }));
        assert!(!is_important_toast(&Toast {
            icon: Some(("fas", "check")),
            important: Some(false),
            ..Toast::default()
        }));
    }

    #[test]
    fn marked_important_and_button_actions_count() {
        assert!(is_important_toast(&Toast {
            important: Some(true),
            ..Toast::default()
        }));
        // JS checks `buttonAction != null`, so even an empty string counts.
        assert!(is_important_toast(&Toast {
            button_action: Some(""),
            ..Toast::default()
        }));
    }

    #[test]
    fn decision_buttons_count_including_iconless_ones() {
        let decision = [
            ToastButton {
                icon: Some(("fas", "arrow-rotate-left")),
            },
            ToastButton {
                icon: Some(("fas", "trash")),
            },
        ];
        assert!(is_important_toast(&Toast {
            buttons: Some(&decision),
            ..Toast::default()
        }));
        let iconless = [ToastButton { icon: None }];
        assert!(is_important_toast(&Toast {
            buttons: Some(&iconless),
            ..Toast::default()
        }));
    }

    #[test]
    fn error_and_warning_icons_count() {
        for name in ["circle-exclamation", "triangle-exclamation"] {
            assert!(is_important_toast(&Toast {
                icon: Some(("fas", name)),
                ..Toast::default()
            }));
        }
    }
}
