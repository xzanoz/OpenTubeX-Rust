//! Port of
//! `src/renderer/components/Settings/TwitchAccount/TwitchAccountSettings.vue`:
//! the Twitch account settings section.
//!
//! Caller boundary: the store, translation, toasts, the sign-in
//! prompt component, and the Twitch account helpers
//! (`src/renderer/helpers/twitchAccount.js` and
//! `twitchFollowSync.js`) stay with the caller. This module records
//! what the section shows for a signed-in or signed-out account, the
//! sign-in error wording choice, and the sync button state. There is
//! no JavaScript unit test for this component; the tests below come
//! from the source branches.

pub const SECTION_TITLE_KEY: &str = "Settings.Twitch Account Settings.Twitch Account Settings";
pub const SECTION_ICON: [&str; 2] = ["fab", "twitch"];
pub const WARNING_KEY: &str = "Settings.Twitch Account Settings.Unofficial App Warning";
pub const WARNING_ICON: [&str; 2] = ["fas", "triangle-exclamation"];

/// One switch row shown while signed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchRow {
    pub setting: &'static str,
    pub title_key: &'static str,
    pub description_key: &'static str,
    pub icon: [&'static str; 2],
}

pub const SWITCH_ROWS: [SwitchRow; 2] = [
    SwitchRow {
        setting: "twitchAccountSyncFollows",
        title_key: "Settings.Twitch Account Settings.Sync Follows",
        description_key: "Tooltips.Twitch Account Settings.Sync Follows",
        icon: ["fas", "subscriptions"],
    },
    SwitchRow {
        setting: "twitchAccountEarnChannelPoints",
        title_key: "Settings.Twitch Account Settings.Earn Channel Points",
        description_key: "Tooltips.Twitch Account Settings.Earn Channel Points",
        icon: ["fas", "coins"],
    },
];

/// The signed-in account as the profile row reads it. The original
/// assumes `name` and `login` are strings and would throw on a
/// missing one; `avatar` may be missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchAccount {
    pub name: String,
    pub login: String,
    pub avatar: Option<String>,
}

/// The avatar image source: the account's avatar, or an empty
/// string (with the fallback icon) when it has none. An empty
/// avatar stays empty; only a missing one is replaced.
pub fn avatar_source(account: &TwitchAccount) -> &str {
    account.avatar.as_deref().unwrap_or("")
}

/// Whether the login handle shows under the display name: only when
/// they differ ignoring case. JavaScript `toLowerCase` and Rust
/// `to_lowercase` both apply Unicode default case mapping.
pub fn shows_handle(account: &TwitchAccount) -> bool {
    account.login.to_lowercase() != account.name.to_lowercase()
}

/// The Sync Now button. Its label reuses the YouTube account key.
pub const SYNC_NOW_LABEL_KEY: &str = "Settings.YouTube Account Settings.Sync Now";
pub const SYNC_NOW_ICON: [&str; 2] = ["fas", "arrows-rotate"];
pub const SIGN_OUT_LABEL_KEY: &str = "Settings.Twitch Account Settings.Sign Out";
pub const SIGN_OUT_ICON: [&str; 2] = ["fas", "right-from-bracket"];
pub const SIGN_IN_LABEL_KEY: &str = "Settings.Twitch Account Settings.Sign In";
pub const SIGN_IN_ICON: [&str; 2] = ["fas", "right-to-bracket"];

/// Whether Sync Now is disabled: while a sync runs, or while follow
/// syncing is switched off.
pub fn sync_now_disabled(syncing: bool, sync_follows: bool) -> bool {
    syncing || !sync_follows
}

/// The manual sync's state. The original does not guard `syncNow`
/// itself; the disabled button is what keeps it single.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncState {
    pub syncing: bool,
}

impl SyncState {
    pub fn new() -> Self {
        Self { syncing: false }
    }

    /// Start a manual sync (`syncWithTwitch({ manual: true })`).
    pub fn begin(&mut self) {
        self.syncing = true;
    }

