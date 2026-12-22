//! Port of `src/main/tabs/tabIpc.js`.
//!
//! Caller boundary: Electron IPC registration, `TabManager`, window
//! handling, confirmations, and executing scripts in the renderer stay
//! with the caller, which passes payload facts (types, known tab ids,
//! load states) in. This module holds the payload validation, filtering,
//! and normalization rules every handler applies before acting.

pub const ORGANIZER_ACTIONS: &[&str] = &["close", "load", "unload"];
pub const CONTEXT_MENU_SURFACES: &[&str] = &[
    "tab",
    "tabBar",
    "tabGroup",
    "content",
    "subscriptionFeedTab",
];
pub const SUBSCRIPTION_FEED_TABS: &[&str] = &[
    "videos",
    "shorts",
    "live",
    "posts",
    "all",
    "feeds",
    "platforms",
];
/// Preview refresh delays are clamped to this range.
pub const MAX_PREVIEW_REFRESH_DELAY_MS: f64 = 5000.0;

/// A sync session is usable with a non-empty id and at least one tab, each
/// tab carrying a URL string. The caller reports the payload's shape.
pub fn is_valid_sync_session(
    session_id: Option<&str>,
    tab_urls_are_strings: Option<&[bool]>,
) -> bool {
    session_id.is_some_and(|id| !id.is_empty())
        && tab_urls_are_strings
            .is_some_and(|tabs| !tabs.is_empty() && tabs.iter().all(|is_string| *is_string))
}

/// Assigns sync sessions to live windows: each window takes the session
/// with its own id first, then the requesting window takes the first
/// remaining session if it has none. Returns `(manager index, session
/// index)` pairs in manager order, with the requester's extra assignment
/// last, matching the original's map insertion order.
pub fn assign_sync_sessions(
    manager_session_ids: &[&str],
    session_ids: &[&str],
    requesting_manager: usize,
) -> Vec<(usize, usize)> {
    let mut remaining: Vec<usize> = (0..session_ids.len()).collect();
    let mut assignments = Vec::new();
    for (manager, session_id) in manager_session_ids.iter().enumerate() {
        if let Some(position) = remaining
            .iter()
            .position(|&session| session_ids[session] == *session_id)
        {
            assignments.push((manager, remaining.remove(position)));
        }
    }
    if !assignments
        .iter()
        .any(|(manager, _)| *manager == requesting_manager)
        && !remaining.is_empty()
    {
        assignments.push((requesting_manager, remaining[0]));
    }
    assignments
}

/// The opener a new tab inherits from: the named opener, else the
/// presented tab, else the active tab.
pub fn resolved_opener_tab_id<'a>(
    opener_tab_id: Option<&'a str>,
    presented_tab_id: Option<&'a str>,
    active_tab_id: Option<&'a str>,
) -> Option<&'a str> {
    opener_tab_id.or(presented_tab_id).or(active_tab_id)
}

/// Known string tab ids, deduplicated in first-seen order. `None` entries
/// stand for non-string payload items.
pub fn known_tab_ids(tab_ids: &[Option<&str>], known: &[&str]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for tab_id in tab_ids.iter().flatten() {
        if known.contains(tab_id) && !ids.iter().any(|id| id == tab_id) {
            ids.push(tab_id.to_string());
        }
    }
    ids
}

/// String tab ids without the known check, for handlers that filter later.
pub fn string_tab_ids(tab_ids: &[Option<&str>]) -> Vec<String> {
    tab_ids
        .iter()
        .flatten()
        .map(|tab_id| tab_id.to_string())
        .collect()
}

/// `TABS_IS_ACTIVE`: a named tab compares to the active one; without a
/// name it asks whether any tab is active.
pub fn is_active_tab(tab_id: Option<&str>, active_tab_id: Option<&str>) -> bool {
    match tab_id {
        Some(tab_id) => active_tab_id == Some(tab_id),
        None => active_tab_id.is_some(),
    }
}

