//! Port of the pure state logic in
//! `src/renderer/components/PasswordDialog/PasswordDialog.vue`.
//!
//! The caller owns rendering, focus/selection, the store and the async
//! `verifyPassword`/`isHashedPassword` helpers; this module models the
//! dialog's refs and the decisions around a verification attempt.

/// i18n keys used by the dialog.
pub const TITLE_KEY: &str = "Settings.Password Dialog.Enter Password To Unlock";
pub const PASSWORD_LABEL_KEY: &str = "Settings.Password Dialog.Password";
pub const INCORRECT_KEY: &str = "Settings.Password Dialog.Incorrect Password";
pub const UNLOCK_KEY: &str = "Settings.Password Dialog.Unlock";
pub const UNLOCKING_KEY: &str = "Settings.Password Dialog.Unlocking";

/// Event emitted after a successful verification.
pub const UNLOCKED_EVENT: &str = "unlocked";

/// Outcome of a finished verification attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyOutcome {
    /// Password accepted. `upgrade_password` is true when the stored
    /// password was not hashed yet, so the caller dispatches
    /// `updateSettingsPassword` with the entered value before unlocking.
    Unlocked { upgrade_password: bool },
    /// Password rejected: show the error and select the input text.
    Invalid { select_input: bool },
}

/// The dialog's reactive state (`passwordValue`, `invalidPassword`,
/// `verifying`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PasswordDialog {
    pub password_value: String,
    pub invalid_password: bool,
    pub verifying: bool,
}

impl PasswordDialog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Unlock button disabled state: `passwordValue === '' || verifying`.
    /// A whitespace-only password still counts as entered, as in JS.
    pub fn unlock_disabled(&self) -> bool {
        self.password_value.is_empty() || self.verifying
    }

    /// Unlock button label key, switching while verifying.
    pub fn unlock_label_key(&self) -> &'static str {
        if self.verifying {
            UNLOCKING_KEY
        } else {
            UNLOCK_KEY
        }
    }

    /// `handlePasswordChange`: typing updates the value and clears the
    /// invalid flag, even if the new value is empty.
    pub fn handle_password_change(&mut self, value: impl Into<String>) {
        self.password_value = value.into();
        self.invalid_password = false;
    }

    /// Start of `handlePasswordInput`. Returns false when the attempt is
    /// ignored (already verifying or empty password), leaving state
    /// untouched; otherwise clears the invalid flag, sets `verifying`
    /// and the caller runs the async verification.
    pub fn begin_verify(&mut self) -> bool {
        if self.verifying || self.password_value.is_empty() {
            return false;
        }
        self.invalid_password = false;
        self.verifying = true;
        true
    }

    /// Successful return from `verifyPassword`. `verified` is its result
    /// and `stored_is_hashed` is `isHashedPassword(settingsPassword)`,
    /// which the JS only consults after a match. Always clears
    /// `verifying` (the JS `finally` block).
    pub fn finish_verify(&mut self, verified: bool, stored_is_hashed: bool) -> VerifyOutcome {
        self.verifying = false;
        if verified {
            VerifyOutcome::Unlocked {
                upgrade_password: !stored_is_hashed,
            }
        } else {
            self.invalid_password = true;
            VerifyOutcome::Invalid { select_input: true }
        }
    }

    /// `verifyPassword` threw: the JS `finally` only clears `verifying`,
    /// so the invalid flag stays as `begin_verify` left it (false).
    pub fn finish_verify_error(&mut self) {
        self.verifying = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dialog_with(value: &str) -> PasswordDialog {
        PasswordDialog {
            password_value: value.to_owned(),
            ..PasswordDialog::new()
        }
    }

    #[test]
    fn initial_state_disables_unlock() {
        let dialog = PasswordDialog::new();
        assert!(dialog.unlock_disabled());
        assert_eq!(dialog.unlock_label_key(), UNLOCK_KEY);
        assert!(!dialog.invalid_password);
    }

    #[test]
    fn whitespace_password_counts_as_entered() {
        // JS compares against '' only, never trims.
        assert!(!dialog_with(" ").unlock_disabled());
        assert!(dialog_with("x").begin_verify());
    }

    #[test]
    fn begin_verify_ignored_when_empty_or_verifying() {
        let mut empty = PasswordDialog::new();
        empty.invalid_password = true;
        assert!(!empty.begin_verify());
        assert!(empty.invalid_password);
        assert!(!empty.verifying);

        let mut busy = dialog_with("secret");
        assert!(busy.begin_verify());
        assert!(!busy.begin_verify());
        assert!(busy.verifying);
    }

    #[test]
    fn typing_clears_invalid_flag() {
        let mut dialog = dialog_with("wrong");
        dialog.invalid_password = true;
        dialog.handle_password_change("wron");
        assert_eq!(dialog.password_value, "wron");
        assert!(!dialog.invalid_password);
        dialog.invalid_password = true;
        dialog.handle_password_change("");
        assert!(!dialog.invalid_password);
        assert!(dialog.unlock_disabled());
    }

    #[test]
    fn successful_verify_unlocks_and_maybe_upgrades() {
        let mut hashed = dialog_with("secret");
        assert!(hashed.begin_verify());
        assert_eq!(hashed.unlock_label_key(), UNLOCKING_KEY);
        assert!(hashed.unlock_disabled());
        assert_eq!(
            hashed.finish_verify(true, true),
            VerifyOutcome::Unlocked {
                upgrade_password: false
            }
        );
        assert!(!hashed.verifying);
        assert!(!hashed.invalid_password);

        let mut plain = dialog_with("secret");
        assert!(plain.begin_verify());
        assert_eq!(
            plain.finish_verify(true, false),
            VerifyOutcome::Unlocked {
                upgrade_password: true
            }
        );
    }

    #[test]
    fn failed_verify_marks_invalid_and_selects() {
        let mut dialog = dialog_with("wrong");
        assert!(dialog.begin_verify());
        assert_eq!(
            dialog.finish_verify(false, false),
            VerifyOutcome::Invalid { select_input: true }
        );
        assert!(dialog.invalid_password);
        assert!(!dialog.verifying);
        // The value is kept so the user can edit the selection.
        assert_eq!(dialog.password_value, "wrong");
        assert!(!dialog.unlock_disabled());
    }

    #[test]
    fn verify_error_only_clears_verifying() {
        let mut dialog = dialog_with("secret");
        dialog.invalid_password = true;
        assert!(dialog.begin_verify());
        assert!(!dialog.invalid_password);
        dialog.finish_verify_error();
        assert!(!dialog.verifying);
        assert!(!dialog.invalid_password);
    }

    #[test]
    fn retry_after_failure_clears_invalid_at_start() {
        let mut dialog = dialog_with("wrong");
        assert!(dialog.begin_verify());
        let _ = dialog.finish_verify(false, true);
        assert!(dialog.invalid_password);
        assert!(dialog.begin_verify());
        assert!(!dialog.invalid_password);
    }
}
