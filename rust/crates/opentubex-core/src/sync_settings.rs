//! Port of the pure form, capability, and collection logic of
//! `src/renderer/components/Settings/Sync/SyncSettings.vue`.
//!
//! Caller boundary: the caller owns Vue, the store, the sync-server client,
//! OIDC, recovery-phrase generation and validation, clipboard, toasts, and
//! i18n. It supplies store values and normalized URLs, runs the dispatched
//! actions named here, and renders the label keys returned here.

pub const OPENTUBEX_SYNC_SERVER_URL: &str = "https://sync.opentubex.org";
pub const SYNC_SERVER_INSTANCES: [&str; 2] =
    [OPENTUBEX_SYNC_SERVER_URL, "https://sync.libretube.dev"];
pub const SERVER_CHECK_DELAY_MS: u64 = 400;
pub const RECOVERY_PHRASE_CHECKED_WORDS: usize = 3;
pub const MIN_NEW_PASSWORD_LENGTH: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthMode {
    pub id: &'static str,
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
}

pub const AUTH_MODES: [AuthMode; 2] = [
    AuthMode {
        id: "login",
        label_key: "Settings.Sync Settings.Log In",
        icon: ["fas", "right-to-bracket"],
    },
    AuthMode {
        id: "register",
        label_key: "Settings.Sync Settings.Register",
        icon: ["fas", "user-plus"],
    },
];

pub fn connected(token: &str) -> bool {
    !token.is_empty()
}

pub fn busy(status: &str) -> bool {
    status == "syncing"
}

pub fn server_credentials_disabled(
    authenticating: bool,
    connected: bool,
    server_check_status: &str,
) -> bool {
    authenticating || (!connected && server_check_status != "valid")
}

/// The username is trimmed for readiness; the password is not.
pub fn account_credentials_ready(username: &str, password: &str) -> bool {
    !username.trim().is_empty() && !password.is_empty()
}

/// Keeps the privacy hints while the server is checked, so they don't flicker.
pub fn privacy_may_be_supported(
    server_privacy_supported: Option<bool>,
    server_check_status: &str,
) -> bool {
    server_privacy_supported != Some(false) && server_check_status != "error"
}

pub fn show_privacy_passphrase(connected: bool, auth_mode: &str, may_be_supported: bool) -> bool {
    !connected && auth_mode == "login" && may_be_supported
}

pub fn privacy_passphrase_missing(
    server_privacy_supported: Option<bool>,
    privacy_passphrase: &str,
) -> bool {
    server_privacy_supported == Some(true) && privacy_passphrase.is_empty()
}

pub fn authentication_actions_disabled(
    server_credentials_disabled: bool,
    account_credentials_ready: bool,
) -> bool {
    server_credentials_disabled || !account_credentials_ready
}

pub fn login_disabled(authentication_actions_disabled: bool, passphrase_missing: bool) -> bool {
    authentication_actions_disabled || passphrase_missing
}

pub fn oidc_login_disabled(
    server_credentials_disabled: bool,
    auth_mode: &str,
    passphrase_missing: bool,
) -> bool {
    server_credentials_disabled || (auth_mode == "login" && passphrase_missing)
}

/// The server creates the account on its first single sign-on, so the label
/// follows the auth mode, with the provider name when one is known.
pub fn oidc_label_key(auth_mode: &str, has_provider: bool) -> &'static str {
    match (auth_mode, has_provider) {
        ("register", true) => "Settings.Sync Settings.Register with Provider",
        ("register", false) => "Settings.Sync Settings.Register with Single Sign-On",
        (_, true) => "Settings.Sync Settings.Log In with Provider",
        (_, false) => "Settings.Sync Settings.Log In with Single Sign-On",
    }
}

/// `None` means the recovery prompt's action is the OIDC label.
pub fn recovery_prompt_action_key(prompt_mode: Option<&str>) -> Option<&'static str> {
    if prompt_mode == Some("oidc") {
        None
    } else {
        Some("Settings.Sync Settings.Register")
    }
}

/// First non-empty of local, server-check, and store errors.
pub fn error_message<'a>(local: &'a str, server_check: &'a str, store: &'a str) -> &'a str {
    [local, server_check, store]
        .into_iter()
        .find(|message| !message.is_empty())
        .unwrap_or("")
}

