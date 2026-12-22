//! Port of `src/renderer/composables/useCapacitorIntegrations.js`
//! (pure logic).
//!
//! Caller boundary: registering Capacitor plugin listeners, opening
//! URLs, dispatching to the store, dynamic imports, timers, DOM focus
//! and events, and removing listeners on unmount stay with the caller.
//! The OIDC, widget-page, notification-link and external-media checks
//! are other helpers; the caller passes their results in. Tests
//! follow the source branches (the JS tests read the source text).

/// Delay before an Android background state is rechecked.
pub const BACKGROUND_STATE_CHECK_DELAY_MS: u64 = 250;
/// Recheck delay while a launcher return is still in progress.
pub const LAUNCHER_RETURN_RECHECK_MS: u64 = 10_000;

pub const DOWNLOADS_SHORTCUT_ID: &str = "downloads";
pub const REFRESH_SUBSCRIPTIONS_SHORTCUT_ID: &str = "refreshSubscriptions";
pub const DOWNLOADS_SETTINGS_PAGE: &str = "downloads";
pub const FILE_NOT_FOUND_LABEL_KEY: &str = "Downloads.File Not Found";
pub const PROXY_ERROR_LABEL_KEY: &str = "Settings.Proxy Settings[\"Error getting network information. Is your proxy configured properly?\"]";
pub const FOCUS_SEARCH_EVENT: &str = "opentubex:focus-search";
pub const STARTUP_SPLASH_HIDDEN_EVENT: &str = "startup-splash-hidden";
pub const ANDROID_TASK_REMOVED_EVENT: &str = "opentubex:android-task-removed";

/// The iOS share extension URL, which only wakes the app:
/// `/^opentubex(?:-nightly)?:\/\/share\/?$/`.
pub fn is_share_url(url: &str) -> bool {
    let rest = match url
        .strip_prefix("opentubex://")
        .or_else(|| url.strip_prefix("opentubex-nightly://"))
    {
        Some(rest) => rest,
        None => return false,
    };
    rest == "share" || rest == "share/"
}

/// The target of an opened app URL: the app scheme is stripped, and
/// the colon iOS URL handling can drop from an embedded `http` or
/// `https` protocol is restored.
pub fn open_url_target(url: &str) -> String {
    let stripped = strip_app_scheme(url);
    for scheme in ["https", "http"] {
        if let Some(rest) = stripped.strip_prefix(&format!("{scheme}//")) {
            return format!("{scheme}://{rest}");
        }
    }
    stripped.to_string()
}

/// `/^opentubex(?:-nightly)?:(?:\/\/)?/` removed from the front.
fn strip_app_scheme(url: &str) -> &str {
    for prefix in ["opentubex-nightly:", "opentubex:"] {
        if let Some(rest) = url.strip_prefix(prefix) {
            return rest.strip_prefix("//").unwrap_or(rest);
        }
    }
    url
}

/// A Facebook watch link without a numeric video ID cannot be opened
/// as external media (Android intent filters cannot require the
/// query parameter), so it goes to the external-link handler.
pub fn is_facebook_watch_without_video_id(
    hostname: &str,
    pathname: &str,
    video_param: Option<&str>,
) -> bool {
    (hostname == "facebook.com" || hostname.ends_with(".facebook.com"))
        && (pathname == "/watch" || pathname == "/watch/")
        && !video_param.is_some_and(|value| {
            !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
        })
}

/// What an app-shortcut click does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutAction<'a> {
    /// Open the downloads settings page.
    ShowDownloads,
    /// Request a subscription feed refresh, then open the path.
    RefreshAndOpen(&'a str),
    /// Open the shortcut's path.
    Open(&'a str),
    /// Unknown shortcut: nothing happens.
    Ignore,
}

/// The shortcut click branch; `path` is `getAppShortcutPath`'s result.
pub fn shortcut_action<'a>(shortcut_id: &str, path: Option<&'a str>) -> ShortcutAction<'a> {
    if shortcut_id == DOWNLOADS_SHORTCUT_ID {
        return ShortcutAction::ShowDownloads;
    }
    match path {
        None => ShortcutAction::Ignore,
        Some(path) if shortcut_id == REFRESH_SUBSCRIPTIONS_SHORTCUT_ID => {
            ShortcutAction::RefreshAndOpen(path)
        }
        Some(path) => ShortcutAction::Open(path),
    }
}

