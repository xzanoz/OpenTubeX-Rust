//! Port of the pure decisions in `src/renderer/helpers/appShareActions.js`.
//! The unit tests mirror the pure cases of
//! `tests/unit/app-share-actions.test.mjs` (a profile action waits for the
//! switch to load, and the scope is configured before playlists load);
//! the queue, store, and promise timing in that file stay with the caller.
//!
//! Caller boundary: Capacitor detection, the store and its watcher, the
//! share-action queue, running an action, opening shared text, toasts, and
//! resolving a queued scope (`shareActionScope`) and the share playlist id
//! stay with the caller, which passes the resolved values in.

/// Toast icons per share action, as Font Awesome `[style, name]` pairs.
pub const ACTION_ICONS: [(&str, [&str; 2]); 4] = [
    ("favorites", ["fas", "heart"]),
    ("playlist", ["fas", "bookmark"]),
    ("queue", ["fas", "queue"]),
    ("download", ["fas", "download"]),
];

/// The actions that change a profile's data; downloads and opening a link
/// run in any profile.
pub const PROFILE_ACTIONS: [&str; 3] = ["favorites", "playlist", "queue"];

/// The toast icon for a successful action, if it has one.
pub fn action_icon(action: &str) -> Option<[&'static str; 2]> {
    ACTION_ICONS
        .iter()
        .find(|(name, _)| *name == action)
        .map(|(_, icon)| *icon)
}

pub fn is_profile_action(action: &str) -> bool {
    PROFILE_ACTIONS.contains(&action)
}

/// Initialization is a no-op outside Capacitor.
pub fn should_initialize(is_capacitor: bool) -> bool {
    is_capacitor
}

/// Whether a queued entry may run here. Profile actions wait until the
/// store shows their profile's data: a switch changes the active profile
/// before it loads its data, and a failed load leaves the playlists
/// unready. `target_scope` is the caller's resolved `shareActionScope`.
pub fn runs_here(
    action: &str,
    target_scope: Option<&str>,
    active_scope: Option<&str>,
    data_scope: Option<&str>,
    data_scope_loading: bool,
    playlists_ready: bool,
) -> bool {
    if !is_profile_action(action) {
        return true;
    }
    target_scope == active_scope
        && target_scope == data_scope
        && !data_scope_loading
        && playlists_ready
}

/// What draining one queued entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrainDecision {
    /// Open the shared text like the "OpenTubeX" entry.
    OpenSharedText,
    /// Not a known share action; drop it.
    Ignore,
    /// Run it as a share action.
    RunShareAction,
}

/// `is_known_share_action` is the caller's `SHARE_ACTIONS.has(action)`.
pub fn drain_decision(action: &str, is_known_share_action: bool) -> DrainDecision {
    if action == "open" {
        DrainDecision::OpenSharedText
    } else if !is_known_share_action {
        DrainDecision::Ignore
    } else {
        DrainDecision::RunShareAction
    }
}

/// How a finished share action reports its result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionReport {
    /// Android shows the message as a system toast, also over other apps;
    /// the message is returned to the queue.
    SystemMessage(String),
    /// iOS shows an in-app toast and returns nothing to the queue.
    Toast {
        message: String,
        icon: [&'static str; 2],
    },
}

pub fn action_report(is_ios: bool, ok: bool, action: &str, message: String) -> ActionReport {
    if !is_ios {
        return ActionReport::SystemMessage(message);
    }
    let icon = if ok {
        // The source indexes ACTION_ICONS directly; an unknown action
        // would pass an undefined icon, mirrored here by the error icon.
        action_icon(action).unwrap_or(["fas", "circle-exclamation"])
    } else {
        ["fas", "circle-exclamation"]
    };
    ActionReport::Toast { message, icon }
}

/// The share menu configuration kept in line with the settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShareConfiguration {
    pub watch_later: bool,
    pub playlist_name: String,
    pub scope: Option<String>,
    pub downloads: bool,
}

/// The playlist part of the configuration. Until the playlists load, the
/// entries keep their labels, but later shares already go to the profile
/// the app shows. The iOS share extension shows the playlist's name, which
/// is empty when the playlist is not found.
pub fn playlist_entry(playlist_id: &str, playlist_name: Option<&str>) -> (bool, String) {
    (
        playlist_id == "watchLater",
        playlist_name.unwrap_or("").to_string(),
    )
}

/// The configuration before the watcher first runs: only whether the share
/// playlist is Watch Later is known.
pub fn initial_configuration(share_playlist_id: &str) -> ShareConfiguration {
    ShareConfiguration {
        watch_later: share_playlist_id == "watchLater",
        ..ShareConfiguration::default()
    }
}

/// One watcher snapshot. The playlist entry is only read once the
/// playlists are ready.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchedShareState {
    pub ready: bool,
    pub scope: Option<String>,
    pub downloads: bool,
    pub playlist: Option<(bool, String)>,
}