/// Pairing needs the server flag and an `https://` normalized URL; a URL
/// that fails to normalize (`None`) never supports it.
pub fn pairing_supported(server_flag: bool, normalized_url: Option<&str>) -> bool {
    server_flag && normalized_url.is_some_and(|url| url.starts_with("https://"))
}

pub fn account_sessions_supported(
    server_flag: bool,
    privacy_mode: &str,
    privacy_key: &str,
) -> bool {
    server_flag && privacy_mode == "enhanced" && !privacy_key.is_empty()
}

pub fn settings_supported(privacy_mode: &str) -> bool {
    privacy_mode == "enhanced"
}

pub fn sessions_supported(is_native: bool, privacy_mode: &str) -> bool {
    is_native && privacy_mode == "enhanced"
}

/// Label key for a data-loss collection; nested lists show the name of
/// their playlist or profile instead (`scope_name`).
pub fn data_loss_collection_label<'a>(collection: &'a str, scope_name: Option<&'a str>) -> &'a str {
    if let Some(name) = scope_name {
        return name;
    }
    match collection {
        "subscriptions" => "Subscriptions.Subscriptions",
        "playlists" => "Playlists",
        "playlistBookmarks" => "Settings.Sync Settings.Saved Playlists",
        "history" => "History.History",
        "profiles" | "separateProfiles" => "Settings.Sync Settings.Profiles",
        other => other,
    }
}

/// One sync collection row. `id` names the store action, `reason` the sync
/// scheduled when it is turned on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncCollection {
    pub id: &'static str,
    pub reason: &'static str,
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    pub enabled: bool,
    pub unsupported: bool,
    pub default_enabled: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CollectionState {
    pub subscriptions: bool,
    pub playlists: bool,
    pub history: bool,
    pub history_supported: Option<bool>,
    pub watch_stats: bool,
    pub watch_stats_supported: Option<bool>,
    pub search_history: bool,
    pub search_history_supported: Option<bool>,
    pub remember_search_history: bool,
    pub comment_pins: bool,
    pub comment_pins_supported: Option<bool>,
    pub sessions_supported: bool,
    pub live_reminders: bool,
    pub live_reminders_supported: bool,
    pub notifications: bool,
    pub notification_dismissals_supported: bool,
    pub profiles: bool,
    pub sessions: bool,
    pub settings: bool,
    pub settings_supported: bool,
}

pub fn sync_collections(state: CollectionState) -> Vec<SyncCollection> {
    let row = |id, reason, label_key, icon, enabled, unsupported| SyncCollection {
        id,
        reason,
        label_key,
        icon,
        enabled,
        unsupported,
        default_enabled: None,
    };
    let mut rows = vec![
        row(
            "Subscriptions",
            "subscriptions",
            "Subscriptions.Subscriptions",
            ["fas", "subscriptions"],
            state.subscriptions,
            false,
        ),
        row(
            "Playlists",
            "playlists",
            "Playlists",
            ["far", "bookmark"],
            state.playlists,
            false,
        ),
        row(
            "History",
            "history",
            "History.History",
            ["fas", "clock-rotate-left"],
            state.history,
            state.history_supported == Some(false),
        ),
        row(
            "WatchStats",
            "watchStats",
            "Settings.Sync Settings.Watch stats",
            ["fas", "chart-line"],
            state.watch_stats,
            state.watch_stats_supported != Some(true),
        ),
        // Searches are sensitive, so they only sync when chosen, and never
        // while they are not remembered.
        SyncCollection {
            default_enabled: Some(false),
            ..row(
                "SearchHistory",
                "searchHistory",
                "Settings.Storage Settings.Search History",
                ["fas", "magnifying-glass"],
                state.search_history,
                state.search_history_supported != Some(true) || !state.remember_search_history,
            )
        },
        row(
            "CommentPins",
            "commentPins",
            "Settings.Storage Settings.Comment Pins",
            ["fas", "thumbtack"],
            state.comment_pins,
            state.comment_pins_supported != Some(true),
        ),
    ];
    if state.sessions_supported {
        rows.push(row(
            "LiveReminders",
            "liveReminders",
            "Home Page.Upcoming reminders",
            ["fas", "calendar-days"],
            state.live_reminders,
            !state.live_reminders_supported,
        ));
        rows.push(row(
            "Notifications",
            "notificationDismissals",
            "Notification Center.Notifications",
            ["fas", "bell-outline"],
            state.notifications,
            !state.notification_dismissals_supported,
        ));
    }
    rows.push(row(
        "Profiles",
        "profiles",
        "Settings.Sync Settings.Profiles",
        ["fas", "circle-user"],
        state.profiles,
        false,
    ));
    if state.sessions_supported {
        rows.push(row(
            "Sessions",
            "sessions",
            "Settings.Sync Settings.Open Tabs",
            ["fas", "horizontal-tabs"],
            state.sessions,
            false,
        ));
    }
    rows.push(row(
        "Settings",
        "settings",
        "Settings.Settings",
        ["fas", "gear"],
        state.settings,
        !state.settings_supported,
    ));
    rows
}

