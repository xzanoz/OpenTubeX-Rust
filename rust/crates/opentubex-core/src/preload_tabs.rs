//! Pure rules of `src/preload/tabs.js`: the tab management API
//! surface exposed to the renderer, which IPC channel each method
//! uses, whether it sends, invokes, or subscribes, and the small
//! argument shaping the preload layer does itself.
//!
//! Caller boundary: Electron `ipcRenderer`, the shared
//! subscription helper, and every payload's contents stay with the
//! caller; this module is the table and the shaping decisions.
//! Preserved quirks: boolean flags marked strict are sent as
//! `value === true`, so any non-boolean becomes false; reorder and
//! restore-closed default their optional arguments to null; the
//! exit-fullscreen subscription is shared because every player
//! subscribes to it, and its per-tab filter treats a missing tab
//! id as matching every tab.

/// How a method reaches the main process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallKind {
    /// Fire and forget.
    Send,
    /// Returns a promise of the main process answer.
    Invoke,
    /// Listens for main process events; returns an unsubscribe.
    Subscribe,
    /// Listens through the shared subscription.
    SharedSubscribe,
}

/// Every method of the exposed `tabs` object, in source order:
/// name, call kind, and IPC channel.
pub const TAB_METHODS: &[(&str, CallKind, &str)] = &[
    ("rendererReady", CallKind::Send, "tabs-renderer-ready"),
    (
        "setShortcutsBlocked",
        CallKind::Invoke,
        "tabs-set-shortcuts-blocked",
    ),
    ("getState", CallKind::Invoke, "tabs-get-state"),
    (
        "getSyncSessions",
        CallKind::Invoke,
        "tabs-get-sync-sessions",
    ),
    (
        "applySyncSessions",
        CallKind::Invoke,
        "tabs-apply-sync-sessions",
    ),
    ("create", CallKind::Invoke, "tabs-create"),
    ("activate", CallKind::Send, "tabs-activate"),
    ("isActive", CallKind::Invoke, "tabs-is-active"),
    ("close", CallKind::Invoke, "tabs-close"),
    ("closeMultiple", CallKind::Invoke, "tabs-close-multiple"),
    ("duplicate", CallKind::Invoke, "tabs-duplicate"),
    ("move", CallKind::Send, "tabs-move"),
    ("reorder", CallKind::Send, "tabs-reorder"),
    ("setPinned", CallKind::Send, "tabs-set-pinned"),
    ("setColor", CallKind::Send, "tabs-set-color"),
    ("createGroup", CallKind::Invoke, "tabs-create-group"),
    ("updateGroup", CallKind::Invoke, "tabs-update-group"),
    ("deleteGroup", CallKind::Invoke, "tabs-delete-group"),
    ("setGroup", CallKind::Invoke, "tabs-set-group"),
    (
        "runOrganizerAction",
        CallKind::Invoke,
        "tabs-run-organizer-action",
    ),
    (
        "unloadLeastRecentlyUsed",
        CallKind::Invoke,
        "tabs-unload-least-recently-used",
    ),
    ("getMoveTargets", CallKind::Invoke, "tabs-get-move-targets"),
    ("moveToWindow", CallKind::Invoke, "tabs-move-to-window"),
    ("capturePreview", CallKind::Invoke, "tabs-capture-preview"),
    (
        "getCachedPreviews",
        CallKind::Invoke,
        "tabs-get-cached-previews",
    ),
    (
        "setPreviewsEnabled",
        CallKind::Send,
        "tabs-set-previews-enabled",
    ),
    (
        "setPreviewFilter",
        CallKind::Send,
        "tabs-set-preview-filter",
    ),
    (
        "setPreviewCapturePaused",
        CallKind::Send,
        "tabs-set-preview-capture-paused",
    ),
    (
        "requestPreviewRefresh",
        CallKind::Send,
        "tabs-request-preview-refresh",
    ),
    ("restoreClosed", CallKind::Invoke, "tabs-restore-closed"),
    ("clearClosed", CallKind::Invoke, "tabs-clear-closed"),
    ("reload", CallKind::Send, "tabs-reload"),
    ("setSelected", CallKind::Send, "tabs-set-selected"),
    (
        "onConfirmMultipleAction",
        CallKind::Subscribe,
        "tabs-confirm-multiple-action",
    ),
    (
        "respondConfirmMultipleAction",
        CallKind::Send,
        "tabs-confirm-multiple-action-response",
    ),
    (
        "onRequestReload",
        CallKind::Subscribe,
        "tabs-request-reload",
    ),
    (
        "setPlaybackState",
        CallKind::Send,
        "tabs-set-playback-state",
    ),
    (
        "setMediaSessionState",
        CallKind::Send,
        "tabs-set-media-session-state",
    ),
    (
        "onMediaSessionAction",
        CallKind::Subscribe,
        "tabs-request-media-session-action",
    ),
    ("setSkipSilence", CallKind::Send, "tabs-set-skip-silence"),
    ("updateTitle", CallKind::Send, "tabs-update-title"),
    ("updateAvatar", CallKind::Invoke, "tabs-update-avatar"),
    (
        "setAvatarsEnabled",
        CallKind::Send,
        "tabs-set-avatars-enabled",
    ),
    ("setLoading", CallKind::Send, "tabs-set-loading"),
    ("updateRoute", CallKind::Send, "tabs-update-route"),
    (
        "updateNavigationHistory",
        CallKind::Send,
        "tabs-update-nav-history",
    ),
    ("mountReady", CallKind::Send, "tabs-mount-ready"),
    ("mountFailed", CallKind::Send, "tabs-mount-failed"),
    ("presented", CallKind::Send, "tabs-presented"),
    ("setTabBarScroll", CallKind::Send, "tabs-set-tab-bar-scroll"),
    (
        "setContextMenuTab",
        CallKind::Send,
        "tabs-set-context-menu-tab",
    ),
    ("onStateUpdated", CallKind::Subscribe, "tabs-state-updated"),
    (
        "onOpenOrganizer",
        CallKind::Subscribe,
        "tabs-open-organizer",
    ),
    (
        "onExitFullscreen",
        CallKind::SharedSubscribe,
        "tabs-exit-fullscreen",
    ),
    (
        "onActiveChanged",
        CallKind::Subscribe,
        "tabs-active-changed",
    ),
    ("onGoHistory", CallKind::Subscribe, "tabs-go-history"),
];

