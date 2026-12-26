//! Port of `src/renderer/store/modules/tabs.js`.
//!
//! Caller boundary: Vue reactivity, the Vuex store, platform tab calls,
//! route cloning/normalizing, page icons, and the imported defaults
//! (`DEFAULT_VIDEO_ZOOM`, `DEFAULT_VOLUME_BOOST`, `sanitizeVideoRotation`,
//! `reconcilePendingTabOrder`) stay with the caller, which passes their
//! values and boolean results in. This module holds the history limits,
//! getter rules, selection/reorder/history shaping, and snapshot pruning.

pub const MAX_LOGICAL_HISTORY_ENTRIES: usize = 100;
pub const NAV_HISTORY_DISPLAY_LIMIT: usize = 15;
pub const HALF_NAV_HISTORY_DISPLAY_LIMIT: usize = NAV_HISTORY_DISPLAY_LIMIT / 2;

/// `setWatchTimestamp`: only a finite, positive position is kept for a
/// named tab; anything else clears it. Returns the value to store.
pub fn watch_timestamp(tab_id: &str, value: Option<f64>) -> Option<f64> {
    if tab_id.is_empty() {
        return None;
    }
    value.filter(|value| value.is_finite() && *value > 0.0)
}

/// The TV layout has no tab bar; on Capacitor mobile tabs can be off.
pub fn tabs_enabled(tv_layout: bool, is_capacitor: bool, enable_mobile_tabs: Option<bool>) -> bool {
    !tv_layout && (!is_capacitor || enable_mobile_tabs != Some(false))
}

/// Desktop opens new tabs behind the current one unless told to switch.
pub fn open_new_tabs_in_background(is_electron: bool, switch_to_new_tabs: bool) -> bool {
    is_electron && !switch_to_new_tabs
}

pub fn incognito_tabs_enabled(is_native: bool, tabs_enabled: bool) -> bool {
    is_native && tabs_enabled
}

/// A per-video boolean (mirror) applies only to the video it was set for.
pub fn mirror_video(entry: Option<(&str, bool)>, video_id: &str) -> bool {
    entry.is_some_and(|(id, value)| id == video_id && value)
}

/// A per-video rotation applies only to its video; others start at 0.
pub fn video_rotation(entry: Option<(&str, f64)>, video_id: &str) -> f64 {
    match entry {
        Some((id, value)) if id == video_id => value,
        _ => 0.0,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryOption {
    pub index: usize,
    pub value: i64,
    pub active: bool,
}

/// `getTabHistoryState`'s window: up to 15 entries, newest first, centered
/// on the current entry where the history allows. The caller adds labels
/// and icons for each index.
pub fn history_options(history_length: usize, history_index: usize) -> Vec<HistoryOption> {
    if history_length == 0 {
        return Vec::new();
    }
    let end = if history_index < HALF_NAV_HISTORY_DISPLAY_LIMIT {
        (history_length - 1).min(NAV_HISTORY_DISPLAY_LIMIT - 1)
    } else if history_length.saturating_sub(history_index) < HALF_NAV_HISTORY_DISPLAY_LIMIT + 1 {
        history_length - 1
    } else {
        history_index + HALF_NAV_HISTORY_DISPLAY_LIMIT
    };
    let start = (end + 1).saturating_sub(NAV_HISTORY_DISPLAY_LIMIT);
    (start..=end)
        .rev()
        .map(|index| HistoryOption {
            index,
            // i128 keeps the exact difference when both indexes pass
            // i64::MAX; a far-off history_index saturates instead of
            // overflowing the i64 subtraction.
            value: (index as i128 - history_index as i128).clamp(i64::MIN as i128, i64::MAX as i128)
                as i64,
            active: index == history_index,
        })
        .collect()
}

pub fn can_go_back(history_index: usize) -> bool {
    history_index > 0
}

pub fn can_go_forward(history_index: usize, history_length: usize) -> bool {
    history_length > 0 && history_index < history_length - 1
}

/// Container order after a state snapshot: survivors keep their place,
/// new tabs append in incoming order.
pub fn reconcile_container_ids(previous: &[&str], incoming: &[&str]) -> Vec<String> {
    let mut ids: Vec<String> = previous
        .iter()
        .filter(|id| incoming.contains(id))
        .map(|id| id.to_string())
        .collect();
    for id in incoming {
        if !ids.iter().any(|kept| kept == id) {
            ids.push(id.to_string());
        }
    }
    ids
}

/// Selection keeps only tabs that still exist.
pub fn prune_selected<'a>(selected: &[&'a str], incoming: &[&str]) -> Vec<&'a str> {
    selected
        .iter()
        .copied()
        .filter(|id| incoming.contains(id))
        .collect()
}

