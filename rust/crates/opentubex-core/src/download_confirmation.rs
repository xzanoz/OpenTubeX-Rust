//! Port of `src/renderer/helpers/translation/downloadConfirmation.js`.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source class and function.
//!
//! Caller boundary: showing the toast, translating its button label,
//! and the promise stay with the caller. This module keeps how long
//! the toast stays, what it contains, the confirmed flag the button
//! sets and closing resolves with, and the error thrown when a
//! download was not confirmed.

/// Long enough to read the size and decide, as translations wait for
/// the answer.
pub const CONFIRMATION_TIME_MS: u64 = 15_000;

/// The icon the toast and its Download button carry, as the source's
/// `['fas', 'download']`.
pub const CONFIRMATION_ICON: [&str; 2] = ["fas", "download"];

/// Thrown by translations whose download the user declined, by
/// automatic ones after the user declined it, and by automatic ones
/// that only use stored models, which need no error message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TranslationDownloadNotConfirmedError {
    /// Whether the user declined it just now, rather than the
    /// translation not asking.
    pub declined: bool,
}

impl TranslationDownloadNotConfirmedError {
    pub fn new(declined: bool) -> Self {
        Self { declined }
    }

    /// The source error's `name`.
    pub fn name(&self) -> &'static str {
        "TranslationDownloadNotConfirmedError"
    }

    /// The source error's `message`.
    pub fn message(&self) -> &'static str {
        "The language model download was not confirmed"
    }
}

impl std::fmt::Display for TranslationDownloadNotConfirmedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for TranslationDownloadNotConfirmedError {}

/// What the confirmation toast contains, apart from its translated
/// button label and the callbacks the caller wires to a
/// [`DownloadConfirmation`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadConfirmationToast {
    pub message: String,
    pub time_ms: u64,
    pub icon: [&'static str; 2],
    pub button_icon: [&'static str; 2],
    pub button_primary: bool,
}

pub fn download_confirmation_toast(message: String) -> DownloadConfirmationToast {
    DownloadConfirmationToast {
        message,
        time_ms: CONFIRMATION_TIME_MS,
        icon: CONFIRMATION_ICON,
        button_icon: CONFIRMATION_ICON,
        button_primary: true,
    }
}

/// Asking whether to download, which counts as declined once the toast
/// closes without the user choosing Download.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DownloadConfirmation {
    confirmed: bool,
}

impl DownloadConfirmation {
    pub fn new() -> Self {
        Self::default()
    }

    /// The Download button's action.
    pub fn confirm(&mut self) {
        self.confirmed = true;
    }

    /// The toast closing, resolving whether to download.
    pub fn close(self) -> bool {
        self.confirmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_without_choosing_download_counts_as_declined() {
        assert!(!DownloadConfirmation::new().close());
    }

    #[test]
    fn choosing_download_before_it_closes_confirms() {
        let mut confirmation = DownloadConfirmation::new();
        confirmation.confirm();
        assert!(confirmation.close());
    }

    #[test]
    fn the_toast_waits_long_enough_to_read_the_size() {
        let toast = download_confirmation_toast("Download the model (40 MB)?".to_string());
        assert_eq!(toast.message, "Download the model (40 MB)?");
        assert_eq!(toast.time_ms, 15_000);
        assert_eq!(toast.icon, ["fas", "download"]);
        assert_eq!(toast.button_icon, ["fas", "download"]);
        assert!(toast.button_primary);
    }

    #[test]
    fn the_error_says_whether_the_user_declined_just_now() {
        let declined = TranslationDownloadNotConfirmedError::new(true);
        assert!(declined.declined);
        assert_eq!(declined.name(), "TranslationDownloadNotConfirmedError");
        assert_eq!(
            declined.to_string(),
            "The language model download was not confirmed"
        );

        // The source constructor defaults `declined` to false.
        assert!(!TranslationDownloadNotConfirmedError::default().declined);
    }
}