/// Home and End pick a mode; any other key toggles.
pub fn switch_auth_mode(key: &str, current: &str) -> &'static str {
    match key {
        "Home" => "login",
        "End" => "register",
        _ if current == "login" => "register",
        _ => "login",
    }
}

/// Whether registration must open the recovery-phrase dialog, and whether a
/// stale chosen passphrase must be cleared first. The caller validates the
/// chosen passphrase against the current password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegistrationPassphrase {
    pub needs_prompt: bool,
    pub clear_chosen: bool,
}

pub fn needs_registration_passphrase(
    server_privacy_supported: Option<bool>,
    chosen_passphrase: &str,
    chosen_still_valid: bool,
) -> RegistrationPassphrase {
    if server_privacy_supported != Some(true) {
        RegistrationPassphrase {
            needs_prompt: false,
            clear_chosen: false,
        }
    } else if chosen_passphrase.is_empty() {
        RegistrationPassphrase {
            needs_prompt: true,
            clear_chosen: false,
        }
    } else if chosen_still_valid {
        RegistrationPassphrase {
            needs_prompt: false,
            clear_chosen: false,
        }
    } else {
        RegistrationPassphrase {
            needs_prompt: true,
            clear_chosen: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthenticateStep {
    Blocked,
    OpenRecoveryPrompt,
    Proceed,
}

pub fn authenticate_step(
    busy: bool,
    mode: &str,
    login_disabled: bool,
    authentication_actions_disabled: bool,
    needs_passphrase: bool,
) -> AuthenticateStep {
    let disabled = if mode == "login" {
        login_disabled
    } else {
        authentication_actions_disabled
    };
    if busy || disabled {
        AuthenticateStep::Blocked
    } else if mode == "register" && needs_passphrase {
        AuthenticateStep::OpenRecoveryPrompt
    } else {
        AuthenticateStep::Proceed
    }
}

pub fn oidc_step(
    busy: bool,
    oidc_login_disabled: bool,
    auth_mode: &str,
    needs_passphrase: bool,
) -> AuthenticateStep {
    if busy || oidc_login_disabled {
        AuthenticateStep::Blocked
    } else if auth_mode == "register" && needs_passphrase {
        AuthenticateStep::OpenRecoveryPrompt
    } else {
        AuthenticateStep::Proceed
    }
}

/// The passphrase an authentication attempt sends: the chosen registration
/// passphrase when registering, the typed one otherwise.
pub fn passphrase_to_send<'a>(
    registering: bool,
    registration_passphrase: &'a str,
    typed_passphrase: &'a str,
) -> &'a str {
    if registering {
        registration_passphrase
    } else {
        typed_passphrase
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryConfirmation {
    /// A blank answer: do nothing.
    Incomplete,
    Mismatch,
    Confirmed(String),
}

/// Answers match case-insensitively after trimming.
pub fn confirm_recovery_phrase(
    words: &[&str],
    positions: &[usize],
    answers: &[&str],
) -> RecoveryConfirmation {
    if answers.iter().any(|answer| answer.trim().is_empty()) {
        return RecoveryConfirmation::Incomplete;
    }
    let matches = positions.iter().enumerate().all(|(index, position)| {
        answers
            .get(index)
            .is_some_and(|answer| answer.trim().to_lowercase() == words[*position])
    });
    if matches {
        RecoveryConfirmation::Confirmed(words.join(" "))
    } else {
        RecoveryConfirmation::Mismatch
    }
}

/// OIDC accounts keep an internal username that users cannot type.
pub fn editable_username(is_oidc_username: bool, saved: &str) -> &str {
    if is_oidc_username {
        ""
    } else {
        saved
    }
}

/// Server-check watcher decisions for one change of URL, connection, or
/// enabled state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerCheckPlan {
    pub initial_status: &'static str,
    pub should_check: bool,
    /// Only the login form offers OIDC; the browser cannot return to the
    /// web build.
    pub fetch_oidc: bool,
    /// The status flips to `checking` when the delayed check starts.
    pub mark_checking: bool,
    /// A connected check carries the stored token.
    pub send_token: bool,
}

pub fn server_check_plan(
    value: &str,
    previous_value: Option<&str>,
    is_connected: bool,
    was_connected: bool,
    is_enabled: bool,
    is_native: bool,
) -> ServerCheckPlan {
    let disconnected = was_connected && !is_connected && previous_value == Some(value);
    ServerCheckPlan {
        initial_status: if disconnected { "valid" } else { "idle" },
        should_check: is_enabled && !value.trim().is_empty(),
        fetch_oidc: !is_connected && is_native,
        mark_checking: !disconnected && !is_connected,
        send_token: is_connected,
    }
}

/// Capability flags from a server check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerCapabilities {
    pub privacy_supported: bool,
    pub pairing_supported: bool,
    pub account_sessions_supported: bool,
}

pub fn server_capabilities(
    encrypted_sync: i64,
    key_pairing: i64,
    account_sessions: i64,
) -> ServerCapabilities {
    ServerCapabilities {
        privacy_supported: encrypted_sync == 1,
        pairing_supported: key_pairing == 1,
        account_sessions_supported: encrypted_sync == 1 && account_sessions == 1,
    }
}

/// A failed check while connected is ignored unless the server is
/// unsupported; otherwise it becomes the error state.
pub fn server_check_error_shown(connected: bool, unsupported_error: bool) -> bool {
    !connected || unsupported_error
}

pub fn can_save_server_url(connected: bool, server_url: &str) -> bool {
    !connected && !server_url.trim().is_empty()
}

pub fn pairing_completed_key(result: &str) -> &'static str {
    if result == "approved" {
        "Settings.Sync Settings.Pairing Approved"
    } else {
        "Settings.Sync Settings.Pairing Completed"
    }
}

