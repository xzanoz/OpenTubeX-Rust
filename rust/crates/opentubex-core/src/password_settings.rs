//! Password settings form logic, ported from
//! `src/renderer/components/Settings/Privacy/PasswordSettings.vue`.
//!
//! Caller boundary: the caller owns the store (`getSettingsPassword`,
//! dispatching `updateSettingsPassword`), the inputs and focus, and
//! the toast. It feeds the stored password and field values in and
//! applies the decisions below. No JavaScript unit test covers this
//! component, so the tests cover the source branches directly.

/// Toast message key when saving the password fails.
pub const FAILED_TO_SAVE_KEY: &str = "Settings.Password Settings.Failed to Save Password";

/// Which branch the template shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordView {
    /// A password is stored: only the remove button.
    Remove,
    /// No password stored: the set-password form.
    Form,
}

/// `hasStoredPassword`: any non-empty stored string counts, including
/// whitespace; nothing is trimmed.
pub fn has_stored_password(stored: &str) -> bool {
    !stored.is_empty()
}

/// The `v-if="hasStoredPassword"` branch choice.
pub fn password_view(stored: &str) -> PasswordView {
    if has_stored_password(stored) {
        PasswordView::Remove
    } else {
        PasswordView::Form
    }
}

/// The form state the component holds in refs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PasswordForm {
    pub password: String,
    pub confirmed_password: String,
    pub saving_password: bool,
}

impl PasswordForm {
    /// `canSetPassword`: not already saving, password non-empty, and
    /// both fields exactly equal.
    pub fn can_set_password(&self) -> bool {
        !self.saving_password
            && !self.password.is_empty()
            && self.password == self.confirmed_password
    }

    /// `passwordMismatch`: only once the confirmation is non-empty
    /// and differs; an empty confirmation is not yet a mismatch.
    pub fn password_mismatch(&self) -> bool {
        !self.confirmed_password.is_empty() && self.password != self.confirmed_password
    }

    /// Supporting text under the confirmation input: the mismatch
    /// message key, or empty.
    pub fn confirmation_supporting_text_key(&self) -> &'static str {
        if self.password_mismatch() {
            "Settings.Password Settings.Passwords Do Not Match"
        } else {
            ""
        }
    }

    /// `handleSetPassword` up to the dispatch: returns the password
    /// to dispatch and marks saving, or `None` when the guard
    /// returns early and nothing is dispatched.
    pub fn begin_set_password(&mut self) -> Option<String> {
        if !self.can_set_password() {
            return None;
        }
        self.saving_password = true;
        Some(self.password.clone())
    }

    /// `handleSetPassword` after the dispatch resolves: fields clear
    /// only on success, saving always clears (the `finally`), and a
    /// failure returns the toast message key to show.
    pub fn finish_set_password(&mut self, saved: bool) -> Option<&'static str> {
        let toast = if saved {
            self.password.clear();
            self.confirmed_password.clear();
            None
        } else {
            Some(FAILED_TO_SAVE_KEY)
        };
        self.saving_password = false;
        toast
    }

    /// `handleRemovePassword`: dispatch the empty password and clear
    /// both fields. The saving flag is untouched.
    pub fn remove_password(&mut self) -> &'static str {
        self.password.clear();
        self.confirmed_password.clear();
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(password: &str, confirmed: &str) -> PasswordForm {
        PasswordForm {
            password: password.to_string(),
            confirmed_password: confirmed.to_string(),
            saving_password: false,
        }
    }

    #[test]
    fn stored_password_branch_uses_non_empty_only() {
        assert_eq!(password_view("secret"), PasswordView::Remove);
        assert_eq!(password_view(" "), PasswordView::Remove);
        assert_eq!(password_view(""), PasswordView::Form);
        assert!(has_stored_password("\t"));
        assert!(!has_stored_password(""));
    }

    #[test]
    fn can_set_requires_matching_non_empty_and_not_saving() {
        assert!(form("abc", "abc").can_set_password());
        assert!(form(" ", " ").can_set_password());
        assert!(!form("", "").can_set_password());
        assert!(!form("abc", "abd").can_set_password());
        assert!(!form("abc", "").can_set_password());
        let mut saving = form("abc", "abc");
        saving.saving_password = true;
        assert!(!saving.can_set_password());
    }

    #[test]
    fn mismatch_needs_a_non_empty_confirmation() {
        assert!(form("abc", "abd").password_mismatch());
        assert!(form("", "a").password_mismatch());
        assert!(!form("abc", "").password_mismatch());
        assert!(!form("", "").password_mismatch());
        assert!(!form("abc", "abc").password_mismatch());
        assert_eq!(
            form("abc", "abd").confirmation_supporting_text_key(),
            "Settings.Password Settings.Passwords Do Not Match"
        );
        assert_eq!(form("abc", "").confirmation_supporting_text_key(), "");
    }

    #[test]
    fn set_password_dispatches_once_and_clears_on_success() {
        let mut f = form("abc", "abc");
        assert_eq!(f.begin_set_password().as_deref(), Some("abc"));
        assert!(f.saving_password);
        assert_eq!(f.begin_set_password(), None);
        assert_eq!(f.finish_set_password(true), None);
        assert_eq!(f.password, "");
        assert_eq!(f.confirmed_password, "");
        assert!(!f.saving_password);
    }

    #[test]
    fn failed_save_keeps_fields_and_returns_toast_key() {
        let mut f = form("abc", "abc");
        assert_eq!(f.begin_set_password().as_deref(), Some("abc"));
        assert_eq!(f.finish_set_password(false), Some(FAILED_TO_SAVE_KEY));
        assert_eq!(f.password, "abc");
        assert_eq!(f.confirmed_password, "abc");
        assert!(!f.saving_password);
    }

    #[test]
    fn guard_blocks_dispatch_without_touching_saving() {
        let mut f = form("", "");
        assert_eq!(f.begin_set_password(), None);
        assert!(!f.saving_password);
    }

    #[test]
    fn remove_dispatches_empty_and_clears_fields() {
        let mut f = form("abc", "abd");
        f.saving_password = true;
        assert_eq!(f.remove_password(), "");
        assert_eq!(f.password, "");
        assert_eq!(f.confirmed_password, "");
        assert!(f.saving_password);
    }
}