/// The channel and kind for a method name.
pub fn tab_method(name: &str) -> Option<(CallKind, &'static str)> {
    TAB_METHODS
        .iter()
        .find(|(method, _, _)| *method == name)
        .map(|(_, kind, channel)| (*kind, *channel))
}

/// Methods whose boolean argument is coerced with `=== true`
/// before sending, so truthy non-booleans become false.
pub const STRICT_BOOLEAN_METHODS: &[&str] = &[
    "setShortcutsBlocked",
    "setPreviewsEnabled",
    "setSkipSilence",
    "setAvatarsEnabled",
    "setLoading",
];

pub fn strict_boolean(method: &str) -> bool {
    STRICT_BOOLEAN_METHODS.contains(&method)
}

/// The strict coercion itself: only the boolean `true` passes.
pub fn coerce_strict_boolean(is_boolean_true: bool) -> bool {
    is_boolean_true
}

/// Methods that wrap their arguments in one payload object
/// instead of sending them positionally.
pub const OBJECT_PAYLOAD_METHODS: &[&str] = &[
    "respondConfirmMultipleAction",
    "mountReady",
    "mountFailed",
    "presented",
];

/// Payload keys of the object-payload methods, in order.
pub fn object_payload_keys(method: &str) -> Option<&'static [&'static str]> {
    match method {
        "respondConfirmMultipleAction" => Some(&["requestId", "confirmed"]),
        "mountReady" | "mountFailed" => Some(&["tabId", "mountRevision"]),
        "presented" => Some(&["tabId", "selectionRevision"]),
        _ => None,
    }
}

/// `reorder(tabIds, requestId = null, groupChanges = null)`: the
/// defaults sent when the caller omits them.
pub const REORDER_DEFAULT_REQUEST_ID: Option<&str> = None;
pub const REORDER_DEFAULT_GROUP_CHANGES: Option<&str> = None;
/// `restoreClosed(closedTabId = null)`.
pub const RESTORE_CLOSED_DEFAULT_ID: Option<&str> = None;

