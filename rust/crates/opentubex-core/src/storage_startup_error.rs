//! Port of the pure decisions in
//! `src/renderer/components/StorageStartupError/StorageStartupError.vue`.
//!
//! The caller owns rendering, i18n, `window.isSecureContext`, the
//! `IS_CAPACITOR` build flag, reloading and `useLibraryHere`; this module
//! decides which section, message and buttons show.

/// Error code meaning the browser refuses this site's storage.
pub const STORAGE_UNAVAILABLE_CODE: &str = "storage-unavailable";

/// i18n keys for the in-use-elsewhere section.
pub const IN_USE_TITLE_KEY: &str = "Storage Startup Error.In Use Title";
pub const IN_USE_MESSAGE_KEY: &str = "Storage Startup Error.In Use Message";
pub const USE_HERE_KEY: &str = "Storage Startup Error.Use Here";

/// i18n keys for the error section.
pub const TITLE_KEY: &str = "Storage Startup Error.Title";
pub const RETRY_KEY: &str = "Storage Startup Error.Retry";
pub const DETAILS_KEY: &str = "Storage Startup Error.Details";

/// Which explanatory message the error section shows, in the template's
/// `v-if`/`v-else-if` precedence order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorMessage {
    Capacitor,
    InsecureWeb,
    UnavailableWeb,
    Web,
}

impl ErrorMessage {
    pub fn key(self) -> &'static str {
        match self {
            Self::Capacitor => "Storage Startup Error.Message",
            Self::InsecureWeb => "Storage Startup Error.Insecure Web Message",
            Self::UnavailableWeb => "Storage Startup Error.Unavailable Web Message",
            Self::Web => "Storage Startup Error.Web Message",
        }
    }
}

/// The `error` prop, flattened: `error.code`, `error.message` and the
/// string form of the error itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartupError {
    pub code: Option<String>,
    pub message: Option<String>,
    pub display: String,
}

/// What the component renders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupErrorView {
    /// Library open in another tab: `role="status"`, a single
    /// "use here" button, no retry and no details.
    InUseElsewhere,
    /// Library could not be opened: `role="alert"`.
    Failed {
        message: ErrorMessage,
        /// Retry is hidden on insecure web origins, where it cannot help.
        show_retry: bool,
        /// Details text; empty hides the details element (`v-if`).
        details: String,
    },
}

impl StartupErrorView {
    pub fn role(&self) -> &'static str {
        match self {
            Self::InUseElsewhere => "status",
            Self::Failed { .. } => "alert",
        }
    }

    pub fn show_details(&self) -> bool {
        match self {
            Self::InUseElsewhere => false,
            Self::Failed { details, .. } => !details.is_empty(),
        }
    }
}

/// Decide the view from the props and environment flags.
/// `is_secure_context` is `window.isSecureContext`.
pub fn view(
    in_use_elsewhere: bool,
    error: Option<&StartupError>,
    is_capacitor: bool,
    is_secure_context: bool,
) -> StartupErrorView {
    if in_use_elsewhere {
        return StartupErrorView::InUseElsewhere;
    }
    // Browsers provide no usable storage on plain http:// addresses.
    let insecure_web = !is_capacitor && !is_secure_context;
    let storage_unavailable =
        error.and_then(|error| error.code.as_deref()) == Some(STORAGE_UNAVAILABLE_CODE);
    let message = if is_capacitor {
        ErrorMessage::Capacitor
    } else if insecure_web {
        ErrorMessage::InsecureWeb
    } else if storage_unavailable {
        ErrorMessage::UnavailableWeb
    } else {
        ErrorMessage::Web
    };
    // `props.error ? String(props.error.message ?? props.error) : ''`:
    // a present-but-empty message stays empty (nullish, not falsy).
    let details = match error {
        Some(error) => error
            .message
            .clone()
            .unwrap_or_else(|| error.display.clone()),
        None => String::new(),
    };
    StartupErrorView::Failed {
        message,
        show_retry: !insecure_web,
        details,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(code: Option<&str>, message: Option<&str>) -> StartupError {
        StartupError {
            code: code.map(str::to_owned),
            message: message.map(str::to_owned),
            display: "Error: boom".to_owned(),
        }
    }

    fn failed(view: StartupErrorView) -> (ErrorMessage, bool, String) {
        match view {
            StartupErrorView::Failed {
                message,
                show_retry,
                details,
            } => (message, show_retry, details),
            StartupErrorView::InUseElsewhere => panic!("expected Failed"),
        }
    }

    #[test]
    fn in_use_elsewhere_wins_over_error() {
        let err = error(Some(STORAGE_UNAVAILABLE_CODE), Some("nope"));
        let view = view(true, Some(&err), false, false);
        assert_eq!(view, StartupErrorView::InUseElsewhere);
        assert_eq!(view.role(), "status");
        assert!(!view.show_details());
    }

    #[test]
    fn capacitor_message_first_and_retry_shown() {
        // Even an insecure context counts as secure enough here: the JS
        // derives insecureWeb as `!isCapacitor && !isSecureContext`.
        let (message, show_retry, _) = failed(view(false, None, true, false));
        assert_eq!(message, ErrorMessage::Capacitor);
        assert_eq!(message.key(), "Storage Startup Error.Message");
        assert!(show_retry);
    }

    #[test]
    fn insecure_web_hides_retry_and_beats_unavailable() {
        let err = error(Some(STORAGE_UNAVAILABLE_CODE), None);
        let (message, show_retry, _) = failed(view(false, Some(&err), false, false));
        assert_eq!(message, ErrorMessage::InsecureWeb);
        assert!(!show_retry);
    }

    #[test]
    fn storage_unavailable_message_on_secure_web() {
        let err = error(Some(STORAGE_UNAVAILABLE_CODE), Some("denied"));
        let (message, show_retry, details) = failed(view(false, Some(&err), false, true));
        assert_eq!(message, ErrorMessage::UnavailableWeb);
        assert!(show_retry);
        assert_eq!(details, "denied");
    }

    #[test]
    fn other_errors_get_web_message() {
        for code in [None, Some("other"), Some("Storage-Unavailable")] {
            let err = error(code, Some("boom"));
            let (message, show_retry, _) = failed(view(false, Some(&err), false, true));
            assert_eq!(message, ErrorMessage::Web);
            assert!(show_retry);
        }
        let (message, _, details) = failed(view(false, None, false, true));
        assert_eq!(message, ErrorMessage::Web);
        assert_eq!(details, "");
    }

    #[test]
    fn details_fall_back_to_error_string_only_when_message_missing() {
        let err = error(None, None);
        let (_, _, details) = failed(view(false, Some(&err), false, true));
        assert_eq!(details, "Error: boom");

        // `??` keeps an empty-string message, and `v-if="details"` then
        // hides the element.
        let err = error(None, Some(""));
        let view = view(false, Some(&err), false, true);
        assert_eq!(failed(view.clone()).2, "");
        assert!(!view.show_details());
        assert_eq!(view.role(), "alert");
    }
}