/// Closing nothing reports whether the window still has tabs.
pub fn close_multiple_empty_result(tab_count: usize) -> bool {
    tab_count > 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrganizerAction {
    Close,
    Load,
    Unload,
}

pub fn organizer_action(action: &str) -> Option<OrganizerAction> {
    match action {
        "close" => Some(OrganizerAction::Close),
        "load" => Some(OrganizerAction::Load),
        "unload" => Some(OrganizerAction::Unload),
        _ => None,
    }
}

/// Tabs an organizer action can act on: load takes unloaded tabs, unload
/// takes tabs neither unloaded nor unloading, close takes all of them.
pub fn actionable_tab_ids(
    action: OrganizerAction,
    tabs: &[(&str, Option<&str>)], // (tab id, load state)
) -> Vec<String> {
    tabs.iter()
        .filter(|(_, load_state)| match action {
            OrganizerAction::Load => *load_state == Some("unloaded"),
            OrganizerAction::Unload => {
                *load_state != Some("unloaded") && *load_state != Some("unloading")
            }
            OrganizerAction::Close => true,
        })
        .map(|(tab_id, _)| tab_id.to_string())
        .collect()
}

/// A reorder payload is accepted when every tab id is a string, the
/// request id is a string or null, and every group change is a string or
/// null. The caller reports the payload's shape.
pub fn reorder_payload_valid(
    tab_ids_are_strings: Option<&[bool]>,
    request_id_is_string_or_null: bool,
    group_values_are_string_or_null: Option<&[bool]>,
) -> bool {
    tab_ids_are_strings.is_some_and(|ids| ids.iter().all(|is_string| *is_string))
        && request_id_is_string_or_null
        && group_values_are_string_or_null.is_none_or(|values| values.iter().all(|valid| *valid))
}

/// Setting a group needs a tab list and a string-or-null group id.
pub fn set_group_payload_valid(tab_ids_is_array: bool, group_id_is_string_or_null: bool) -> bool {
    tab_ids_is_array && group_id_is_string_or_null
}

/// Moving tabs needs an integer target window id.
pub fn move_to_window_payload_valid(tab_ids_is_array: bool, target_window_id: f64) -> bool {
    tab_ids_is_array && target_window_id.fract() == 0.0 && target_window_id.is_finite()
}

/// Preview refresh delay: finite values clamp to 0..=5000, anything else
/// leaves the default (`None`).
pub fn preview_refresh_delay(delay_ms: Option<f64>) -> Option<f64> {
    delay_ms
        .filter(|delay| delay.is_finite())
        .map(|delay| delay.clamp(0.0, MAX_PREVIEW_REFRESH_DELAY_MS))
}

/// Boolean payload flags only count when exactly `true`; the caller passes
/// whether the payload value was the boolean `true`.
pub fn strict_true(is_exactly_true: bool) -> bool {
    is_exactly_true
}

/// The context-menu surface: a known surface wins, then the tab-bar flag,
/// then plain content.
pub fn context_menu_surface(surface: Option<&str>, is_tab_bar: bool) -> &'static str {
    match surface {
        Some(surface) if CONTEXT_MENU_SURFACES.contains(&surface) => CONTEXT_MENU_SURFACES
            .iter()
            .find(|known| **known == surface)
            .copied()
            .unwrap_or("content"),
        _ if is_tab_bar => "tabBar",
        _ => "content",
    }
}

/// The selected ids for a context menu: known ids, or just the menu tab
/// when the selection does not include it.
pub fn context_menu_selected_ids(
    selected: &[Option<&str>],
    known: &[&str],
    context_menu_tab_id: Option<&str>,
) -> Vec<String> {
    let ids = known_tab_ids(selected, known);
    match context_menu_tab_id {
        Some(tab_id) if !ids.iter().any(|id| id == tab_id) => vec![tab_id.to_string()],
        _ => ids,
    }
}

/// The group id sticks only on the tab-group surface with a known group.
pub fn context_menu_group_id<'a>(
    surface: &str,
    group_id: Option<&'a str>,
    known_groups: &[&str],
) -> Option<&'a str> {
    if surface == "tabGroup" {
        group_id.filter(|group_id| known_groups.contains(group_id))
    } else {
        None
    }
}

/// The subscription feed tab sticks only on its surface with a known tab.
pub fn context_menu_feed_tab(surface: &str, feed_tab: Option<&str>) -> Option<&'static str> {
    if surface != "subscriptionFeedTab" {
        return None;
    }
    feed_tab.and_then(|feed_tab| {
        SUBSCRIPTION_FEED_TABS
            .iter()
            .find(|known| **known == feed_tab)
            .copied()
    })
}