    /// Finish it: the syncing flag clears in the `finally`, whether
    /// the sync resolved or threw, and the "Synced" toast shows only
    /// when it resolved true.
    pub fn finish(&mut self, outcome: SyncOutcome) -> bool {
        self.syncing = false;
        outcome == SyncOutcome::Synced
    }
}

/// How a manual sync ended: resolved true, resolved false, or
/// threw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncOutcome {
    Synced,
    NotSynced,
    Failed,
}

pub const SYNCED_TOAST_KEY: &str = "Settings.Twitch Account Settings.Synced";
pub const SYNCED_TOAST_ICON: [&str; 2] = ["fas", "arrows-rotate"];
pub const SIGNED_IN_TOAST_KEY: &str = "Settings.Twitch Account Settings.Signed In As";
pub const SIGNED_IN_TOAST_ICON: [&str; 2] = ["fab", "twitch"];

/// The name in the signed-in toast: the account's name, or an empty
/// string when the account is already gone.
pub fn signed_in_name(account: Option<&TwitchAccount>) -> &str {
    account.map_or("", |account| account.name.as_str())
}

/// The sign-in prompt's wording, passed as props. Its code request
/// and completion callbacks are the caller's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignInPromptText {
    pub label_key: &'static str,
    pub warning_key: &'static str,
    pub explanation_key: &'static str,
    pub start_label_key: &'static str,
    pub instructions_key: &'static str,
}

pub const SIGN_IN_PROMPT_TEXT: SignInPromptText = SignInPromptText {
    label_key: SIGN_IN_LABEL_KEY,
    warning_key: WARNING_KEY,
    explanation_key: "Settings.Twitch Account Settings.Sign In Explanation",
    start_label_key: "Settings.YouTube Account Settings.Sign In Anyway",
    instructions_key: "Settings.Twitch Account Settings.Sign In Instructions",
};

/// Whether the sign-in prompt is open. Signing in only toasts here;
/// closing the prompt is the prompt's own `close` event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SignInPrompt {
    pub open: bool,
}

impl SignInPrompt {
    pub fn new() -> Self {
        Self { open: false }
    }

    /// The Sign In button.
    pub fn open(&mut self) {
        self.open = true;
    }

    /// The prompt's `close` event.
    pub fn close(&mut self) {
        self.open = false;
    }
}

/// A sign-in failure as `describeError` reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignInError {
    /// A `TwitchSignInError` with its `reason`.
    Twitch { reason: Option<String> },
    /// Any other error: its `message` when it has one, and the
    /// stringified error for when it does not
    /// (`error?.message ?? String(error)`).
    Other {
        message: Option<String>,
        stringified: String,
    },
}

/// The translated error: a key and, for the generic failure, the
/// `{ error }` interpolation value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DescribedError {
    pub key: &'static str,
    pub error: Option<String>,
}

