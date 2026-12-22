//! Port of the pure strip, selection, drag-geometry, and scroll logic of
//! `src/renderer/components/TabBar/TabBar.vue`.
//!
//! Caller boundary: the caller owns Vue, the store, DOM measurement and
//! events, avatar caching, drag sessions, timers, and i18n. It supplies tab
//! and group snapshots plus measured geometry, and applies the strip items,
//! selections, transforms, and scroll targets computed here. Helpers the
//! component imports (tab reorder units, edge auto-scroll, tab colors)
//! stay with the caller.

pub const OPEN_TAB_ORGANIZER_EVENT: &str = "opentubex:open-tab-organizer";
pub const DRAG_THRESHOLD_PX: f64 = 5.0;
pub const SETTLE_DURATION_MS: u64 = 180;
pub const REORDER_STATE_UPDATE_TIMEOUT_MS: u64 = 300;
pub const MIN_VERTICAL_TAB_BAR_WIDTH: f64 = 150.0;
pub const MAX_VERTICAL_TAB_BAR_WIDTH: f64 = 400.0;
pub const DEFAULT_VERTICAL_TAB_BAR_WIDTH: f64 = 220.0;
pub const GROUP_ITEM_PREFIX: &str = "group:";
pub const GROUP_COLOR_FALLBACK: &str = "var(--secondary-text-color)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabSnapshot<'a> {
    pub id: &'a str,
    pub group_id: Option<&'a str>,
    pub is_pinned: bool,
    pub is_active: bool,
    pub is_unloaded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupSnapshot<'a> {
    pub id: &'a str,
    pub is_collapsed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StripItemKind {
    Tab,
    Group,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StripItem<'a> {
    pub id: String,
    pub kind: StripItemKind,
    pub tab_id: Option<&'a str>,
    pub group_id: Option<&'a str>,
    /// A collapsed group header retains all its tab ids so reordering
    /// nearby tabs can still produce a complete tab order; an expanded
    /// header carries none and its tabs follow as their own items.
    pub tab_ids: Vec<&'a str>,
    pub is_pinned: bool,
    /// Group headers only: collapsed and one of its tabs is active.
    pub is_active: bool,
    /// Group headers only: every tab of the group is unloaded.
    pub is_unloaded: bool,
    /// The group header this tab item belongs to, when grouped.
    pub group_item_id: Option<String>,
}

/// Put a header before each group's tabs, which main keeps together. Tabs
/// whose group is unknown are plain tab items.
pub fn build_strip_items<'a>(
    tabs: &[TabSnapshot<'a>],
    groups: &[GroupSnapshot<'a>],
) -> Vec<StripItem<'a>> {
    let group_of = |tab: &TabSnapshot<'a>| {
        tab.group_id
            .and_then(|id| groups.iter().find(|group| group.id == id))
    };
    let mut items = Vec::new();
    for tab in tabs {
        let Some(group) = group_of(tab) else {
            items.push(StripItem {
                id: tab.id.to_string(),
                kind: StripItemKind::Tab,
                tab_id: Some(tab.id),
                group_id: None,
                tab_ids: vec![tab.id],
                is_pinned: tab.is_pinned,
                is_active: false,
                is_unloaded: false,
                group_item_id: None,
            });
            continue;
        };
        let group_tabs: Vec<&TabSnapshot<'a>> = tabs
            .iter()
            .filter(|candidate| candidate.group_id == Some(group.id))
            .collect();
        let group_item_id = format!("{GROUP_ITEM_PREFIX}{}", group.id);
        if group_tabs.first().is_some_and(|first| first.id == tab.id) {
            items.push(StripItem {
                id: group_item_id.clone(),
                kind: StripItemKind::Group,
                tab_id: None,
                group_id: Some(group.id),
                tab_ids: if group.is_collapsed {
                    group_tabs.iter().map(|group_tab| group_tab.id).collect()
                } else {
                    Vec::new()
                },
                is_pinned: tab.is_pinned,
                is_active: group.is_collapsed
                    && group_tabs.iter().any(|group_tab| group_tab.is_active),
                is_unloaded: group_tabs.iter().all(|group_tab| group_tab.is_unloaded),
                group_item_id: None,
            });
        }
        if !group.is_collapsed {
            items.push(StripItem {
                id: tab.id.to_string(),
                kind: StripItemKind::Tab,
                tab_id: Some(tab.id),
                group_id: Some(group.id),
                tab_ids: vec![tab.id],
                is_pinned: tab.is_pinned,
                is_active: false,
                is_unloaded: false,
                group_item_id: Some(group_item_id),
            });
        }
    }
    items
}