/// New-feed and has-new-content flags need a feed tab to attach to.
pub fn context_menu_feed_flag(feed_tab: Option<&str>, flag_is_exactly_true: bool) -> bool {
    feed_tab.is_some() && flag_is_exactly_true
}

/// A route update needs a tab id, a route path, and a string-or-null URL.
pub fn route_update_valid(
    tab_id_is_string: bool,
    route_path_is_string: bool,
    url_is_string_or_null: bool,
) -> bool {
    tab_id_is_string && route_path_is_string && url_is_string_or_null
}

/// Mount, mount-failed, and presented payloads need a tab id and an
/// integer revision.
pub fn revision_payload_valid(tab_id_is_string: bool, revision: f64) -> bool {
    tab_id_is_string && revision.is_finite() && revision.fract() == 0.0
}

/// Skip-silence broadcasts only when the value actually changes.
pub fn skip_silence_changes(current: bool, enabled_is_exactly_true: bool) -> bool {
    current != enabled_is_exactly_true
}

/// A picture-in-picture request is refused for unknown, closing, or
/// unloading tabs, and a non-boolean enabled flag.
pub fn pip_request_allowed(
    tab_known: bool,
    enabled_is_boolean: bool,
    deferred_close: bool,
    deferred_unload: bool,
) -> bool {
    tab_known && enabled_is_boolean && !deferred_close && !deferred_unload
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipAction {
    /// Already in the requested state; toggling would reopen the window.
    AlreadyInState,
    ExitExistingThenToggle,
    Toggle,
}

pub fn pip_action(
    target_is_picture_in_picture: bool,
    enabled: bool,
    any_picture_in_picture: bool,
) -> PipAction {
    if target_is_picture_in_picture == enabled {
        PipAction::AlreadyInState
    } else if enabled && any_picture_in_picture {
        PipAction::ExitExistingThenToggle
    } else {
        PipAction::Toggle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_sessions_must_be_well_formed() {
        assert!(is_valid_sync_session(Some("s1"), Some(&[true, true])));
        assert!(!is_valid_sync_session(Some(""), Some(&[true])));
        assert!(!is_valid_sync_session(None, Some(&[true])));
        assert!(!is_valid_sync_session(Some("s1"), Some(&[])));
        assert!(!is_valid_sync_session(Some("s1"), Some(&[true, false])));
        assert!(!is_valid_sync_session(Some("s1"), None));
    }

    #[test]
    fn sync_assignment_matches_windows_first() {
        // Window 1 owns s2; the requester (0) takes the first remaining.
        assert_eq!(
            assign_sync_sessions(&["mine", "s2"], &["s1", "s2"], 0),
            [(1, 1), (0, 0)]
        );
        // Requester already matched: no extra assignment.
        assert_eq!(assign_sync_sessions(&["s1"], &["s1", "s2"], 0), [(0, 0)]);
        assert!(assign_sync_sessions(&["x"], &[], 0).is_empty());
    }

    #[test]
    fn tab_id_filtering_dedupes_and_drops_unknown() {
        assert_eq!(
            known_tab_ids(
                &[Some("a"), None, Some("b"), Some("a"), Some("gone")],
                &["a", "b"]
            ),
            ["a", "b"]
        );
        assert_eq!(
            string_tab_ids(&[Some("a"), None, Some("gone")]),
            ["a", "gone"]
        );
        assert_eq!(
            resolved_opener_tab_id(None, Some("presented"), Some("active")),
            Some("presented")
        );
        assert_eq!(
            resolved_opener_tab_id(Some("opener"), None, None),
            Some("opener")
        );
        assert!(is_active_tab(Some("a"), Some("a")));
        assert!(!is_active_tab(Some("b"), Some("a")));
        assert!(is_active_tab(None, Some("a")));
        assert!(!is_active_tab(None, None));
        assert!(close_multiple_empty_result(2));
        assert!(!close_multiple_empty_result(0));
    }

    #[test]
    fn organizer_actions_filter_by_load_state() {
        let tabs = [
            ("a", Some("unloaded")),
            ("b", Some("loaded")),
            ("c", Some("unloading")),
            ("d", None),
        ];
        assert_eq!(actionable_tab_ids(OrganizerAction::Load, &tabs), ["a"]);
        assert_eq!(
            actionable_tab_ids(OrganizerAction::Unload, &tabs),
            ["b", "d"]
        );
        assert_eq!(
            actionable_tab_ids(OrganizerAction::Close, &tabs),
            ["a", "b", "c", "d"]
        );
        assert_eq!(organizer_action("load"), Some(OrganizerAction::Load));
        assert_eq!(organizer_action("pin"), None);
    }

    #[test]
    fn payload_validation() {
        assert!(reorder_payload_valid(
            Some(&[true, true]),
            true,
            Some(&[true])
        ));
        assert!(reorder_payload_valid(Some(&[]), true, None));
        assert!(!reorder_payload_valid(Some(&[true, false]), true, None));
        assert!(!reorder_payload_valid(None, true, None));
        assert!(!reorder_payload_valid(Some(&[true]), false, None));
        assert!(set_group_payload_valid(true, true));
        assert!(!set_group_payload_valid(true, false));
        assert!(move_to_window_payload_valid(true, 3.0));
        assert!(!move_to_window_payload_valid(true, 3.5));
        assert_eq!(preview_refresh_delay(Some(-10.0)), Some(0.0));
        assert_eq!(preview_refresh_delay(Some(99999.0)), Some(5000.0));
        assert_eq!(preview_refresh_delay(Some(250.0)), Some(250.0));
        assert_eq!(preview_refresh_delay(Some(f64::NAN)), None);
        assert_eq!(preview_refresh_delay(None), None);
        assert!(route_update_valid(true, true, true));
        assert!(!route_update_valid(true, false, true));
        assert!(revision_payload_valid(true, 4.0));
        assert!(!revision_payload_valid(true, 4.5));
        assert!(strict_true(true));
        assert!(!strict_true(false));
    }

    #[test]
    fn context_menu_normalization() {
        assert_eq!(context_menu_surface(Some("tabGroup"), false), "tabGroup");
        assert_eq!(context_menu_surface(Some("bogus"), true), "tabBar");
        assert_eq!(context_menu_surface(None, false), "content");
        assert_eq!(
            context_menu_selected_ids(&[Some("a"), Some("b")], &["a", "b", "c"], Some("c")),
            ["c"]
        );
        assert_eq!(
            context_menu_selected_ids(&[Some("a"), Some("c")], &["a", "c"], Some("c")),
            ["a", "c"]
        );
        assert_eq!(
            context_menu_group_id("tabGroup", Some("g1"), &["g1"]),
            Some("g1")
        );
        assert_eq!(context_menu_group_id("tab", Some("g1"), &["g1"]), None);
        assert_eq!(
            context_menu_group_id("tabGroup", Some("gone"), &["g1"]),
            None
        );
        assert_eq!(
            context_menu_feed_tab("subscriptionFeedTab", Some("live")),
            Some("live")
        );
        assert_eq!(context_menu_feed_tab("tab", Some("live")), None);
        assert_eq!(
            context_menu_feed_tab("subscriptionFeedTab", Some("bogus")),
            None
        );
        assert!(context_menu_feed_flag(Some("live"), true));
        assert!(!context_menu_feed_flag(None, true));
    }

    #[test]
    fn pip_and_skip_silence_rules() {
        assert!(pip_request_allowed(true, true, false, false));
        assert!(!pip_request_allowed(true, true, true, false));
        assert!(!pip_request_allowed(false, true, false, false));
        assert_eq!(pip_action(true, true, true), PipAction::AlreadyInState);
        assert_eq!(pip_action(false, false, false), PipAction::AlreadyInState);
        assert_eq!(
            pip_action(false, true, true),
            PipAction::ExitExistingThenToggle
        );
        assert_eq!(pip_action(false, true, false), PipAction::Toggle);
        assert_eq!(pip_action(true, false, true), PipAction::Toggle);
        assert!(skip_silence_changes(false, true));
        assert!(!skip_silence_changes(true, true));
    }
}