/// `setSelectedTabIds`: existing tabs only, duplicates removed, order kept.
pub fn sanitize_selected<'a>(tab_ids: &[&'a str], existing: &[&str]) -> Vec<&'a str> {
    let mut selected = Vec::new();
    for id in tab_ids {
        if existing.contains(id) && !selected.contains(id) {
            selected.push(*id);
        }
    }
    selected
}

/// An optimistic reorder must name every tab exactly once.
pub fn is_valid_reorder(tab_ids: &[&str], existing: &[&str]) -> bool {
    tab_ids.len() == existing.len()
        && tab_ids.iter().all(|id| existing.contains(id))
        && sanitize_selected(tab_ids, existing).len() == tab_ids.len()
}

/// Per-tab maps drop closed tabs; the web build's `web` entry survives.
pub fn prune_tab_map_keys<'a>(keys: &[&'a str], incoming: &[&str]) -> Vec<&'a str> {
    keys.iter()
        .copied()
        .filter(|id| *id == "web" || incoming.contains(id))
        .collect()
}

/// `setTabNavigation`: history keeps the newest entries, index clamped.
pub fn clamped_history_index(history_index: i64, kept_length: usize) -> usize {
    if kept_length == 0 {
        return 0;
    }
    // Cap the bound at i64::MAX: casting a kept_length past it to i64
    // wraps negative and clamp would panic on min > max.
    history_index.clamp(0, (kept_length - 1).min(i64::MAX as usize) as i64) as usize
}

pub fn kept_history_start(history_length: usize) -> usize {
    history_length.saturating_sub(MAX_LOGICAL_HISTORY_ENTRIES)
}

/// `setTabContentTitle`: a known title is not replaced by the route
/// placeholder while the page mounts. Returns the entry title to keep.
pub fn resolved_history_title<'a>(
    title: &'a str,
    full_path: &'a str,
    entry_title: &'a str,
) -> &'a str {
    let resolved = if title.is_empty() { full_path } else { title };
    if resolved != full_path || entry_title == full_path {
        resolved
    } else {
        entry_title
    }
}

pub fn normalize_scroll(left: Option<f64>, top: Option<f64>) -> (f64, f64) {
    (
        left.filter(|value| value.is_finite()).unwrap_or(0.0),
        top.filter(|value| value.is_finite()).unwrap_or(0.0),
    )
}

/// A history entry's title: its own string, else its route, else `/`.
pub fn history_entry_title<'a>(title: Option<&'a str>, full_path: Option<&'a str>) -> &'a str {
    title
        .or(full_path)
        .filter(|title| !title.is_empty())
        .unwrap_or("/")
}

/// Repeated query keys collect into a list, as `searchParamsToQuery`.
pub fn search_params_to_query(pairs: &[(&str, &str)]) -> Vec<(String, Vec<String>)> {
    let mut query: Vec<(String, Vec<String>)> = Vec::new();
    for (key, value) in pairs {
        match query.iter_mut().find(|(name, _)| name == key) {
            Some((_, values)) => values.push(value.to_string()),
            None => query.push((key.to_string(), vec![value.to_string()])),
        }
    }
    query
}

