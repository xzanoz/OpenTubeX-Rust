//! Port of `src/renderer/components/TabBar/TabSwitcherOverlay.vue`
//! (pure logic only).
//!
//! Caller boundary: Vue rendering, the store, timers, Electron preview
//! capture/IPC, DOM scrolling, and the tab preview/avatar/icon helpers stay
//! with the caller. It supplies tab ids, resolved URLs, and scroll metrics,
//! then performs the selection/scroll action returned here.

/// Hold time before the Ctrl+Tab menu mounts; a quick release just commits.
pub const TAB_SWITCHER_HOLD_DELAY_MS: u64 = 150;
/// Fallback preview icon when a tab has no page icon.
pub const FALLBACK_PREVIEW_ICON: &str = "display";

/// `wrapTabSwitcherIndex`: `(index + length) % length`. `None` for an empty
/// list, where JS would produce `NaN` (callers already guard `length <= 1`).
pub fn wrap_tab_switcher_index(index: i64, length: usize) -> Option<usize> {
    if length == 0 {
        return None;
    }
    Some((index + length as i64).rem_euclid(length as i64) as usize)
}

/// `cycleTabSwitcher` does nothing with at most one tab.
pub fn can_cycle_tab_switcher(tab_count: usize) -> bool {
    tab_count > 1
}

/// First selection when cycling from the active tab; a missing active tab
/// counts as index 0 (`Math.max(0, findIndex(...))`).
pub fn initial_tab_switcher_index(
    active_index: Option<usize>,
    direction: i64,
    tab_count: usize,
) -> Option<usize> {
    wrap_tab_switcher_index(active_index.unwrap_or(0) as i64 + direction, tab_count)
}

/// `isTabSwitcherActive`: the hold timer is pending or the menu is visible.
pub fn is_tab_switcher_active(open_timer_pending: bool, visible: bool) -> bool {
    open_timer_pending || visible
}

/// `tabSwitcherSelectedTabId` for `aria-activedescendant`.
pub fn tab_switcher_selected_option_id(tab_id: Option<&str>) -> Option<String> {
    tab_id.map(|id| format!("tab-switcher-option-{id}"))
}

/// Keyup commits the selection once Control is released.
pub fn keyup_commits_tab_switcher(active: bool, key: &str, ctrl_key: bool) -> bool {
    active && (key == "Control" || !ctrl_key)
}

/// A URL is usable until it is the one recorded as failed for that tab.
/// `None` mirrors a missing preview/avatar URL, which JS also hides.
pub fn usable_tab_switcher_url<'a>(
    candidate: Option<&'a str>,
    failed_url: Option<&str>,
) -> Option<&'a str> {
    match candidate {
        Some(url) if Some(url) != failed_url => Some(url),
        _ => None,
    }
}

/// Avatar candidate: `getTabAvatarUrl(tab) || getTabPreviewFallbackUrl(tab)`
/// with empty strings falling through, as in JS.
pub fn tab_switcher_avatar_candidate<'a>(
    avatar_url: Option<&'a str>,
    fallback_url: Option<&'a str>,
) -> Option<&'a str> {
    [avatar_url, fallback_url]
        .into_iter()
        .flatten()
        .find(|url| !url.is_empty())
}

/// Preview URL for a tab: a non-empty cached capture wins over the video
/// thumbnail; `None` entries are filtered out of the map.
pub fn tab_switcher_preview_url<'a>(
    cached_data_url: Option<&'a str>,
    video_thumbnail_url: Option<&'a str>,
) -> Option<&'a str> {
    match cached_data_url {
        Some(url) if !url.is_empty() => Some(url),
        _ => video_thumbnail_url,
    }
}

/// Whether a late preview response may still be applied.
pub fn tab_switcher_preview_response_current(
    request_id: u64,
    current_request_id: u64,
    visible: bool,
) -> bool {
    request_id == current_request_id && visible
}

/// Preview loading only runs with previews on, in Electron, with the IPC.
pub fn should_load_tab_switcher_previews(
    show_tab_previews: bool,
    is_electron: bool,
    has_cached_previews_ipc: bool,
) -> bool {
    show_tab_previews && is_electron && has_cached_previews_ipc
}

/// Which axis a wheel event scrolls, and by how much.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TabSwitcherWheelScroll {
    Vertical(f64),
    Horizontal(f64),
    None,
}