/// The watched values: downloads need yt-dlp support and the setting.
pub fn watched_state(
    ready: bool,
    scope: Option<String>,
    supports_yt_dlp: bool,
    enable_downloads: bool,
    playlist: Option<(bool, String)>,
) -> WatchedShareState {
    WatchedShareState {
        ready,
        scope,
        downloads: supports_yt_dlp && enable_downloads,
        playlist: if ready { playlist } else { None },
    }
}

/// Merges a watcher snapshot into the configuration: scope and downloads
/// always update, the playlist entry only when it was read.
pub fn merge_configuration(
    configuration: &ShareConfiguration,
    watched: &WatchedShareState,
) -> ShareConfiguration {
    let mut merged = ShareConfiguration {
        scope: watched.scope.clone(),
        downloads: watched.downloads,
        ..configuration.clone()
    };
    if let Some((watch_later, playlist_name)) = &watched.playlist {
        merged.watch_later = *watch_later;
        merged.playlist_name = playlist_name.clone();
    }
    merged
}

/// Whether a watcher snapshot runs the queued actions again: on the first
/// snapshot, when the playlists become ready, or when the scope changes,
/// so actions that waited for either get their chance.
pub fn should_run_after_watch(
    previous: Option<&WatchedShareState>,
    current: &WatchedShareState,
) -> bool {
    match previous {
        None => true,
        Some(previous) => (current.ready && !previous.ready) || previous.scope != current.scope,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_action_waits_until_the_switch_loaded_its_data() {
        // The app switched to the action's profile, but still shows the
        // old one's data and is still loading.
        assert!(!runs_here(
            "queue",
            Some("new-profile"),
            Some("new-profile"),
            Some("old-profile"),
            true,
            true,
        ));
        assert!(runs_here(
            "queue",
            Some("new-profile"),
            Some("new-profile"),
            Some("new-profile"),
            false,
            true,
        ));
    }

    #[test]
    fn profile_actions_also_wait_for_playlists_and_their_own_profile() {
        for action in PROFILE_ACTIONS {
            assert!(!runs_here(
                action,
                Some("a"),
                Some("b"),
                Some("a"),
                false,
                true
            ));
            assert!(!runs_here(
                action,
                Some("a"),
                Some("a"),
                Some("a"),
                false,
                false
            ));
        }
        // Downloads and opening a link run in any profile.
        assert!(runs_here(
            "download",
            Some("a"),
            Some("b"),
            Some("c"),
            true,
            false
        ));
        assert!(runs_here("open", None, None, None, true, false));
    }

    #[test]
    fn scope_is_configured_before_playlists_load() {
        let watched = watched_state(
            false,
            Some("next-profile".to_string()),
            true,
            true,
            Some(playlist_entry("watchLater", None)),
        );
        let merged = merge_configuration(&initial_configuration("watchLater"), &watched);
        assert_eq!(merged.scope.as_deref(), Some("next-profile"));
        // The entries keep their labels until the playlists load.
        assert!(merged.watch_later);
        assert_eq!(merged.playlist_name, "");
        assert!(merged.downloads);
    }

    #[test]
    fn ready_snapshot_updates_the_playlist_entry() {
        let watched = watched_state(
            true,
            Some("a".to_string()),
            false,
            true,
            Some(playlist_entry("PL123", Some("Trips"))),
        );
        let merged = merge_configuration(&initial_configuration("watchLater"), &watched);
        assert!(!merged.watch_later);
        assert_eq!(merged.playlist_name, "Trips");
        // No yt-dlp support, so no download entry.
        assert!(!merged.downloads);
        assert_eq!(playlist_entry("watchLater", None), (true, String::new()));
    }

    #[test]
    fn watch_runs_on_first_ready_and_scope_change_only() {
        let not_ready = watched_state(false, Some("a".into()), true, true, None);
        let ready = watched_state(true, Some("a".into()), true, true, None);
        let other_scope = watched_state(true, Some("b".into()), true, true, None);
        assert!(should_run_after_watch(None, &not_ready));
        assert!(should_run_after_watch(Some(&not_ready), &ready));
        assert!(should_run_after_watch(Some(&ready), &other_scope));
        assert!(!should_run_after_watch(Some(&ready), &ready));
        assert!(!should_run_after_watch(Some(&ready), &not_ready));
    }

    #[test]
    fn drain_and_report_decisions() {
        assert_eq!(drain_decision("open", false), DrainDecision::OpenSharedText);
        assert_eq!(drain_decision("bogus", false), DrainDecision::Ignore);
        assert_eq!(drain_decision("queue", true), DrainDecision::RunShareAction);
        assert_eq!(
            action_report(false, true, "queue", "done".into()),
            ActionReport::SystemMessage("done".into())
        );
        assert_eq!(
            action_report(true, true, "queue", "done".into()),
            ActionReport::Toast {
                message: "done".into(),
                icon: ["fas", "queue"]
            }
        );
        assert_eq!(
            action_report(true, false, "queue", "nope".into()),
            ActionReport::Toast {
                message: "nope".into(),
                icon: ["fas", "circle-exclamation"]
            }
        );
        assert!(!should_initialize(false));
        assert!(should_initialize(true));
    }
}