pub fn group_header_label_key(is_collapsed: bool) -> &'static str {
    if is_collapsed {
        "Tab Organizer.Expand Group Label"
    } else {
        "Tab Organizer.Collapse Group Label"
    }
}

/// The group color the caller resolved, or the secondary-text fallback.
pub fn group_header_color(accent_color: Option<&str>) -> &str {
    accent_color
        .filter(|color| !color.is_empty())
        .unwrap_or(GROUP_COLOR_FALLBACK)
}

/// The group a tab shows it belongs to: a drop preview entry wins over the
/// tab's own group, including a preview of no group.
pub fn shown_group_id<'a>(
    preview: Option<Option<&'a str>>,
    tab_group_id: Option<&'a str>,
) -> Option<&'a str> {
    preview.unwrap_or(tab_group_id)
}

/// Groups that expanded or collapsed since the previous strip update.
/// Each slice holds `(group_id, is_collapsed)` for the strip's headers.
pub fn toggled_group_ids<'a>(
    previous: &[(&'a str, bool)],
    current: &[(&'a str, bool)],
) -> Vec<&'a str> {
    current
        .iter()
        .filter(|(id, collapsed)| {
            previous
                .iter()
                .any(|(prev_id, prev_collapsed)| prev_id == id && prev_collapsed != collapsed)
        })
        .map(|(id, _)| *id)
        .collect()
}

/// Tabs that arrive with the first state update appear without animating.
pub fn animate_strip_enter(previous_item_count: usize) -> bool {
    previous_item_count > 0
}

/// An unloaded channel or watch tab without an avatar gets one automatic
/// avatar attempt per route.
pub fn needs_automatic_avatar(
    is_unloaded: bool,
    has_avatar: bool,
    route_path: Option<&str>,
    attempted_route: Option<&str>,
) -> bool {
    if !is_unloaded || has_avatar {
        return false;
    }
    let Some(path) = route_path else {
        return false;
    };
    (path.starts_with("/channel/") || path.starts_with("/watch/")) && attempted_route != Some(path)
}

/// Media pages share one path, so only the same media may take the avatar:
/// the cache key is the full path there, the path elsewhere.
pub fn avatar_route_key<'a>(route_path: &'a str, route_full_path: &'a str) -> &'a str {
    if route_path == "/external-media" {
        route_full_path
    } else {
        route_path
    }
}

/// Each remote avatar is tried once per tab route.
pub fn avatar_attempt_key(route_key: &str, avatar_url: &str) -> String {
    format!("{route_key}\n{avatar_url}")
}

pub fn is_remote_avatar_url(avatar_url: Option<&str>) -> bool {
    avatar_url.is_some_and(|url| url.starts_with("http"))
}

/// Only the horizontal bar sizes tabs by their content, so the fixed width
/// is applied there; vertical tabs fill the column and take a set height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TabSizeStyle {
    VerticalHeightPx(f64),
    FixedWidth,
}

pub fn tab_size_style(vertical: bool, vertical_tab_height: f64) -> TabSizeStyle {
    if vertical {
        TabSizeStyle::VerticalHeightPx(vertical_tab_height)
    } else {
        TabSizeStyle::FixedWidth
    }
}

fn format_offset(offset: f64) -> String {
    if offset.fract() == 0.0 {
        format!("{}", offset as i64)
    } else {
        format!("{offset}")
    }
}

pub fn reorder_transform(offset: f64, vertical: bool) -> String {
    if offset == 0.0 {
        String::new()
    } else if vertical {
        format!("translate3d(0, {}px, 0)", format_offset(offset))
    } else {
        format!("translate3d({}px, 0, 0)", format_offset(offset))
    }
}

pub fn pointer_axis_position(vertical: bool, client_x: f64, client_y: f64) -> f64 {
    if vertical {
        client_y
    } else {
        client_x
    }
}

/// An offset toward the end of the strip, along the physical axis.
pub fn to_physical_offset(offset: f64, direction: Option<f64>) -> f64 {
    direction.unwrap_or(1.0) * offset
}

/// Where the viewport starts in the strip's drag positions.
pub fn drag_scroll_position(direction: f64, scroll: f64, container_size: f64) -> f64 {
    if direction == 1.0 {
        scroll
    } else {
        -(scroll + container_size)
    }
}

pub fn container_scroll_position(vertical: bool, scroll_left: f64, scroll_top: f64) -> f64 {
    if vertical {
        scroll_top
    } else {
        scroll_left
    }
}

/// The start and end of the span both rects cover in either text direction.
pub fn rect_span(first_start: f64, first_size: f64, last_start: f64, last_size: f64) -> (f64, f64) {
    (
        first_start.min(last_start),
        (first_start + first_size).max(last_start + last_size),
    )
}

/// Expand visible strip items back into the complete tab order. A group may
/// contain both pinned and unpinned tabs, so the visible order is kept
/// within each pin partition and the pinned boundary restored.
pub fn expand_strip_order<'a>(
    item_ids: &[&str],
    items: &[StripItem<'a>],
    tabs: &[TabSnapshot<'a>],
) -> Vec<&'a str> {
    let expanded: Vec<&'a str> = item_ids
        .iter()
        .flat_map(|item_id| {
            items
                .iter()
                .find(|item| item.id == *item_id)
                .map(|item| item.tab_ids.clone())
                .unwrap_or_default()
        })
        .collect();
    [true, false]
        .into_iter()
        .flat_map(|is_pinned| {
            expanded
                .iter()
                .copied()
                .filter(move |tab_id| {
                    tabs.iter()
                        .find(|tab| tab.id == *tab_id)
                        .is_some_and(|tab| tab.is_pinned)
                        == is_pinned
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

pub fn tab_order_matches(tab_ids: &[&str], expected: &[&str]) -> bool {
    tab_ids == expected
}

/// Vertical bar width from a resize pointer position, clamped and rounded.
pub fn resized_vertical_width(
    position: &str,
    rect_left: f64,
    rect_right: f64,
    client_x: f64,
) -> f64 {
    let width = if position == "right" {
        rect_right - client_x
    } else {
        client_x - rect_left
    };
    width
        .clamp(MIN_VERTICAL_TAB_BAR_WIDTH, MAX_VERTICAL_TAB_BAR_WIDTH)
        .round()
}

/// What activating a tab does, given the modifier keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivateOutcome<'a> {
    pub selection: Vec<&'a str>,
    pub anchor_id: Option<&'a str>,
    pub activate_id: Option<&'a str>,
}

pub fn activate_tab<'a>(
    tab_ids: &[&'a str],
    tab_id: &'a str,
    shift_key: bool,
    ctrl_or_meta_key: bool,
    selection_anchor_id: Option<&'a str>,
    active_tab_id: Option<&'a str>,
    selected_tab_ids: &[&'a str],
) -> ActivateOutcome<'a> {
    if shift_key {
        let anchor_id = selection_anchor_id.or(active_tab_id).unwrap_or(tab_id);
        let anchor_index = tab_ids.iter().position(|id| *id == anchor_id);
        let target_index = tab_ids.iter().position(|id| *id == tab_id);
        if let (Some(anchor), Some(target)) = (anchor_index, target_index) {
            let (start, end) = if anchor <= target {
                (anchor, target)
            } else {
                (target, anchor)
            };
            return ActivateOutcome {
                selection: tab_ids[start..=end].to_vec(),
                anchor_id: selection_anchor_id,
                activate_id: None,
            };
        }
    }
    if ctrl_or_meta_key {
        let mut selection: Vec<&'a str> = selected_tab_ids.to_vec();
        if selection.is_empty() {
            if let Some(active) = active_tab_id {
                selection.push(active);
            }
        }
        if let Some(index) = selection.iter().position(|id| *id == tab_id) {
            selection.remove(index);
        } else {
            selection.push(tab_id);
        }
        let anchor_id = if selection.len() == 1 {
            selection.first().copied()
        } else {
            Some(tab_id)
        };
        return ActivateOutcome {
            selection,
            anchor_id,
            activate_id: None,
        };
    }
    ActivateOutcome {
        selection: Vec::new(),
        anchor_id: Some(tab_id),
        activate_id: Some(tab_id),
    }
}

/// A press on one of several selected tabs waits for the click, so
/// dragging them keeps the selection.
pub fn press_waits_for_click(selected_tab_ids: &[&str], tab_id: &str) -> bool {
    selected_tab_ids.len() > 1 && selected_tab_ids.contains(&tab_id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiddleClickAction {
    None,
    CloseTab,
    UnloadTab,
}

pub fn middle_click_action(button: i64, ctrl_key: bool) -> MiddleClickAction {
    match (button, ctrl_key) {
        (1, true) => MiddleClickAction::UnloadTab,
        (1, false) => MiddleClickAction::CloseTab,
        _ => MiddleClickAction::None,
    }
}

/// Middle-clicking the empty tab-list area creates a tab.
pub fn empty_area_middle_click_creates_tab(button: i64, is_empty_area: bool) -> bool {
    button == 1 && is_empty_area
}

/// Preserve a multi-selection only when the context menu opens from one of
/// the selected tabs; otherwise the target starts a new single selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextMenuSelection<'a> {
    pub selected_tab_ids: Vec<&'a str>,
    pub clear_selection: bool,
    pub anchor_id: Option<&'a str>,
}

pub fn context_menu_selection<'a>(
    tab_ids: &[&'a str],
    selected_tab_ids: &[&'a str],
    tab_id: Option<&'a str>,
) -> ContextMenuSelection<'a> {
    let Some(tab_id) = tab_id else {
        return ContextMenuSelection {
            selected_tab_ids: Vec::new(),
            clear_selection: false,
            anchor_id: None,
        };
    };
    if selected_tab_ids.len() > 1 && selected_tab_ids.contains(&tab_id) {
        return ContextMenuSelection {
            selected_tab_ids: tab_ids
                .iter()
                .copied()
                .filter(|id| selected_tab_ids.contains(id))
                .collect(),
            clear_selection: false,
            anchor_id: None,
        };
    }
    ContextMenuSelection {
        selected_tab_ids: vec![tab_id],
        clear_selection: true,
        anchor_id: Some(tab_id),
    }
}

/// The context-menu surface, in priority order.
pub fn context_menu_surface(
    has_tab: bool,
    has_group: bool,
    is_tab_bar: bool,
    has_feed_tab: bool,
) -> &'static str {
    if has_tab {
        "tab"
    } else if has_group {
        "tabGroup"
    } else if is_tab_bar {
        "tabBar"
    } else if has_feed_tab {
        "subscriptionFeedTab"
    } else {
        "content"
    }
}

/// The feed tab a context-menu target names: an explicit subscription feed
/// tab wins, then a new-feed tab's own value, then the feeds and platforms
/// markers.
pub fn context_menu_feed_tab<'a>(
    subscription_feed_tab: Option<&'a str>,
    new_feed_tab: Option<&'a str>,
    has_rss_feeds_tab: bool,
    has_platforms_tab: bool,
) -> Option<&'a str> {
    subscription_feed_tab
        .or(new_feed_tab)
        .or(if has_rss_feeds_tab {
            Some("feeds")
        } else if has_platforms_tab {
            Some("platforms")
        } else {
            None
        })
}

/// Horizontal scroll range; RTL strips scroll into negative offsets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollRange {
    pub min: f64,
    pub max: f64,
    pub direction: f64,
}

pub fn horizontal_scroll_range(scroll_width: f64, client_width: f64, rtl: bool) -> ScrollRange {
    let maximum = (scroll_width - client_width).max(0.0);
    let direction = if rtl { -1.0 } else { 1.0 };
    ScrollRange {
        min: (direction * maximum).min(0.0),
        max: (direction * maximum).max(0.0),
        direction,
    }
}

/// The wheel delta along the strip: vertical wheel movement wins, flipped
/// in RTL; otherwise the horizontal delta.
pub fn wheel_delta(delta_x: f64, delta_y: f64, direction: f64) -> f64 {
    if delta_y != 0.0 {
        delta_y * direction
    } else {
        delta_x
    }
}

pub fn clamp_scroll_target(target: f64, range: ScrollRange) -> f64 {
    target.clamp(range.min, range.max)
}

/// One scroll-animation step: snap when close, else move a quarter of the
/// remaining distance. `None` means the target was reached.
pub fn scroll_animation_step(current: f64, target: f64) -> Option<f64> {
    let diff = target - current;
    if diff.abs() < 0.5 {
        None
    } else {
        Some(current + diff * 0.25)
    }
}

/// A broadcast scroll position applies only before this bar has reported
/// one of its own, and never in the vertical layout.
pub fn apply_broadcast_scroll(
    new_position: Option<f64>,
    vertical: bool,
    has_reported: bool,
) -> Option<f64> {
    if vertical || has_reported {
        None
    } else {
        new_position
    }
}

/// The strip item holding the active tab, if any.
pub fn active_strip_item_id(items: &[StripItem], tabs: &[TabSnapshot]) -> Option<String> {
    items
        .iter()
        .find(|item| match item.kind {
            StripItemKind::Tab => item
                .tab_id
                .is_some_and(|id| tabs.iter().any(|tab| tab.id == id && tab.is_active)),
            StripItemKind::Group => item.is_active,
        })
        .map(|item| item.id.clone())
}

/// Selection entries for tabs that no longer exist are dropped.
pub fn prune_selection<'a>(selected_tab_ids: &[&'a str], current_tab_ids: &[&str]) -> Vec<&'a str> {
    selected_tab_ids
        .iter()
        .copied()
        .filter(|id| current_tab_ids.contains(id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab<'a>(id: &'a str, group_id: Option<&'a str>) -> TabSnapshot<'a> {
        TabSnapshot {
            id,
            group_id,
            is_pinned: false,
            is_active: false,
            is_unloaded: false,
        }
    }

    #[test]
    fn strip_items_expand_and_collapse_groups() {
        let groups = [
            GroupSnapshot {
                id: "g1",
                is_collapsed: false,
            },
            GroupSnapshot {
                id: "g2",
                is_collapsed: true,
            },
        ];
        let mut active = tab("c", Some("g2"));
        active.is_active = true;
        active.is_unloaded = true;
        let mut unloaded = tab("d", Some("g2"));
        unloaded.is_unloaded = true;
        let tabs = [
            tab("a", None),
            tab("b", Some("g1")),
            active,
            unloaded,
            tab("e", Some("missing")),
        ];
        let items = build_strip_items(&tabs, &groups);
        let ids: Vec<&str> = items.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids, ["a", "group:g1", "b", "group:g2", "e"]);
        assert!(items[1].tab_ids.is_empty());
        assert_eq!(items[2].group_item_id.as_deref(), Some("group:g1"));
        assert_eq!(items[3].tab_ids, ["c", "d"]);
        assert!(items[3].is_active);
        assert!(items[3].is_unloaded);
        assert_eq!(
            active_strip_item_id(&items, &tabs).as_deref(),
            Some("group:g2")
        );
    }

    #[test]
    fn group_helpers() {
        assert_eq!(
            group_header_label_key(true),
            "Tab Organizer.Expand Group Label"
        );
        assert_eq!(group_header_color(Some("#f00")), "#f00");
        assert_eq!(group_header_color(Some("")), GROUP_COLOR_FALLBACK);
        assert_eq!(shown_group_id(Some(None), Some("g1")), None);
        assert_eq!(shown_group_id(None, Some("g1")), Some("g1"));
        assert_eq!(
            toggled_group_ids(
                &[("g1", false), ("g2", true)],
                &[("g1", true), ("g3", false)]
            ),
            ["g1"]
        );
        assert!(!animate_strip_enter(0));
        assert!(animate_strip_enter(2));
    }

    #[test]
    fn avatar_rules() {
        assert!(needs_automatic_avatar(
            true,
            false,
            Some("/watch/abc"),
            None
        ));
        assert!(!needs_automatic_avatar(
            true,
            false,
            Some("/watch/abc"),
            Some("/watch/abc")
        ));
        assert!(!needs_automatic_avatar(
            true,
            true,
            Some("/channel/x"),
            None
        ));
        assert!(!needs_automatic_avatar(true, false, Some("/home"), None));
        assert_eq!(
            avatar_route_key("/external-media", "/external-media?x=1"),
            "/external-media?x=1"
        );
        assert_eq!(
            avatar_route_key("/watch/abc", "/watch/abc?t=1"),
            "/watch/abc"
        );
        assert_eq!(
            avatar_attempt_key("/watch/abc", "https://i"),
            "/watch/abc\nhttps://i"
        );
        assert!(is_remote_avatar_url(Some("https://i")));
        assert!(!is_remote_avatar_url(None));
    }

    #[test]
    fn geometry_helpers() {
        assert_eq!(
            tab_size_style(true, 40.0),
            TabSizeStyle::VerticalHeightPx(40.0)
        );
        assert_eq!(tab_size_style(false, 40.0), TabSizeStyle::FixedWidth);
        assert_eq!(reorder_transform(0.0, false), "");
        assert_eq!(reorder_transform(12.0, false), "translate3d(12px, 0, 0)");
        assert_eq!(reorder_transform(-3.5, true), "translate3d(0, -3.5px, 0)");
        assert_eq!(pointer_axis_position(true, 1.0, 2.0), 2.0);
        assert_eq!(to_physical_offset(10.0, None), 10.0);
        assert_eq!(to_physical_offset(10.0, Some(-1.0)), -10.0);
        assert_eq!(drag_scroll_position(1.0, 30.0, 200.0), 30.0);
        assert_eq!(drag_scroll_position(-1.0, 30.0, 200.0), -230.0);
        assert_eq!(container_scroll_position(false, 5.0, 6.0), 5.0);
        assert_eq!(rect_span(10.0, 50.0, 0.0, 20.0), (0.0, 60.0));
        assert_eq!(resized_vertical_width("left", 0.0, 220.0, 1000.0), 400.0);
        assert_eq!(resized_vertical_width("right", 0.0, 220.0, 200.0), 150.0);
        assert_eq!(resized_vertical_width("left", 10.0, 230.0, 210.4), 200.0);
    }

    #[test]
    fn expand_order_restores_pin_boundary() {
        let groups = [GroupSnapshot {
            id: "g1",
            is_collapsed: true,
        }];
        let mut pinned = tab("b", Some("g1"));
        pinned.is_pinned = true;
        let tabs = [tab("a", None), pinned, tab("c", Some("g1"))];
        let items = build_strip_items(&tabs, &groups);
        assert_eq!(
            expand_strip_order(&["group:g1", "a"], &items, &tabs),
            ["b", "c", "a"]
        );
        assert!(tab_order_matches(&["a", "b"], &["a", "b"]));
        assert!(!tab_order_matches(&["a"], &["a", "b"]));
    }

    #[test]
    fn activation_and_selection() {
        let ids = ["a", "b", "c", "d"];
        let shift = activate_tab(&ids, "c", true, false, Some("a"), None, &[]);
        assert_eq!(shift.selection, ["a", "b", "c"]);
        assert_eq!(shift.activate_id, None);
        let ctrl = activate_tab(&ids, "b", false, true, None, Some("a"), &[]);
        assert_eq!(ctrl.selection, ["a", "b"]);
        assert_eq!(ctrl.anchor_id, Some("b"));
        let ctrl_off = activate_tab(&ids, "a", false, true, None, Some("a"), &["a", "b"]);
        assert_eq!(ctrl_off.selection, ["b"]);
        assert_eq!(ctrl_off.anchor_id, Some("b"));
        let plain = activate_tab(&ids, "d", false, false, Some("a"), Some("a"), &["a"]);
        assert_eq!(plain.activate_id, Some("d"));
        assert!(plain.selection.is_empty());
        assert!(press_waits_for_click(&["a", "b"], "a"));
        assert!(!press_waits_for_click(&["a"], "a"));
        assert_eq!(prune_selection(&["a", "x"], &ids), ["a"]);
    }

    #[test]
    fn clicks_and_context_menu() {
        assert_eq!(middle_click_action(1, false), MiddleClickAction::CloseTab);
        assert_eq!(middle_click_action(1, true), MiddleClickAction::UnloadTab);
        assert_eq!(middle_click_action(0, false), MiddleClickAction::None);
        assert!(empty_area_middle_click_creates_tab(1, true));
        let ids = ["a", "b", "c"];
        let kept = context_menu_selection(&ids, &["c", "a"], Some("a"));
        assert_eq!(kept.selected_tab_ids, ["a", "c"]);
        assert!(!kept.clear_selection);
        let single = context_menu_selection(&ids, &["a", "b"], Some("c"));
        assert_eq!(single.selected_tab_ids, ["c"]);
        assert!(single.clear_selection);
        assert!(context_menu_selection(&ids, &["a"], None)
            .selected_tab_ids
            .is_empty());
        assert_eq!(context_menu_surface(false, true, true, true), "tabGroup");
        assert_eq!(
            context_menu_surface(false, false, false, true),
            "subscriptionFeedTab"
        );
        assert_eq!(context_menu_surface(false, false, false, false), "content");
        assert_eq!(context_menu_feed_tab(None, None, true, true), Some("feeds"));
        assert_eq!(
            context_menu_feed_tab(Some("videos"), Some("shorts"), false, false),
            Some("videos")
        );
    }

    #[test]
    fn scrolling_rules() {
        let ltr = horizontal_scroll_range(500.0, 200.0, false);
        assert_eq!((ltr.min, ltr.max, ltr.direction), (0.0, 300.0, 1.0));
        let rtl = horizontal_scroll_range(500.0, 200.0, true);
        assert_eq!((rtl.min, rtl.max, rtl.direction), (-300.0, 0.0, -1.0));
        assert_eq!(wheel_delta(5.0, 10.0, -1.0), -10.0);
        assert_eq!(wheel_delta(5.0, 0.0, -1.0), 5.0);
        assert_eq!(clamp_scroll_target(400.0, ltr), 300.0);
        assert_eq!(scroll_animation_step(0.0, 100.0), Some(25.0));
        assert_eq!(scroll_animation_step(99.8, 100.0), None);
        assert_eq!(apply_broadcast_scroll(Some(40.0), false, false), Some(40.0));
        assert_eq!(apply_broadcast_scroll(Some(40.0), false, true), None);
        assert_eq!(apply_broadcast_scroll(Some(40.0), true, false), None);
    }
}
