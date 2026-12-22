//! Port of
//! `src/renderer/components/Settings/YouTubeAccount/YouTubeAccountSettings.vue`
//! (pure logic).
//!
//! Caller boundary: rendering, translating label keys, the store,
//! profile switching, sync/import/sign-out requests, toasts, and the
//! sign-in prompt stay with the caller. There is no JS unit test for
//! this component; the tests below follow the source branches.

pub const TITLE_LABEL_KEY: &str = "Settings.YouTube Account Settings.YouTube Account Settings";
pub const TITLE_ICON_NAME: &str = "circle-user";
pub const WARNING_LABEL_KEY: &str = "Settings.YouTube Account Settings.Unofficial App Warning";
pub const WARNING_ICON_NAME: &str = "triangle-exclamation";
pub const CHANNEL_LABEL_KEY: &str = "Settings.YouTube Account Settings.YouTube Channel";
pub const PROFILE_FALLBACK_ICON_NAME: &str = "circle-user";
pub const PROFILE_CHECK_ICON_NAME: &str = "check";

/// One switch row bound directly to a setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchRow {
    pub setting: &'static str,
    pub title_key: &'static str,
    /// Description or tooltip key, as the row declares it.
    pub detail_key: &'static str,
    pub detail_is_tooltip: bool,
    pub icon_name: &'static str,
}

/// The setting switch rows in source order; the reply-notifications
/// row is included only where notification history is supported.
pub fn switch_rows(supports_notification_history: bool) -> Vec<SwitchRow> {
    let mut rows = vec![
        SwitchRow {
            setting: "youTubeAccountPlayback",
            title_key: "Settings.YouTube Account Settings.Play With Account",
            detail_key: "Tooltips.YouTube Account Settings.Play With Account",
            detail_is_tooltip: false,
            icon_name: "user-lock",
        },
        SwitchRow {
            setting: "youTubeAccountSyncSubscriptions",
            title_key: "Settings.YouTube Account Settings.Sync Subscriptions",
            detail_key: "Tooltips.YouTube Account Settings.Sync Subscriptions",
            detail_is_tooltip: false,
            icon_name: "subscriptions",
        },
        SwitchRow {
            setting: "youTubeAccountWatchHistory",
            title_key: "Settings.YouTube Account Settings.Add to YouTube Watch History",
            detail_key: "Tooltips.YouTube Account Settings.Add to YouTube Watch History",
            detail_is_tooltip: false,
            icon_name: "circle-play",
        },
        SwitchRow {
            setting: "youTubeAccountLoadRatings",
            title_key: "Settings.YouTube Account Settings.Show Ratings From YouTube",
            detail_key: "Settings.YouTube Account Settings.Ratings Notice",
            detail_is_tooltip: false,
            icon_name: "thumbs-up",
        },
    ];
    if supports_notification_history {
        rows.push(SwitchRow {
            setting: "youTubeAccountReplyNotifications",
            title_key: "Settings.YouTube Account Settings.Watch Posted Comments",
            detail_key: "Tooltips.YouTube Account Settings.Watch Posted Comments",
            detail_is_tooltip: false,
            icon_name: "comment-unread",
        });
    }
    rows
}

/// Channels can be switched only with more than one profile.
pub fn can_switch(profile_count: usize) -> bool {
    profile_count > 1
}

/// The list key of a profile: its page ID, or `own` for the account's
/// own channel.
pub fn profile_key(page_id: Option<&str>) -> &str {
    page_id.unwrap_or("own")
}

/// How one profile option renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfileOption {
    /// `button` when switching is possible, else `div`.
    pub element: &'static str,
    pub selected_class: bool,
    pub aria_pressed: Option<bool>,
    pub disabled: Option<bool>,
    pub show_check: bool,
}

pub fn profile_option(can_switch: bool, is_selected: bool, switching: bool) -> ProfileOption {
    ProfileOption {
        element: if can_switch { "button" } else { "div" },
        selected_class: can_switch && is_selected,
        aria_pressed: can_switch.then_some(is_selected),
        disabled: (can_switch && switching).then_some(true),
        show_check: can_switch && is_selected,
    }
}