/// The hash route inside a tab URL, with bare query keys (`?a&b=1`)
/// dropped like Vue Router drops them. `None` for an unparsable URL,
/// whose route is `/`.
pub fn hash_route(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme.is_empty() || rest.is_empty() {
        return None;
    }
    let hash = rest.split_once('#').map(|(_, hash)| hash).unwrap_or("");
    let route = if hash.is_empty() { "/" } else { hash };
    let (path, query_and_hash) = match route.split_once('?') {
        Some((path, rest)) => (path, Some(rest)),
        None => (route, None),
    };
    let path = if path.is_empty() { "/" } else { path };
    match query_and_hash {
        None => Some(path.to_string()),
        Some(rest) => {
            let (query, fragment) = match rest.split_once('#') {
                Some((query, fragment)) => (query, Some(fragment)),
                None => (rest, None),
            };
            let kept: Vec<&str> = query.split('&').filter(|part| part.contains('=')).collect();
            let mut result = path.to_string();
            if !kept.is_empty() {
                result.push('?');
                result.push_str(&kept.join("&"));
            }
            if let Some(fragment) = fragment {
                result.push('#');
                result.push_str(fragment);
            }
            Some(result)
        }
    }
}

/// `createTab`: without a route or URL, a new tab opens the landing page.
pub fn create_tab_route(has_route_or_url: bool, landing_page: &str) -> Option<String> {
    (!has_route_or_url).then(|| format!("/{landing_page}"))
}

/// Next/previous tab index, wrapping; `None` with at most one tab or
/// when the active tab is unknown for previous (the source wraps from
/// index -1 to the last tab, which `previous_tab_index` reproduces).
pub fn next_tab_index(tab_count: usize, current: Option<usize>) -> Option<usize> {
    if tab_count <= 1 {
        return None;
    }
    // i128: casting an index or count past i64::MAX to i64 wraps, and
    // the +/- 1 could then overflow.
    Some(
        (current.map(|index| index as i128).unwrap_or(-1) + 1).rem_euclid(tab_count as i128)
            as usize,
    )
}