/// What an `appUrlOpen` event does with the retained launch URL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppUrlOpen {
    /// The listener also receives the launch URL; open it once only.
    IgnoreRetainedLaunch,
    /// Open the URL. `replaces_launch` says whether it replaces the
    /// launch URL opened at the end of setup: sign-in callbacks are
    /// not destinations, so they neither replace nor get replaced.
    Open { replaces_launch: bool },
}

pub fn app_url_open(
    retained_launch_url: Option<&str>,
    url: &str,
    url_is_oidc_callback: bool,
    launch_url_is_oidc_callback: bool,
) -> AppUrlOpen {
    if retained_launch_url.is_some_and(|retained| retained == url) {
        return AppUrlOpen::IgnoreRetainedLaunch;
    }
    AppUrlOpen::Open {
        replaces_launch: !url_is_oidc_callback && !launch_url_is_oidc_callback,
    }
}

/// Search can take focus once data is ready and no prompt makes the
/// top navigation inert.
pub fn can_focus_search(data_ready: bool, any_prompt_open: bool) -> bool {
    data_ready && !any_prompt_open
}

/// What an `appStateChange` event does with visibility. On Android
/// going inactive, the launcher-return handoff is checked after a
/// delay instead of hiding or pausing right away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppStateAction {
    DelayBackgroundCheck,
    ApplyVisible(bool),
}

pub fn app_state_action(is_android: bool, is_active: bool) -> AppStateAction {
    if is_android && !is_active {
        AppStateAction::DelayBackgroundCheck
    } else {
        AppStateAction::ApplyVisible(is_active)
    }
}

/// The delayed background check hides and maybe pauses only when it
/// is still the latest app-state version and the app is inactive.
pub fn background_check_applies(version: u64, current_version: u64, state_is_active: bool) -> bool {
    version == current_version && !state_is_active
}

/// The shortcut IDs registered for the platform: without yt-dlp
/// support the downloads shortcut is filtered out.
pub fn registered_shortcut_ids<'a>(
    shortcut_ids: &[&'a str],
    supports_yt_dlp: bool,
) -> Vec<&'a str> {
    shortcut_ids
        .iter()
        .copied()
        .filter(|id| supports_yt_dlp || *id != DOWNLOADS_SHORTCUT_ID)
        .collect()
}

/// A local-notification action: dismiss only marks the target read;
/// any other action also opens the entry. Without a target, nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationAction {
    Ignore,
    MarkReadOnly,
    MarkReadAndOpen,
}

pub fn notification_action(action_id: &str, has_target: bool) -> NotificationAction {
    if !has_target {
        NotificationAction::Ignore
    } else if action_id == "dismiss" {
        NotificationAction::MarkReadOnly
    } else {
        NotificationAction::MarkReadAndOpen
    }
}

/// The live-reminder link for a video, opened in a new tab.
pub fn live_reminder_url(video_id: &str) -> String {
    format!("https://www.youtube.com/watch?v={video_id}")
}

