//! Pure decisions of `useCommandPalette`
//! (`src/renderer/composables/useCommandPalette.js`), the command
//! palette's state, commands, and video sources.
//!
//! Caller boundary: Vue refs and computed values, the store, router
//! and tab navigation, lazy registry loading, external player
//! launching, and DOM events stay with the caller. There is no
//! JavaScript unit test for this composable, so the tests below follow
//! its rules. Preserved quirks: the downloads list keeps its previous
//! identity when nothing changed, and playing the queued video that is
//! already open seeks to zero instead of navigating, because no Watch
//! page loads to take the played marker.

/// Whether logical tabs are in use: Electron or Capacitor.
pub fn uses_logical_tabs(is_electron: bool, is_capacitor: bool) -> bool {
    is_electron || is_capacitor
}

/// Whether the palette may open: not over the tutorial, and not over
/// another prompt while it is still closed.
pub fn can_open(show_tutorial: bool, already_open: bool, any_prompt_open: bool) -> bool {
    !show_tutorial && (already_open || !any_prompt_open)
}

/// Whether the command list is built: only while open with the
/// registry loaded.
pub fn commands_built(open: bool, registry_loaded: bool) -> bool {
    open && registry_loaded
}

/// One download as the palette lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct PaletteDownload {
    pub id: String,
    pub title: String,
    pub status: String,
}

/// Whether the downloads list is unchanged, so the previous list keeps
/// its identity.
pub fn downloads_unchanged(previous: &[PaletteDownload], next: &[PaletteDownload]) -> bool {
    previous == next
}

/// Whether a library video plays in the external player instead of
/// navigating: Electron, an external player configured, and the
/// default viewing mode set to it.
pub fn plays_externally(is_electron: bool, external_player: &str, viewing_mode: &str) -> bool {
    is_electron && !external_player.is_empty() && viewing_mode == "external_player"
}

/// Whether playback progress is saved for the external player launch.
pub fn saves_progress(mode: &str) -> bool {
    matches!(mode, "auto" | "semi-auto")
}

/// Start time for the external player: saved progress when saving,
/// else zero; a missing history entry counts as zero.
pub fn external_start_time(save_progress: bool, watch_progress: Option<f64>) -> f64 {
    if save_progress {
        watch_progress.unwrap_or(0.0)
    } else {
        0.0
    }
}

/// Whether a successfully opened external video is marked watched:
/// history is remembered, the tab is not incognito, and the entry can
/// be marked.
pub fn marks_watched(
    opened: bool,
    remember_history: bool,
    incognito: bool,
    can_mark: bool,
) -> bool {
    opened && remember_history && !incognito && can_mark
}

/// A path with the `timestamp` query parameter removed, for comparing
/// the queued video's route with the current one. Other parameters and
/// the hash keep their order; a query left empty drops its `?`.
pub fn without_timestamp(full_path: &str) -> String {
    let (before_hash, hash) = match full_path.split_once('#') {
        Some((before, hash)) => (before, Some(hash)),
        None => (full_path, None),
    };
    let (path, query) = match before_hash.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (before_hash, None),
    };
    let kept: Vec<&str> = query
        .map(|query| {
            query
                .split('&')
                .filter(|pair| !pair.is_empty() && pair.split('=').next() != Some("timestamp"))
                .collect()
        })
        .unwrap_or_default();
    let mut result = path.to_owned();
    if !kept.is_empty() {
        result.push('?');
        result.push_str(&kept.join("&"));
    }
    if let Some(hash) = hash {
        result.push('#');
        result.push_str(hash);
    }
    result
}

/// Whether the queued video is already the current route, ignoring
/// timestamps, so it restarts in place instead of navigating.
pub fn queued_video_is_current(target: &str, current: Option<&str>) -> bool {
    current.is_some_and(|current| without_timestamp(target) == without_timestamp(current))
}

/// Media tab a restart is dispatched to: the presented tab with
/// logical tabs, else the web player.
pub fn restart_media_tab(uses_logical_tabs: bool, presented_tab_id: Option<&str>) -> &str {
    if uses_logical_tabs {
        presented_tab_id.unwrap_or("web")
    } else {
        "web"
    }
}

/// Whether closing shortcut tabs also closes the window: no tabs
/// remain.
pub fn closes_window(has_remaining_tabs: bool) -> bool {
    !has_remaining_tabs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_opens_only_without_tutorial_or_prompt() {
        assert!(uses_logical_tabs(true, false));
        assert!(uses_logical_tabs(false, true));
        assert!(!uses_logical_tabs(false, false));
        assert!(can_open(false, false, false));
        assert!(can_open(false, true, true));
        assert!(!can_open(true, false, false));
        assert!(!can_open(false, false, true));
        assert!(commands_built(true, true));
        assert!(!commands_built(true, false));
    }

    #[test]
    fn downloads_keep_identity_when_unchanged() {
        let download = PaletteDownload {
            id: "a".into(),
            title: "One".into(),
            status: "done".into(),
        };
        assert!(downloads_unchanged(
            std::slice::from_ref(&download),
            std::slice::from_ref(&download)
        ));
        let renamed = PaletteDownload {
            title: "Two".into(),
            ..download.clone()
        };
        assert!(!downloads_unchanged(&[download], &[renamed]));
    }

    #[test]
    fn external_playback_gates() {
        assert!(plays_externally(true, "mpv", "external_player"));
        assert!(!plays_externally(false, "mpv", "external_player"));
        assert!(!plays_externally(true, "", "external_player"));
        assert!(!plays_externally(true, "mpv", "theatre"));
        assert!(saves_progress("auto"));
        assert!(saves_progress("semi-auto"));
        assert!(!saves_progress("never"));
        assert_eq!(external_start_time(true, Some(42.0)), 42.0);
        assert_eq!(external_start_time(true, None), 0.0);
        assert_eq!(external_start_time(false, Some(42.0)), 0.0);
        assert!(marks_watched(true, true, false, true));
        assert!(!marks_watched(true, true, true, true));
        assert!(!marks_watched(false, true, false, true));
    }

    #[test]
    fn queued_video_route_ignores_timestamp() {
        assert_eq!(without_timestamp("/watch?v=1&timestamp=30"), "/watch?v=1");
        assert_eq!(without_timestamp("/watch?timestamp=30"), "/watch");
        assert_eq!(without_timestamp("/watch?timestamp=30#frag"), "/watch#frag");
        assert!(queued_video_is_current(
            "/watch?v=1&timestamp=30",
            Some("/watch?v=1")
        ));
        assert!(!queued_video_is_current("/watch?v=2", Some("/watch?v=1")));
        assert!(!queued_video_is_current("/watch?v=1", None));
        assert_eq!(restart_media_tab(true, Some("tab-1")), "tab-1");
        assert_eq!(restart_media_tab(false, Some("tab-1")), "web");
        assert!(closes_window(false));
        assert!(!closes_window(true));
    }
}