pub fn previous_tab_index(tab_count: usize, current: Option<usize>) -> Option<usize> {
    if tab_count <= 1 {
        return None;
    }
    Some(
        (current.map(|index| index as i128).unwrap_or(-1) - 1).rem_euclid(tab_count as i128)
            as usize,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watch_timestamps_keep_only_positive_positions() {
        assert_eq!(watch_timestamp("t1", Some(12.5)), Some(12.5));
        assert_eq!(watch_timestamp("t1", Some(0.0)), None);
        assert_eq!(watch_timestamp("t1", Some(f64::NAN)), None);
        assert_eq!(watch_timestamp("", Some(12.5)), None);
        assert_eq!(watch_timestamp("t1", None), None);
    }

    #[test]
    fn getter_rules_follow_platform_and_video() {
        assert!(tabs_enabled(false, false, Some(false)));
        assert!(!tabs_enabled(true, false, None));
        assert!(!tabs_enabled(false, true, Some(false)));
        assert!(tabs_enabled(false, true, None));
        assert!(open_new_tabs_in_background(true, false));
        assert!(!open_new_tabs_in_background(false, false));
        assert!(incognito_tabs_enabled(true, true));
        assert!(mirror_video(Some(("v1", true)), "v1"));
        assert!(!mirror_video(Some(("v1", true)), "v2"));
        assert_eq!(video_rotation(Some(("v1", 90.0)), "v1"), 90.0);
        assert_eq!(video_rotation(Some(("v1", 90.0)), "v2"), 0.0);
    }

    #[test]
    fn history_window_centers_and_clamps() {
        let options = history_options(40, 20);
        assert_eq!(options.len(), NAV_HISTORY_DISPLAY_LIMIT);
        assert_eq!(options[0].index, 27);
        assert_eq!(options[0].value, 7);
        assert!(options
            .iter()
            .any(|option| option.active && option.index == 20));
        assert_eq!(history_options(40, 2)[0].index, 14);
        assert_eq!(history_options(40, 39)[0].index, 39);
        assert!(history_options(0, 0).is_empty());
        // An index at/past the end (JS: negative remainder) shows the
        // last window with no active entry, without underflowing.
        let options = history_options(40, 40);
        assert_eq!(options.len(), NAV_HISTORY_DISPLAY_LIMIT);
        assert_eq!(options[0].index, 39);
        assert_eq!(options[0].value, -1);
        assert!(options.iter().all(|option| !option.active));
        let options = history_options(5, 10);
        assert_eq!(options.len(), 5);
        assert_eq!(options[0].index, 4);
        assert_eq!(options[0].value, -6);
        assert!(options.iter().all(|option| !option.active));
        assert!(can_go_back(1) && !can_go_back(0));
        assert!(can_go_forward(0, 2) && !can_go_forward(1, 2));
        assert_eq!(clamped_history_index(99, 3), 2);
        assert_eq!(clamped_history_index(-1, 3), 0);
        assert_eq!(kept_history_start(150), 50);
    }

    // On 32-bit targets usize cannot pass i64::MAX, so there is no
    // extreme case to exercise.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn extreme_indexes_saturate_instead_of_overflowing() {
        // history_index just past i64::MAX: exact negative value, no panic.
        let options = history_options(5, i64::MAX as usize + 1);
        assert_eq!(options[0].index, 4);
        assert_eq!(options[0].value, i64::MIN + 4);
        // Far past the end the value saturates at i64::MIN.
        let options = history_options(5, usize::MAX);
        assert!(options.iter().all(|option| option.value == i64::MIN));
        // Both indexes past i64::MAX but close: exact small difference.
        let options = history_options(usize::MAX, usize::MAX - 1);
        assert_eq!(options[0].index, usize::MAX - 1);
        assert_eq!(options[0].value, 0);
        assert!(options[0].active);
        assert_eq!(options.last().map(|option| option.value), Some(-14));
        // kept_length past i64::MAX must not wrap the clamp bound.
        assert_eq!(clamped_history_index(5, i64::MAX as usize + 1), 5);
        assert_eq!(
            clamped_history_index(i64::MAX, usize::MAX),
            i64::MAX as usize
        );
        // Tab wrap with indexes/counts past i64::MAX.
        assert_eq!(next_tab_index(3, Some(usize::MAX)), Some(1));
        assert_eq!(previous_tab_index(3, Some(usize::MAX)), Some(2));
        assert_eq!(
            next_tab_index(usize::MAX, Some(i64::MAX as usize)),
            Some(i64::MAX as usize + 1)
        );
        assert_eq!(
            previous_tab_index(usize::MAX, Some(0)),
            Some(usize::MAX - 1)
        );
    }

    #[test]
    fn selection_and_reorder_are_sanitized() {
        assert_eq!(
            reconcile_container_ids(&["b", "gone", "a"], &["a", "b", "c"]),
            ["b", "a", "c"]
        );
        assert_eq!(prune_selected(&["a", "gone"], &["a"]), ["a"]);
        assert_eq!(
            sanitize_selected(&["a", "a", "x", "b"], &["a", "b"]),
            ["a", "b"]
        );
        assert!(is_valid_reorder(&["b", "a"], &["a", "b"]));
        assert!(!is_valid_reorder(&["a", "a"], &["a", "b"]));
        assert!(!is_valid_reorder(&["a"], &["a", "b"]));
        assert_eq!(
            prune_tab_map_keys(&["web", "gone", "a"], &["a"]),
            ["web", "a"]
        );
    }

    #[test]
    fn titles_scroll_and_routes_are_normalized() {
        assert_eq!(resolved_history_title("Video", "/watch", "/watch"), "Video");
        assert_eq!(resolved_history_title("", "/watch", "Video"), "Video");
        assert_eq!(resolved_history_title("", "/watch", "/watch"), "/watch");
        assert_eq!(normalize_scroll(Some(1.5), Some(f64::INFINITY)), (1.5, 0.0));
        assert_eq!(history_entry_title(None, Some("/watch")), "/watch");
        assert_eq!(history_entry_title(None, None), "/");
        assert_eq!(
            search_params_to_query(&[("a", "1"), ("b", "2"), ("a", "3")]),
            [
                ("a".to_string(), vec!["1".to_string(), "3".to_string()]),
                ("b".to_string(), vec!["2".to_string()])
            ]
        );
        assert_eq!(
            hash_route("https://example.com/app#/watch?a&b=1"),
            Some("/watch?b=1".to_string())
        );
        assert_eq!(hash_route("https://example.com/"), Some("/".to_string()));
        assert_eq!(hash_route("not a url"), None);
        assert_eq!(create_tab_route(false, "home"), Some("/home".to_string()));
        assert_eq!(create_tab_route(true, "home"), None);
        assert_eq!(next_tab_index(3, Some(2)), Some(0));
        assert_eq!(previous_tab_index(3, Some(0)), Some(2));
        assert_eq!(next_tab_index(1, Some(0)), None);
    }
}