/// Turning a collection on syncs its data right away.
pub fn collection_sync_action(collection: &str) -> String {
    format!("updateSyncServerSync{collection}")
}

pub fn collection_sync_schedules(enabled: bool) -> bool {
    enabled
}

/// Enabling shared tabs asks first; disabling applies at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedTabsStep {
    ShowPrompt,
    Apply,
}

pub fn set_shared_tabs_step(enabled: bool) -> SharedTabsStep {
    if enabled {
        SharedTabsStep::ShowPrompt
    } else {
        SharedTabsStep::Apply
    }
}

/// A deletion waiting for the browser can always be cancelled; a busy
/// account action blocks closing unless the prompt itself closed it
/// (`value` is null).
pub fn can_close_delete_account_prompt(
    oidc_pending: Option<&str>,
    busy: bool,
    account_action_busy: bool,
    value_is_null: bool,
) -> bool {
    oidc_pending == Some("delete") || !((busy || account_action_busy) && !value_is_null)
}

pub fn can_close_password_prompt(account_action_busy: bool, value_is_null: bool) -> bool {
    !account_action_busy || value_is_null
}

/// Password-change validation, in the original order. Length counts
/// characters as typed, matching the JS string length for ASCII input.
pub fn password_change_error(
    current: &str,
    new_password: &str,
    confirmed: &str,
) -> Option<&'static str> {
    if current.is_empty() || new_password.is_empty() || confirmed.is_empty() {
        Some("Settings.Sync Settings.All Password Fields Required")
    } else if new_password.chars().count() < MIN_NEW_PASSWORD_LENGTH {
        Some("Settings.Sync Settings.New Password Too Short")
    } else if new_password != confirmed {
        Some("Settings.Sync Settings.New Passwords Do Not Match")
    } else {
        None
    }
}

/// A change-password response is usable only with a non-empty JWT string.
pub fn password_change_token_usable(jwt: Option<&str>) -> bool {
    jwt.is_some_and(|token| !token.is_empty())
}

