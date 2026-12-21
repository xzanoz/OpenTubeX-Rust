//! Port of `showApiErrorToast` from `src/renderer/helpers/utils.js`.
//!
//! The DOM toast and clipboard stay with the caller: this only decides
//! whether a toast shows and what it carries. The toast's action copies
//! `error` to the clipboard.

pub const ERROR_TOAST_ICON: [&str; 2] = ["fas", "circle-exclamation"];

/// One toast per visible lifetime, however many features fail at once.
const TOAST_LIFETIME_MS: i64 = 10000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiErrorToast {
    pub message: String,
    pub time: i64,
    /// The error the toast's action copies to the clipboard.
    pub error: String,
    pub icon: [&'static str; 2],
}

#[derive(Clone, Debug, Default)]
pub struct ApiErrorToastThrottle {
    /// `None` mirrors the original's `-Infinity`: the first toast shows.
    last_shown_at: Option<i64>,
}

impl ApiErrorToastThrottle {
    pub fn new() -> Self {
        Self::default()
    }

    /// Shows a toast through `show` unless one showed within its visible
    /// lifetime. `now` is `Date.now()` in the original.
    pub fn show_api_error_toast(
        &mut self,
        message: &str,
        error: &str,
        now: i64,
        show: impl FnOnce(ApiErrorToast),
    ) {
        if self
            .last_shown_at
            .is_some_and(|last| now - last < TOAST_LIFETIME_MS)
        {
            return;
        }
        self.last_shown_at = Some(now);
        show(ApiErrorToast {
            message: format!("{message}: {error}"),
            time: TOAST_LIFETIME_MS,
            error: error.to_string(),
            icon: ERROR_TOAST_ICON,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_api_failures_produce_one_toast_during_its_visible_lifetime() {
        let mut throttle = ApiErrorToastThrottle::new();
        let mut toasts = Vec::new();
        for i in 0..50 {
            throttle.show_api_error_toast("API Error", &format!("channel {i}"), 0, |toast| {
                toasts.push(toast)
            });
        }
        assert_eq!(toasts.len(), 1);
        assert_eq!(toasts[0].message, "API Error: channel 0");
        assert_eq!(toasts[0].time, 10000);
        assert_eq!(toasts[0].icon, ERROR_TOAST_ICON);

        throttle.show_api_error_toast("API Error", "another operation failed", 10000, |toast| {
            toasts.push(toast)
        });
        assert_eq!(toasts.len(), 2);
    }
}