/// Semantic tab colors `setColor` accepts, besides null.
pub const TAB_COLORS: &[&str] = &["red", "orange", "yellow", "green", "blue", "purple"];

pub fn is_tab_color(color: Option<&str>) -> bool {
    match color {
        None => true,
        Some(color) => TAB_COLORS.contains(&color),
    }
}

/// Playback states `setPlaybackState` reports.
pub const TAB_PLAYBACK_STATES: &[&str] = &["playing", "paused", "waiting", "failed", "none"];
/// Playback states in the media session summary.
pub const MEDIA_SESSION_PLAYBACK_STATES: &[&str] = &["playing", "paused", "none"];
/// Bulk actions a confirmation request can name.
pub const CONFIRM_MULTIPLE_ACTIONS: &[&str] = &["close", "load", "unload"];
/// Surfaces a context menu can target.
pub const CONTEXT_MENU_SURFACES: &[&str] = &["tab", "tabBar", "content", "subscriptionFeedTab"];
/// Subscription feed tabs a context menu can come from, besides null.
pub const CONTEXT_MENU_FEED_TABS: &[&str] = &[
    "videos",
    "shorts",
    "live",
    "posts",
    "all",
    "feeds",
    "platforms",
];

/// `onExitFullscreen(handler, tabId)`: a missing tab id hears
/// every tab; otherwise only its own.
pub fn exit_fullscreen_matches(subscribed_tab: Option<&str>, target_tab: &str) -> bool {
    subscribed_tab.is_none_or(|tab| tab == target_tab)
}

/// `onActiveChanged(handler, tabId)`: the `isActive` argument is
/// true for a missing tab id, else whether that tab became active.
pub fn active_changed_is_active(subscribed_tab: Option<&str>, active_tab: &str) -> bool {
    subscribed_tab.is_none_or(|tab| tab == active_tab)
}

/// `create` option defaults documented on the API.
pub const CREATE_DEFAULT_MAKE_ACTIVE: bool = true;
pub const CREATE_DEFAULT_INHERIT_FROM_OPENER: bool = false;
pub const CREATE_DEFAULT_PRELOAD_IN_BACKGROUND: bool = false;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn method_table_is_complete_and_unique() {
        assert_eq!(TAB_METHODS.len(), 56);
        for (index, (name, _, channel)) in TAB_METHODS.iter().enumerate() {
            assert!(TAB_METHODS[..index]
                .iter()
                .all(|(other, _, _)| other != name));
            assert!(channel.starts_with("tabs-"), "{name}");
        }
        assert_eq!(
            tab_method("getState"),
            Some((CallKind::Invoke, "tabs-get-state"))
        );
        assert_eq!(
            tab_method("activate"),
            Some((CallKind::Send, "tabs-activate"))
        );
        assert_eq!(
            tab_method("onExitFullscreen"),
            Some((CallKind::SharedSubscribe, "tabs-exit-fullscreen"))
        );
        assert_eq!(tab_method("bogus"), None);
    }

    #[test]
    fn argument_shaping() {
        assert!(strict_boolean("setLoading"));
        assert!(!strict_boolean("setPreviewCapturePaused"));
        assert!(coerce_strict_boolean(true));
        assert!(!coerce_strict_boolean(false));
        assert_eq!(
            object_payload_keys("presented"),
            Some(&["tabId", "selectionRevision"][..])
        );
        assert_eq!(object_payload_keys("activate"), None);
        assert!(is_tab_color(None) && is_tab_color(Some("blue")));
        assert!(!is_tab_color(Some("pink")));
    }

    #[test]
    fn subscription_filters() {
        assert!(exit_fullscreen_matches(None, "a"));
        assert!(exit_fullscreen_matches(Some("a"), "a"));
        assert!(!exit_fullscreen_matches(Some("a"), "b"));
        assert!(active_changed_is_active(None, "b"));
        assert!(!active_changed_is_active(Some("a"), "b"));
    }
}