/// Clicking the already selected profile does not switch again.
pub fn should_switch_profile(is_selected: bool) -> bool {
    !is_selected
}

/// The avatar source: the thumbnail, or empty for the fallback icon.
pub fn profile_thumbnail(thumbnail: Option<&str>) -> &str {
    thumbnail.unwrap_or("")
}

/// The watch-history toggle is on only when history is known not to
/// be paused (`historyPaused === false`).
pub fn history_toggle_value(history_paused: Option<bool>) -> bool {
    history_paused == Some(false)
}

/// The toggle is disabled until the pause state is known, and while
/// a change is being saved.
pub fn history_toggle_disabled(history_paused: Option<bool>, pausing: bool) -> bool {
    history_paused.is_none() || pausing
}

/// Toggling sends the inverse: checked means not paused.
pub fn history_paused_from_toggle(checked: bool) -> bool {
    !checked
}

/// Adding to watch history is disabled while it is paused.
pub fn add_to_history_disabled(history_paused: Option<bool>) -> bool {
    history_paused == Some(true)
}

/// A pause-state read applies only if no newer read or saved change
/// has superseded it.
pub fn accept_history_pause_read(update: u64, current_update: u64) -> bool {
    update == current_update
}

/// A saved pause change applies only to the channel it was made for.
pub fn accept_history_pause_set(same_account_key: bool) -> bool {
    same_account_key
}

/// Sync Now is disabled while syncing, or when neither subscriptions
/// nor playlists sync.
pub fn sync_now_disabled(syncing: bool, sync_subscriptions: bool, sync_playlists: bool) -> bool {
    syncing || (!sync_subscriptions && !sync_playlists)
}

/// The import prompt imports only on the `import` choice, and not
/// while an import is already running.
pub fn should_import_history(choice: Option<&str>, importing: bool) -> bool {
    choice == Some("import") && !importing
}

pub const IMPORT_PROMPT_VALUES: [&str; 2] = ["import", "cancel"];
pub const IMPORT_PROMPT_ICONS: [&str; 2] = ["clock-rotate-left", "xmark"];
pub const KEEP_PLAYLISTS_PROMPT_VALUES: [&str; 3] = ["keep", "remove", "cancel"];
pub const KEEP_PLAYLISTS_PROMPT_ICONS: [&str; 3] = ["floppy-disk", "trash", "xmark"];

/// Whether ending playlist sync asks first. When unsure (the check
/// failed), it asks, as ending without asking removes the playlists.
pub fn asks_before_ending_sync(has_playlists: Option<bool>) -> bool {
    has_playlists.unwrap_or(true)
}

/// What a keep-playlists prompt choice does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeepPlaylistsChoice {
    /// Keep the playlists, then end the sync.
    Keep,
    /// End the sync, removing the playlists.
    Remove,
    /// Cancel or dismiss: nothing ends.
    Cancel,
}

pub fn keep_playlists_choice(choice: Option<&str>) -> KeepPlaylistsChoice {
    match choice {
        Some("keep") => KeepPlaylistsChoice::Keep,
        Some("remove") => KeepPlaylistsChoice::Remove,
        _ => KeepPlaylistsChoice::Cancel,
    }
}

/// Turning playlist sync on enables it; turning it off ends the sync
/// through the keep-playlists flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncPlaylistsChange {
    Enable,
    EndSync,
}

pub fn sync_playlists_change(value: bool) -> SyncPlaylistsChange {
    if value {
        SyncPlaylistsChange::Enable
    } else {
        SyncPlaylistsChange::EndSync
    }
}

/// The sign-out toast: a failed revoke still signs out locally.
pub fn sign_out_label_key(revoked: bool) -> &'static str {
    if revoked {
        "Settings.YouTube Account Settings.Signed Out"
    } else {
        "Settings.YouTube Account Settings.Revoke Failed"
    }
}

/// The message shown for an error: an `Error`'s message, else its
/// string form. The caller passes both forms.
pub fn error_message<'a>(error_message: Option<&'a str>, stringified: &'a str) -> &'a str {
    error_message.unwrap_or(stringified)
}