/// Cleanup steps of the registered integrations, in source order.
pub const CLEANUP_STEPS: [&str; 13] = [
    "clearBackgroundStateTimeout",
    "stopShortcutUpdates",
    "stopHomeWidgetUpdates",
    "shortcutHandle.remove",
    "backButtonHandle.remove",
    "removeAndroidBack",
    "urlHandle.remove",
    "appStateHandle.remove",
    "removeAndroidTaskRemovedListener",
    "playbackScreenWake.setAppActive(false)",
    "setAndroidAppActive(null)",
    "setAndroidAppVisible(null)",
    "removeReminderAndMediaActionsAndStopMediaButtonSetting",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_url_matches_exactly() {
        assert!(is_share_url("opentubex://share"));
        assert!(is_share_url("opentubex://share/"));
        assert!(is_share_url("opentubex-nightly://share"));
        assert!(!is_share_url("opentubex://share/extra"));
        assert!(!is_share_url("opentubex:share"));
        assert!(!is_share_url("https://example.com/share"));
    }

    #[test]
    fn open_url_target_strips_scheme_and_restores_colon() {
        assert_eq!(
            open_url_target("opentubex://https://www.youtube.com/watch?v=1"),
            "https://www.youtube.com/watch?v=1"
        );
        // iOS can drop the embedded protocol's colon.
        assert_eq!(
            open_url_target("opentubex://https//www.youtube.com/watch?v=1"),
            "https://www.youtube.com/watch?v=1"
        );
        assert_eq!(
            open_url_target("opentubex:http//example.com"),
            "http://example.com"
        );
        assert_eq!(
            open_url_target("opentubex-nightly://https//example.com"),
            "https://example.com"
        );
        // A plain web URL passes through unchanged.
        assert_eq!(
            open_url_target("https://example.com"),
            "https://example.com"
        );
        // Only the leading scheme is stripped.
        assert_eq!(
            open_url_target("opentubex://opentubex://example.com"),
            "opentubex://example.com"
        );
    }

    #[test]
    fn facebook_watch_needs_numeric_video_id() {
        assert!(is_facebook_watch_without_video_id(
            "facebook.com",
            "/watch",
            None
        ));
        assert!(is_facebook_watch_without_video_id(
            "www.facebook.com",
            "/watch/",
            Some("abc")
        ));
        assert!(is_facebook_watch_without_video_id(
            "facebook.com",
            "/watch",
            Some("")
        ));
        assert!(!is_facebook_watch_without_video_id(
            "facebook.com",
            "/watch",
            Some("123")
        ));
        assert!(!is_facebook_watch_without_video_id(
            "facebook.com",
            "/videos/1",
            None
        ));
        assert!(!is_facebook_watch_without_video_id(
            "notfacebook.com",
            "/watch",
            None
        ));
        assert!(!is_facebook_watch_without_video_id(
            "facebook.com.evil.example",
            "/watch",
            None
        ));
    }

    #[test]
    fn shortcut_click_branches() {
        assert_eq!(
            shortcut_action("downloads", None),
            ShortcutAction::ShowDownloads
        );
        assert_eq!(
            shortcut_action("refreshSubscriptions", Some("/subscriptions")),
            ShortcutAction::RefreshAndOpen("/subscriptions")
        );
        assert_eq!(
            shortcut_action("userplaylists", Some("/userplaylists")),
            ShortcutAction::Open("/userplaylists")
        );
        assert_eq!(shortcut_action("unknown", None), ShortcutAction::Ignore);
    }

    #[test]
    fn retained_launch_url_opens_once() {
        assert_eq!(
            app_url_open(Some("opentubex://a"), "opentubex://a", false, false),
            AppUrlOpen::IgnoreRetainedLaunch
        );
        assert_eq!(
            app_url_open(Some("opentubex://a"), "opentubex://b", false, false),
            AppUrlOpen::Open {
                replaces_launch: true
            }
        );
        // An OIDC callback neither replaces nor gets replaced.
        assert_eq!(
            app_url_open(None, "callback", true, false),
            AppUrlOpen::Open {
                replaces_launch: false
            }
        );
        assert_eq!(
            app_url_open(None, "opentubex://b", false, true),
            AppUrlOpen::Open {
                replaces_launch: false
            }
        );
    }

    #[test]
    fn focus_and_app_state_branches() {
        assert!(can_focus_search(true, false));
        assert!(!can_focus_search(false, false));
        assert!(!can_focus_search(true, true));
        assert_eq!(
            app_state_action(true, false),
            AppStateAction::DelayBackgroundCheck
        );
        assert_eq!(
            app_state_action(true, true),
            AppStateAction::ApplyVisible(true)
        );
        assert_eq!(
            app_state_action(false, false),
            AppStateAction::ApplyVisible(false)
        );
        assert!(background_check_applies(3, 3, false));
        assert!(!background_check_applies(2, 3, false));
        assert!(!background_check_applies(3, 3, true));
    }

    #[test]
    fn shortcuts_and_notifications() {
        let ids = [
            "refreshSubscriptions",
            "userplaylists",
            "history",
            "downloads",
        ];
        assert_eq!(registered_shortcut_ids(&ids, true), ids);
        assert_eq!(
            registered_shortcut_ids(&ids, false),
            ["refreshSubscriptions", "userplaylists", "history"]
        );
        assert_eq!(
            notification_action("dismiss", true),
            NotificationAction::MarkReadOnly
        );
        assert_eq!(
            notification_action("open", true),
            NotificationAction::MarkReadAndOpen
        );
        assert_eq!(
            notification_action("open", false),
            NotificationAction::Ignore
        );
        assert_eq!(
            live_reminder_url("abc123"),
            "https://www.youtube.com/watch?v=abc123"
        );
    }
}
