//! Platform retry/verify button logic, ported from
//! `src/renderer/components/PlatformRetryButton/PlatformRetryButton.vue`.
//!
//! Caller boundary: rendering the `FtButton`, opening the browser check
//! (`passBrowserCheck`), logging its failure, and emitting `retry` stay
//! with the caller. This module owns which button shows and the `verify`
//! state machine: the guard against re-entry and errors that cannot pass
//! a browser check, and that `retry` is emitted after every started
//! verification, however it ended.

pub const VERIFY_LABEL_KEY: &str = "Platforms.Verify";
pub const VERIFY_ICON: [&str; 2] = ["fas", "shield-halved"];
pub const RETRY_LABEL_KEY: &str = "User Playlists.SinglePlaylistView.Retry";
pub const RETRY_ICON: [&str; 2] = ["fas", "arrows-rotate"];

/// Which button the template renders. A browser check fails every retry
/// until the user passes it, so a passable error shows Verify instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// Verify, disabled while a verification is running.
    Verify {
        disabled: bool,
    },
    Retry,
}

pub fn button_kind(can_pass_browser_check: bool, verifying: bool) -> ButtonKind {
    if can_pass_browser_check {
        ButtonKind::Verify {
            disabled: verifying,
        }
    } else {
        ButtonKind::Retry
    }
}

/// What a click on Verify should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyAction {
    /// Already verifying, or the error cannot pass a browser check:
    /// return without emitting anything.
    Ignored,
    /// Run `passBrowserCheck(error)`, then report through
    /// [`RetryButton::finish_verify`].
    StartVerify,
}

/// The component's `verifying` ref and its `verify` function.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RetryButton {
    verifying: bool,
}

impl RetryButton {
    pub fn new() -> Self {
        Self { verifying: false }
    }

    pub fn is_verifying(self) -> bool {
        self.verifying
    }

    pub fn button_kind(self, can_pass_browser_check: bool) -> ButtonKind {
        button_kind(can_pass_browser_check, self.verifying)
    }

    /// The start of `verify`: the guard, then `verifying = true`.
    pub fn verify(&mut self, can_pass_browser_check: bool) -> VerifyAction {
        if self.verifying || !can_pass_browser_check {
            return VerifyAction::Ignored;
        }
        self.verifying = true;
        VerifyAction::StartVerify
    }

    /// The end of `verify`: `verifying` resets in `finally`, and `retry`
    /// is emitted even when the check failed or the user closed the
    /// window, as the page may have loaded without a check. Returns
    /// whether to emit `retry`; a finish without a start emits nothing.
    pub fn finish_verify(&mut self) -> bool {
        if !self.verifying {
            return false;
        }
        self.verifying = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passable_error_shows_verify_otherwise_retry() {
        assert_eq!(
            button_kind(true, false),
            ButtonKind::Verify { disabled: false }
        );
        assert_eq!(
            button_kind(true, true),
            ButtonKind::Verify { disabled: true }
        );
        assert_eq!(button_kind(false, false), ButtonKind::Retry);
        // Verifying cannot be true for an unpassable error through the
        // guard, but the template would still show Retry.
        assert_eq!(button_kind(false, true), ButtonKind::Retry);
    }

    #[test]
    fn verify_runs_once_then_emits_retry() {
        let mut button = RetryButton::new();
        assert_eq!(button.verify(true), VerifyAction::StartVerify);
        assert!(button.is_verifying());
        assert_eq!(
            button.button_kind(true),
            ButtonKind::Verify { disabled: true }
        );
        // Re-entry while verifying is ignored, with no extra emit later.
        assert_eq!(button.verify(true), VerifyAction::Ignored);
        assert!(button.finish_verify());
        assert!(!button.is_verifying());
        assert!(!button.finish_verify());
    }

    #[test]
    fn unpassable_error_never_starts_or_emits() {
        let mut button = RetryButton::new();
        assert_eq!(button.verify(false), VerifyAction::Ignored);
        assert!(!button.is_verifying());
        assert!(!button.finish_verify());
    }

    #[test]
    fn retry_is_emitted_after_failure_too_and_verify_can_run_again() {
        let mut button = RetryButton::default();
        assert_eq!(button.verify(true), VerifyAction::StartVerify);
        // The caller logs the failure; the emit happens regardless.
        assert!(button.finish_verify());
        assert_eq!(button.verify(true), VerifyAction::StartVerify);
        assert!(button.finish_verify());
    }
}