/// `handleTabSwitcherWheel`: the larger delta wins; vertical scrolling is
/// preferred when the switcher wraps into multiple rows.
pub fn tab_switcher_wheel_scroll(
    delta_x: f64,
    delta_y: f64,
    scroll_height: f64,
    client_height: f64,
) -> TabSwitcherWheelScroll {
    let delta = if delta_x.abs() > delta_y.abs() {
        delta_x
    } else {
        delta_y
    };
    if delta == 0.0 {
        TabSwitcherWheelScroll::None
    } else if scroll_height > client_height {
        TabSwitcherWheelScroll::Vertical(delta)
    } else {
        TabSwitcherWheelScroll::Horizontal(delta)
    }
}

/// Tab to activate on commit: only a different selected tab activates.
pub fn tab_switcher_commit_target<'a>(
    selected_tab_id: Option<&'a str>,
    active_tab_id: Option<&str>,
) -> Option<&'a str> {
    match selected_tab_id {
        Some(id) if Some(id) != active_tab_id => Some(id),
        _ => None,
    }
}

/// `getTabPageIcon(tab) || ['fas', 'display']`, icon name only.
pub fn tab_switcher_fallback_icon(page_icon: Option<&str>) -> &str {
    match page_icon {
        Some(icon) if !icon.is_empty() => icon,
        _ => FALLBACK_PREVIEW_ICON,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_and_initial_selection() {
        assert_eq!(wrap_tab_switcher_index(3, 3), Some(0));
        assert_eq!(wrap_tab_switcher_index(-1, 3), Some(2));
        assert_eq!(wrap_tab_switcher_index(0, 0), None);
        assert!(!can_cycle_tab_switcher(1));
        assert!(can_cycle_tab_switcher(2));
        assert_eq!(initial_tab_switcher_index(Some(2), 1, 3), Some(0));
        assert_eq!(initial_tab_switcher_index(None, -1, 3), Some(2));
    }

    #[test]
    fn active_and_keyup() {
        assert!(is_tab_switcher_active(true, false));
        assert!(is_tab_switcher_active(false, true));
        assert!(!is_tab_switcher_active(false, false));
        assert!(keyup_commits_tab_switcher(true, "Control", false));
        assert!(keyup_commits_tab_switcher(true, "Tab", false));
        assert!(!keyup_commits_tab_switcher(true, "Tab", true));
        assert!(!keyup_commits_tab_switcher(false, "Control", false));
        assert_eq!(
            tab_switcher_selected_option_id(Some("abc")).as_deref(),
            Some("tab-switcher-option-abc")
        );
        assert_eq!(tab_switcher_selected_option_id(None), None);
    }

    #[test]
    fn urls_hide_after_failure() {
        assert_eq!(usable_tab_switcher_url(Some("a"), None), Some("a"));
        assert_eq!(usable_tab_switcher_url(Some("a"), Some("a")), None);
        assert_eq!(usable_tab_switcher_url(None, None), None);
        assert_eq!(
            tab_switcher_avatar_candidate(Some(""), Some("b")),
            Some("b")
        );
        assert_eq!(tab_switcher_avatar_candidate(None, None), None);
        assert_eq!(
            tab_switcher_preview_url(Some("data:x"), Some("thumb")),
            Some("data:x")
        );
        assert_eq!(
            tab_switcher_preview_url(Some(""), Some("thumb")),
            Some("thumb")
        );
        assert_eq!(tab_switcher_preview_url(None, None), None);
    }

    #[test]
    fn preview_loading_gates() {
        assert!(should_load_tab_switcher_previews(true, true, true));
        assert!(!should_load_tab_switcher_previews(false, true, true));
        assert!(!should_load_tab_switcher_previews(true, false, true));
        assert!(tab_switcher_preview_response_current(2, 2, true));
        assert!(!tab_switcher_preview_response_current(1, 2, true));
        assert!(!tab_switcher_preview_response_current(2, 2, false));
    }

    #[test]
    fn wheel_and_commit() {
        assert_eq!(
            tab_switcher_wheel_scroll(30.0, 10.0, 500.0, 200.0),
            TabSwitcherWheelScroll::Vertical(30.0)
        );
        assert_eq!(
            tab_switcher_wheel_scroll(0.0, -12.0, 200.0, 200.0),
            TabSwitcherWheelScroll::Horizontal(-12.0)
        );
        assert_eq!(
            tab_switcher_wheel_scroll(0.0, 0.0, 500.0, 200.0),
            TabSwitcherWheelScroll::None
        );
        assert_eq!(tab_switcher_commit_target(Some("b"), Some("a")), Some("b"));
        assert_eq!(tab_switcher_commit_target(Some("a"), Some("a")), None);
        assert_eq!(tab_switcher_commit_target(None, Some("a")), None);
        assert_eq!(tab_switcher_fallback_icon(None), "display");
        assert_eq!(tab_switcher_fallback_icon(Some("play")), "play");
    }
}