/// `describeError`: a denied sign-in says so, any other Twitch
/// sign-in error (including a missing reason) reads as an expired
/// code, and anything else is the generic failure.
pub fn describe_error(error: &SignInError) -> DescribedError {
    match error {
        SignInError::Twitch { reason } => DescribedError {
            key: if reason.as_deref() == Some("denied") {
                "Settings.YouTube Account Settings.Sign-In Denied"
            } else {
                "Settings.YouTube Account Settings.Sign-In Code Expired"
            },
            error: None,
        },
        SignInError::Other {
            message,
            stringified,
        } => DescribedError {
            key: "Settings.YouTube Account Settings.Sign-In Failed",
            error: Some(message.clone().unwrap_or_else(|| stringified.clone())),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(name: &str, login: &str, avatar: Option<&str>) -> TwitchAccount {
        TwitchAccount {
            name: name.to_string(),
            login: login.to_string(),
            avatar: avatar.map(str::to_string),
        }
    }

    #[test]
    fn avatar_falls_back_only_when_missing() {
        assert_eq!(
            avatar_source(&account("A", "a", Some("https://x/y.png"))),
            "https://x/y.png"
        );
        assert_eq!(avatar_source(&account("A", "a", None)), "");
        assert_eq!(avatar_source(&account("A", "a", Some(""))), "");
    }

    #[test]
    fn handle_shows_only_when_it_differs_from_the_name() {
        assert!(shows_handle(&account("Display Name", "login_name", None)));
        assert!(!shows_handle(&account("login_name", "login_name", None)));
        // Case alone does not make them differ.
        assert!(!shows_handle(&account("Login_Name", "login_name", None)));
        assert!(!shows_handle(&account("ÄBC", "äbc", None)));
        assert!(shows_handle(&account("", "login", None)));
        assert!(!shows_handle(&account("", "", None)));
    }

    #[test]
    fn sync_now_disabled_while_syncing_or_without_follow_sync() {
        assert!(sync_now_disabled(true, true));
        assert!(sync_now_disabled(true, false));
        assert!(sync_now_disabled(false, false));
        assert!(!sync_now_disabled(false, true));
    }

    #[test]
    fn sync_toast_only_when_the_sync_reports_success() {
        let mut state = SyncState::new();
        state.begin();
        assert!(state.syncing);
        assert!(state.finish(SyncOutcome::Synced));
        assert!(!state.syncing);

        state.begin();
        assert!(!state.finish(SyncOutcome::NotSynced));
        assert!(!state.syncing);

        // The flag clears even when the sync throws.
        state.begin();
        assert!(!state.finish(SyncOutcome::Failed));
        assert!(!state.syncing);
    }

    #[test]
    fn signed_in_name_falls_back_to_empty() {
        let signed_in = account("Display Name", "login", None);
        assert_eq!(signed_in_name(Some(&signed_in)), "Display Name");
        assert_eq!(signed_in_name(None), "");
        let unnamed = account("", "login", None);
        assert_eq!(signed_in_name(Some(&unnamed)), "");
    }

    #[test]
    fn prompt_opens_and_closes_on_its_events() {
        let mut prompt = SignInPrompt::new();
        assert!(!prompt.open);
        prompt.open();
        assert!(prompt.open);
        prompt.close();
        assert!(!prompt.open);
    }

    #[test]
    fn denied_sign_in_says_denied() {
        let described = describe_error(&SignInError::Twitch {
            reason: Some("denied".to_string()),
        });
        assert_eq!(
            described.key,
            "Settings.YouTube Account Settings.Sign-In Denied"
        );
        assert_eq!(described.error, None);
    }

    #[test]
    fn other_twitch_errors_read_as_expired() {
        for reason in [Some("expired".to_string()), Some(String::new()), None] {
            let described = describe_error(&SignInError::Twitch { reason });
            assert_eq!(
                described.key,
                "Settings.YouTube Account Settings.Sign-In Code Expired"
            );
            assert_eq!(described.error, None);
        }
        // The reason check is exact.
        let described = describe_error(&SignInError::Twitch {
            reason: Some("Denied".to_string()),
        });
        assert_eq!(
            described.key,
            "Settings.YouTube Account Settings.Sign-In Code Expired"
        );
    }

    #[test]
    fn generic_errors_carry_their_message() {
        let described = describe_error(&SignInError::Other {
            message: Some("network down".to_string()),
            stringified: "Error: network down".to_string(),
        });
        assert_eq!(
            described.key,
            "Settings.YouTube Account Settings.Sign-In Failed"
        );
        assert_eq!(described.error.as_deref(), Some("network down"));
    }

    #[test]
    fn generic_errors_without_a_message_stringify() {
        let described = describe_error(&SignInError::Other {
            message: None,
            stringified: "undefined".to_string(),
        });
        assert_eq!(described.error.as_deref(), Some("undefined"));
        // An empty message is still a message (`??` keeps it).
        let described = describe_error(&SignInError::Other {
            message: Some(String::new()),
            stringified: "Error".to_string(),
        });
        assert_eq!(described.error.as_deref(), Some(""));
    }

    #[test]
    fn switch_rows_are_the_two_account_settings() {
        let settings: Vec<_> = SWITCH_ROWS.iter().map(|row| row.setting).collect();
        assert_eq!(
            settings,
            ["twitchAccountSyncFollows", "twitchAccountEarnChannelPoints"]
        );
    }
}