/// A manual sync shows its toast only when it synced.
pub fn show_synced_toast(synced: bool) -> bool {
    synced
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_switching_branches() {
        assert!(!can_switch(0));
        assert!(!can_switch(1));
        assert!(can_switch(2));
        assert_eq!(profile_key(None), "own");
        assert_eq!(profile_key(Some("page1")), "page1");
        assert_eq!(profile_thumbnail(None), "");
        assert_eq!(
            profile_thumbnail(Some("https://example.com/a.jpg")),
            "https://example.com/a.jpg"
        );
        assert!(!should_switch_profile(true));
        assert!(should_switch_profile(false));
    }

    #[test]
    fn profile_option_rendering() {
        let selected = profile_option(true, true, false);
        assert_eq!(selected.element, "button");
        assert!(selected.selected_class);
        assert_eq!(selected.aria_pressed, Some(true));
        assert_eq!(selected.disabled, None);
        assert!(selected.show_check);
        let switching = profile_option(true, false, true);
        assert_eq!(switching.disabled, Some(true));
        assert_eq!(switching.aria_pressed, Some(false));
        let single = profile_option(false, true, true);
        assert_eq!(single.element, "div");
        assert!(!single.selected_class);
        assert_eq!(single.aria_pressed, None);
        assert_eq!(single.disabled, None);
        assert!(!single.show_check);
    }

    #[test]
    fn history_pause_toggle() {
        assert!(history_toggle_value(Some(false)));
        assert!(!history_toggle_value(Some(true)));
        assert!(!history_toggle_value(None));
        assert!(history_toggle_disabled(None, false));
        assert!(history_toggle_disabled(Some(false), true));
        assert!(!history_toggle_disabled(Some(false), false));
        assert!(history_paused_from_toggle(false));
        assert!(!history_paused_from_toggle(true));
        assert!(add_to_history_disabled(Some(true)));
        assert!(!add_to_history_disabled(Some(false)));
        assert!(!add_to_history_disabled(None));
        assert!(accept_history_pause_read(2, 2));
        assert!(!accept_history_pause_read(1, 2));
        assert!(accept_history_pause_set(true));
        assert!(!accept_history_pause_set(false));
    }

    #[test]
    fn sync_and_import_gates() {
        assert!(sync_now_disabled(true, true, true));
        assert!(sync_now_disabled(false, false, false));
        assert!(!sync_now_disabled(false, true, false));
        assert!(!sync_now_disabled(false, false, true));
        assert!(should_import_history(Some("import"), false));
        assert!(!should_import_history(Some("import"), true));
        assert!(!should_import_history(Some("cancel"), false));
        assert!(!should_import_history(None, false));
        assert!(show_synced_toast(true));
        assert!(!show_synced_toast(false));
    }

    #[test]
    fn keep_playlists_flow() {
        assert!(asks_before_ending_sync(Some(true)));
        assert!(!asks_before_ending_sync(Some(false)));
        // Unsure asks.
        assert!(asks_before_ending_sync(None));
        assert_eq!(
            keep_playlists_choice(Some("keep")),
            KeepPlaylistsChoice::Keep
        );
        assert_eq!(
            keep_playlists_choice(Some("remove")),
            KeepPlaylistsChoice::Remove
        );
        assert_eq!(
            keep_playlists_choice(Some("cancel")),
            KeepPlaylistsChoice::Cancel
        );
        assert_eq!(keep_playlists_choice(None), KeepPlaylistsChoice::Cancel);
        assert_eq!(sync_playlists_change(true), SyncPlaylistsChange::Enable);
        assert_eq!(sync_playlists_change(false), SyncPlaylistsChange::EndSync);
    }

    #[test]
    fn rows_and_messages() {
        assert_eq!(switch_rows(false).len(), 4);
        let rows = switch_rows(true);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].setting, "youTubeAccountPlayback");
        assert_eq!(rows[4].setting, "youTubeAccountReplyNotifications");
        assert_eq!(
            sign_out_label_key(true),
            "Settings.YouTube Account Settings.Signed Out"
        );
        assert_eq!(
            sign_out_label_key(false),
            "Settings.YouTube Account Settings.Revoke Failed"
        );
        assert_eq!(error_message(Some("boom"), "Error: boom"), "boom");
        assert_eq!(error_message(None, "boom"), "boom");
    }
}