pub fn account_action_blocked(busy: bool, account_action_busy: bool) -> bool {
    busy || account_action_busy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credential_gates() {
        assert!(connected("token"));
        assert!(!connected(""));
        assert!(busy("syncing"));
        assert!(!busy("idle"));
        assert!(server_credentials_disabled(true, true, "valid"));
        assert!(server_credentials_disabled(false, false, "checking"));
        assert!(!server_credentials_disabled(false, false, "valid"));
        assert!(!server_credentials_disabled(false, true, "idle"));
        assert!(account_credentials_ready(" user ", " "));
        assert!(!account_credentials_ready("  ", "pw"));
        assert!(!account_credentials_ready("user", ""));
    }

    #[test]
    fn privacy_and_login_gates() {
        assert!(privacy_may_be_supported(None, "checking"));
        assert!(!privacy_may_be_supported(Some(false), "valid"));
        assert!(!privacy_may_be_supported(Some(true), "error"));
        assert!(show_privacy_passphrase(false, "login", true));
        assert!(!show_privacy_passphrase(false, "register", true));
        assert!(privacy_passphrase_missing(Some(true), ""));
        assert!(!privacy_passphrase_missing(None, ""));
        assert!(authentication_actions_disabled(false, false));
        assert!(login_disabled(false, true));
        assert!(oidc_login_disabled(false, "login", true));
        assert!(!oidc_login_disabled(false, "register", true));
    }

    #[test]
    fn labels_and_errors() {
        assert_eq!(
            oidc_label_key("register", true),
            "Settings.Sync Settings.Register with Provider"
        );
        assert_eq!(
            oidc_label_key("login", false),
            "Settings.Sync Settings.Log In with Single Sign-On"
        );
        assert_eq!(recovery_prompt_action_key(Some("oidc")), None);
        assert_eq!(
            recovery_prompt_action_key(Some("register")),
            Some("Settings.Sync Settings.Register")
        );
        assert_eq!(error_message("", "server", "store"), "server");
        assert_eq!(error_message("", "", ""), "");
        assert_eq!(
            data_loss_collection_label("history", Some("My List")),
            "My List"
        );
        assert_eq!(
            data_loss_collection_label("separateProfiles", None),
            "Settings.Sync Settings.Profiles"
        );
        assert_eq!(data_loss_collection_label("other", None), "other");
        assert_eq!(
            pairing_completed_key("approved"),
            "Settings.Sync Settings.Pairing Approved"
        );
        assert_eq!(
            pairing_completed_key("completed"),
            "Settings.Sync Settings.Pairing Completed"
        );
    }

    #[test]
    fn support_flags() {
        assert!(pairing_supported(true, Some("https://sync.example")));
        assert!(!pairing_supported(true, Some("http://sync.example")));
        assert!(!pairing_supported(true, None));
        assert!(account_sessions_supported(true, "enhanced", "key"));
        assert!(!account_sessions_supported(true, "enhanced", ""));
        assert!(settings_supported("enhanced"));
        assert!(!sessions_supported(false, "enhanced"));
        assert!(sessions_supported(true, "enhanced"));
    }

    #[test]
    fn collections_follow_session_support() {
        let plain = sync_collections(CollectionState::default());
        assert_eq!(plain.len(), 8);
        assert_eq!(plain[0].id, "Subscriptions");
        assert_eq!(plain[4].default_enabled, Some(false));
        assert!(plain[4].unsupported);
        assert!(plain[7].unsupported);
        let full = sync_collections(CollectionState {
            sessions_supported: true,
            remember_search_history: true,
            search_history_supported: Some(true),
            settings_supported: true,
            ..CollectionState::default()
        });
        assert_eq!(full.len(), 11);
        assert_eq!(full[6].id, "LiveReminders");
        assert_eq!(full[9].id, "Sessions");
        assert!(!full[4].unsupported);
        assert!(!full[10].unsupported);
    }

    #[test]
    fn auth_mode_and_passphrase_flow() {
        assert_eq!(switch_auth_mode("Home", "register"), "login");
        assert_eq!(switch_auth_mode("End", "login"), "register");
        assert_eq!(switch_auth_mode("ArrowRight", "login"), "register");
        assert_eq!(switch_auth_mode("ArrowLeft", "register"), "login");
        assert_eq!(
            needs_registration_passphrase(Some(true), "", false),
            RegistrationPassphrase {
                needs_prompt: true,
                clear_chosen: false
            }
        );
        assert_eq!(
            needs_registration_passphrase(Some(true), "chosen", false),
            RegistrationPassphrase {
                needs_prompt: true,
                clear_chosen: true
            }
        );
        assert!(!needs_registration_passphrase(None, "", false).needs_prompt);
        assert_eq!(
            authenticate_step(false, "register", true, false, true),
            AuthenticateStep::OpenRecoveryPrompt
        );
        assert_eq!(
            authenticate_step(false, "login", true, false, false),
            AuthenticateStep::Blocked
        );
        assert_eq!(
            oidc_step(false, false, "register", true),
            AuthenticateStep::OpenRecoveryPrompt
        );
        assert_eq!(passphrase_to_send(true, "reg", "typed"), "reg");
        assert_eq!(passphrase_to_send(false, "reg", "typed"), "typed");
    }

    #[test]
    fn recovery_confirmation() {
        let words = ["alpha", "beta", "gamma"];
        assert_eq!(
            confirm_recovery_phrase(&words, &[0, 2], &[" Alpha ", "GAMMA"]),
            RecoveryConfirmation::Confirmed("alpha beta gamma".to_string())
        );
        assert_eq!(
            confirm_recovery_phrase(&words, &[0], &[" "]),
            RecoveryConfirmation::Incomplete
        );
        assert_eq!(
            confirm_recovery_phrase(&words, &[1], &["alpha"]),
            RecoveryConfirmation::Mismatch
        );
        assert_eq!(editable_username(true, "oidc-user"), "");
        assert_eq!(editable_username(false, "user"), "user");
    }

    #[test]
    fn server_check_plans() {
        let disconnected =
            server_check_plan("https://x", Some("https://x"), false, true, true, true);
        assert_eq!(disconnected.initial_status, "valid");
        assert!(!disconnected.mark_checking);
        assert!(disconnected.fetch_oidc);
        let fresh = server_check_plan("https://x", None, false, false, true, false);
        assert_eq!(fresh.initial_status, "idle");
        assert!(fresh.mark_checking);
        assert!(!fresh.fetch_oidc);
        assert!(!server_check_plan(" ", None, false, false, true, true).should_check);
        assert!(!server_check_plan("https://x", None, false, false, false, true).should_check);
        let caps = server_capabilities(1, 1, 0);
        assert!(caps.privacy_supported);
        assert!(caps.pairing_supported);
        assert!(!caps.account_sessions_supported);
        assert!(!server_check_error_shown(true, false));
        assert!(server_check_error_shown(true, true));
        assert!(can_save_server_url(false, " https://x "));
        assert!(!can_save_server_url(true, "https://x"));
    }

    #[test]
    fn account_actions() {
        assert_eq!(
            collection_sync_action("History"),
            "updateSyncServerSyncHistory"
        );
        assert!(collection_sync_schedules(true));
        assert_eq!(set_shared_tabs_step(true), SharedTabsStep::ShowPrompt);
        assert_eq!(set_shared_tabs_step(false), SharedTabsStep::Apply);
        assert!(can_close_delete_account_prompt(
            Some("delete"),
            true,
            true,
            false
        ));
        assert!(!can_close_delete_account_prompt(None, true, false, false));
        assert!(can_close_delete_account_prompt(None, true, false, true));
        assert!(!can_close_password_prompt(true, false));
        assert!(can_close_password_prompt(true, true));
        assert_eq!(
            password_change_error("", "longenough", "longenough"),
            Some("Settings.Sync Settings.All Password Fields Required")
        );
        assert_eq!(
            password_change_error("old", "short", "short"),
            Some("Settings.Sync Settings.New Password Too Short")
        );
        assert_eq!(
            password_change_error("old", "longenough", "different1"),
            Some("Settings.Sync Settings.New Passwords Do Not Match")
        );
        assert_eq!(
            password_change_error("old", "longenough", "longenough"),
            None
        );
        assert!(password_change_token_usable(Some("jwt")));
        assert!(!password_change_token_usable(Some("")));
        assert!(account_action_blocked(false, true));
    }
}
