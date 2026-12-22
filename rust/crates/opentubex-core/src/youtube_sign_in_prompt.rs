//! Port of the pure text-choice logic of
//! `src/renderer/components/Settings/YouTubeAccount/YouTubeSignInPrompt.vue`.
//! There is no JavaScript unit test for this component; the tests
//! below cover the branches of its two functions.
//!
//! The caller owns Vue, localization, the store, the toast, and the
//! sign-in requests themselves (`requestYouTubeSignInCode` and
//! `completeYouTubeSignIn`): it renders the prompt from the keys
//! below, classifies a caught error, and shows the signed-in toast.

/// Translation keys the prompt passes to the device sign-in prompt.
pub const LABEL_KEY: &str = "Settings.YouTube Account Settings.Sign In";
pub const WARNING_KEY: &str = "Settings.YouTube Account Settings.Unofficial App Warning";
pub const EXPLANATION_KEY: &str = "Settings.YouTube Account Settings.Sign In Explanation";
pub const START_LABEL_KEY: &str = "Settings.YouTube Account Settings.Sign In Anyway";
pub const INSTRUCTIONS_KEY: &str = "Settings.YouTube Account Settings.Sign In Instructions";

/// Icon of the signed-in toast, as its `[prefix, name]` pair.
pub const SIGNED_IN_ICON: [&str; 2] = ["fas", "circle-user"];

/// A caught sign-in error, classified by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInError<'a> {
    /// A `YouTubeSignInError` with its `reason`.
    YouTube { reason: &'a str },
    /// Any other thrown value: its `message` when it has one
    /// (`error?.message`), and its `String(error)` form.
    Other {
        message: Option<&'a str>,
        stringified: &'a str,
    },
}

/// The message `describeError` returns: a translation key and, for
/// the generic failure, the `{error}` interpolation value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignInErrorMessage<'a> {
    pub key: &'static str,
    pub error: Option<&'a str>,
}

/// `describeError`. Only the exact reason `denied` is a denial;
/// every other `YouTubeSignInError` reason reads as an expired
/// code. Other errors interpolate `error?.message ?? String(error)`:
/// a present message wins even when empty, because `??` only falls
/// through on null or undefined.
pub fn describe_error(error: SignInError<'_>) -> SignInErrorMessage<'_> {
    match error {
        SignInError::YouTube { reason: "denied" } => SignInErrorMessage {
            key: "Settings.YouTube Account Settings.Sign-In Denied",
            error: None,
        },
        SignInError::YouTube { .. } => SignInErrorMessage {
            key: "Settings.YouTube Account Settings.Sign-In Code Expired",
            error: None,
        },
        SignInError::Other {
            message,
            stringified,
        } => SignInErrorMessage {
            key: "Settings.YouTube Account Settings.Sign-In Failed",
            error: Some(message.unwrap_or(stringified)),
        },
    }
}

/// The signed-in toast: its translation key, the `{name}`
/// interpolation, and its icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignedInToast<'a> {
    pub key: &'static str,
    pub name: &'a str,
    pub icon: [&'static str; 2],
}

/// `showSignedIn`: the selected profile's name, or an empty string
/// when there is no selected profile or it has no name
/// (`?.name ?? ''`). An empty name stays empty.
pub fn signed_in_toast(profile_name: Option<&str>) -> SignedInToast<'_> {
    SignedInToast {
        key: "Settings.YouTube Account Settings.Signed In As",
        name: profile_name.unwrap_or(""),
        icon: SIGNED_IN_ICON,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denied_reason_reads_as_denied() {
        assert_eq!(
            describe_error(SignInError::YouTube { reason: "denied" }),
            SignInErrorMessage {
                key: "Settings.YouTube Account Settings.Sign-In Denied",
                error: None,
            }
        );
    }

    #[test]
    fn any_other_reason_reads_as_an_expired_code() {
        for reason in ["expired", "", "Denied", "denied ", "timeout"] {
            assert_eq!(
                describe_error(SignInError::YouTube { reason }),
                SignInErrorMessage {
                    key: "Settings.YouTube Account Settings.Sign-In Code Expired",
                    error: None,
                },
                "reason {reason:?}"
            );
        }
    }

    #[test]
    fn other_errors_interpolate_their_message() {
        assert_eq!(
            describe_error(SignInError::Other {
                message: Some("network down"),
                stringified: "Error: network down",
            }),
            SignInErrorMessage {
                key: "Settings.YouTube Account Settings.Sign-In Failed",
                error: Some("network down"),
            }
        );
    }

    #[test]
    fn other_errors_without_a_message_interpolate_their_string_form() {
        assert_eq!(
            describe_error(SignInError::Other {
                message: None,
                stringified: "undefined",
            })
            .error,
            Some("undefined")
        );
    }

    #[test]
    fn an_empty_message_is_kept_not_replaced() {
        assert_eq!(
            describe_error(SignInError::Other {
                message: Some(""),
                stringified: "Error",
            })
            .error,
            Some("")
        );
    }

    #[test]
    fn signed_in_toast_names_the_profile() {
        assert_eq!(
            signed_in_toast(Some("Ada")),
            SignedInToast {
                key: "Settings.YouTube Account Settings.Signed In As",
                name: "Ada",
                icon: ["fas", "circle-user"],
            }
        );
    }

    #[test]
    fn signed_in_toast_without_a_profile_name_is_empty() {
        assert_eq!(signed_in_toast(None).name, "");
        assert_eq!(signed_in_toast(Some("")).name, "");
    }

    #[test]
    fn prompt_keys_match_the_source() {
        assert_eq!(LABEL_KEY, "Settings.YouTube Account Settings.Sign In");
        assert_eq!(
            WARNING_KEY,
            "Settings.YouTube Account Settings.Unofficial App Warning"
        );
        assert_eq!(
            EXPLANATION_KEY,
            "Settings.YouTube Account Settings.Sign In Explanation"
        );
        assert_eq!(
            START_LABEL_KEY,
            "Settings.YouTube Account Settings.Sign In Anyway"
        );
        assert_eq!(
            INSTRUCTIONS_KEY,
            "Settings.YouTube Account Settings.Sign In Instructions"
        );
    }
}
