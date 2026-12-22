//! Pure logic of `src/renderer/components/SideNavMoreOptions/SideNavMoreOptions.vue`:
//! the mobile "More" bottom sheet with overflow and pinned items.
//! Geometry lives in the existing `side_nav_more_options_style`.
//!
//! Caller boundary: Vue rendering, Teleport/bottom sheet, router,
//! store prompt registration, body scroll lock, focus management,
//! pointer hold/drag composables, i18n and icons stay with the
//! caller. No JS unit test covers this component, so tests follow
//! the source rules. Quirks: overflow items match their route
//! exactly while pinned items also match subroutes, a pinned item
//! without a path renders disabled, and Tab focus wraps through
//! links and grips only.

pub const MOBILE_LAYOUT_MAX_PX: f64 = 680.0;
pub const PINNED_THUMBNAIL_PX: u32 = 32;
pub const MORE_ICON: (&str, &str) = ("fas", "ellipsis");
pub const GRIP_ICON: (&str, &str) = ("fas", "grip");
pub const MORE_LABEL_KEY: &str = "More";
pub const MORE_SHORT_LABEL_KEY: &str = "Mobile Navigation.more";
pub const REORDER_HINT_KEY: &str = "User Playlists.Reorder Hint";
pub const GRIP_KEYSHORTCUTS: &str = "ArrowUp ArrowDown";

/// One overflow navigation item (`items` prop).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavItem {
    pub id: String,
    pub label: String,
}

/// One pinned playlist/channel (`pinnedItems` prop).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedItem {
    pub id: String,
    pub key: String,
    pub group: String,
    pub label: String,
    pub path: Option<String>,
    pub has_thumbnail: bool,
    pub playlist: bool,
    pub blur: bool,
}

/// Pinned groups reorder separately: playlists first, then
/// channels, empty groups dropped, source order kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedGroup {
    pub id: &'static str,
    pub items: Vec<PinnedItem>,
}
pub fn pinned_groups(items: &[PinnedItem]) -> Vec<PinnedGroup> {
    ["playlist", "channel"]
        .into_iter()
        .map(|id| PinnedGroup {
            id,
            items: items
                .iter()
                .filter(|item| item.group == id)
                .cloned()
                .collect(),
        })
        .filter(|group| !group.items.is_empty())
        .collect()
}

/// The More entry is active when the current route is one of the
/// overflow items (exact `/${id}`) or under a pinned item's path.
pub fn overflow_route_active(route_path: &str, items: &[NavItem], pinned: &[PinnedItem]) -> bool {
    items
        .iter()
        .any(|item| route_path == format!("/{}", item.id))
        || pinned.iter().any(|item| match &item.path {
            Some(path) => route_path == path || route_path.starts_with(&format!("{path}/")),
            None => false,
        })
}

/// Route target of an overflow item: `/${id}`.
pub fn item_route(item: &NavItem) -> String {
    format!("/{}", item.id)
}

/// Holding Subscriptions refreshes it; other items do nothing.
pub fn hold_refreshes(item_id: &str) -> bool {
    item_id == "subscriptions"
}

/// A divider separates overflow items from pinned ones only when
/// both are present.
pub fn divider_shown(item_count: usize, pinned_count: usize) -> bool {
    item_count > 0 && pinned_count > 0
}

/// A pinned item without a path is a disabled span, not a link;
/// its grip shows only when its group can reorder (>1 item).
pub fn pinned_disabled(item: &PinnedItem) -> bool {
    item.path.is_none()
}
pub fn grip_shown(group_len: usize) -> bool {
    group_len > 1
}

/// Accessible ids: label `${promptId}-${key}`, grip adds `-grip`;
/// the grip is labelled by the pin label plus its own hint.
pub fn pinned_label_id(prompt_id: &str, key: &str) -> String {
    format!("{prompt_id}-{key}")
}
pub fn pinned_grip_id(prompt_id: &str, key: &str) -> String {
    format!("{prompt_id}-{key}-grip")
}
pub fn pinned_grip_labelled_by(prompt_id: &str, key: &str) -> String {
    format!(
        "{} {}",
        pinned_label_id(prompt_id, key),
        pinned_grip_id(prompt_id, key)
    )
}

/// Keyboard reorder: plain ArrowUp/ArrowDown only (any modifier
/// bails), swapping with the neighbour; `None` when the key is
/// not a move or the item is already at that edge. Returns the
/// group's full new order for the `move-pinned` emit.
pub fn keyboard_move_order(
    group_ids: &[String],
    id: &str,
    key: &str,
    alt: bool,
    ctrl: bool,
    meta: bool,
    shift: bool,
) -> Option<Vec<String>> {
    let offset: isize = match key {
        "ArrowUp" => -1,
        "ArrowDown" => 1,
        _ => return None,
    };
    if alt || ctrl || meta || shift {
        return None;
    }
    let index = group_ids.iter().position(|item| item == id)? as isize;
    let target = index + offset;
    if target < 0 || target >= group_ids.len() as isize {
        return None;
    }
    let mut order = group_ids.to_vec();
    let moved = order.remove(index as usize);
    order.insert(target as usize, moved);
    Some(order)
}

/// Drag commit: the group is looked up at commit time, since
/// another window can unpin the item while it settles; `None`
/// drops the emit.
pub fn drag_commit_group<'a>(groups: &'a [PinnedGroup], id: &str) -> Option<&'a str> {
    groups
        .iter()
        .find(|group| group.items.iter().any(|item| item.id == id))
        .map(|group| group.id)
}

/// Tab trap inside the sheet: focus cycles through links and
/// grips; Shift+Tab from the first (or from outside) wraps to
/// the last, plain Tab from outside lands on the first.
pub fn next_focus_index(current: Option<usize>, count: usize, shift: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let index = current.map(|i| i as isize).unwrap_or(-1);
    let next = if shift {
        if index <= 0 {
            count as isize - 1
        } else {
            index - 1
        }
    } else {
        (index + 1) % count as isize
    };
    Some(next as usize)
}

/// Menu open state transitions the caller applies: toggling the
/// entry, leaving the mobile layout, navigation and item clicks
/// all close it; closing cancels a pending subscriptions hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEvent {
    Toggle,
    LeftMobileLayout,
    Navigated,
    ItemClicked,
    HoldFired,
}
pub fn menu_open_after(open: bool, event: MenuEvent) -> bool {
    match event {
        MenuEvent::Toggle => !open,
        _ => false,
    }
}
pub fn hold_cancelled_on_close() -> bool {
    true
}

/// Scroll lock/prompt registration happens once per opening;
/// release only after the sheet closed while still locked.
pub fn should_lock(open: bool, locked: bool) -> bool {
    open && !locked
}
pub fn should_release(open: bool, locked: bool) -> bool {
    !open && locked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pinned(id: &str, group: &str, path: Option<&str>) -> PinnedItem {
        PinnedItem {
            id: id.into(),
            key: format!("k-{id}"),
            group: group.into(),
            label: id.into(),
            path: path.map(Into::into),
            has_thumbnail: false,
            playlist: group == "playlist",
            blur: false,
        }
    }

    #[test]
    fn groups_split_playlist_then_channel() {
        let items = vec![
            pinned("c1", "channel", Some("/channel/c1")),
            pinned("p1", "playlist", Some("/playlist/p1")),
            pinned("c2", "channel", None),
            pinned("x", "other", Some("/x")),
        ];
        let groups = pinned_groups(&items);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].id, "playlist");
        assert_eq!(groups[1].items.len(), 2);
        assert!(pinned_groups(&[]).is_empty());
    }

    #[test]
    fn overflow_active_exact_vs_pinned_prefix() {
        let items = vec![NavItem {
            id: "history".into(),
            label: "History".into(),
        }];
        let pins = vec![
            pinned("c1", "channel", Some("/channel/c1")),
            pinned("c2", "channel", None),
        ];
        assert!(overflow_route_active("/history", &items, &pins));
        assert!(!overflow_route_active("/history/extra", &items, &pins));
        assert!(overflow_route_active("/channel/c1/videos", &items, &pins));
        assert!(!overflow_route_active("/channel/c12", &items, &pins));
        assert_eq!(item_route(&items[0]), "/history");
    }

    #[test]
    fn hold_divider_grip_and_disabled() {
        assert!(hold_refreshes("subscriptions"));
        assert!(!hold_refreshes("history"));
        assert!(divider_shown(1, 1));
        assert!(!divider_shown(0, 1));
        assert!(!divider_shown(1, 0));
        assert!(grip_shown(2));
        assert!(!grip_shown(1));
        assert!(pinned_disabled(&pinned("c", "channel", None)));
        assert!(!pinned_disabled(&pinned("c", "channel", Some("/c"))));
    }

    #[test]
    fn grip_ids() {
        assert_eq!(pinned_label_id("v1", "k"), "v1-k");
        assert_eq!(pinned_grip_id("v1", "k"), "v1-k-grip");
        assert_eq!(pinned_grip_labelled_by("v1", "k"), "v1-k v1-k-grip");
    }

    #[test]
    fn keyboard_move_rules() {
        let ids: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        assert_eq!(
            keyboard_move_order(&ids, "b", "ArrowUp", false, false, false, false),
            Some(vec!["b".into(), "a".into(), "c".into()])
        );
        assert_eq!(
            keyboard_move_order(&ids, "b", "ArrowDown", false, false, false, false),
            Some(vec!["a".into(), "c".into(), "b".into()])
        );
        assert_eq!(
            keyboard_move_order(&ids, "a", "ArrowUp", false, false, false, false),
            None
        );
        assert_eq!(
            keyboard_move_order(&ids, "c", "ArrowDown", false, false, false, false),
            None
        );
        assert_eq!(
            keyboard_move_order(&ids, "b", "ArrowUp", false, false, false, true),
            None
        );
        assert_eq!(
            keyboard_move_order(&ids, "b", "Enter", false, false, false, false),
            None
        );
        assert_eq!(
            keyboard_move_order(&ids, "z", "ArrowUp", false, false, false, false),
            None
        );
    }

    #[test]
    fn drag_commit_and_focus_trap() {
        let groups = pinned_groups(&[pinned("p1", "playlist", Some("/p"))]);
        assert_eq!(drag_commit_group(&groups, "p1"), Some("playlist"));
        assert_eq!(drag_commit_group(&groups, "gone"), None);
        assert_eq!(next_focus_index(Some(0), 3, false), Some(1));
        assert_eq!(next_focus_index(Some(2), 3, false), Some(0));
        assert_eq!(next_focus_index(Some(0), 3, true), Some(2));
        assert_eq!(next_focus_index(None, 3, false), Some(0));
        assert_eq!(next_focus_index(None, 3, true), Some(2));
        assert_eq!(next_focus_index(Some(0), 0, false), None);
    }

    #[test]
    fn menu_state_and_locking() {
        assert!(menu_open_after(false, MenuEvent::Toggle));
        assert!(!menu_open_after(true, MenuEvent::Toggle));
        assert!(!menu_open_after(true, MenuEvent::LeftMobileLayout));
        assert!(!menu_open_after(true, MenuEvent::Navigated));
        assert!(hold_cancelled_on_close());
        assert!(should_lock(true, false));
        assert!(!should_lock(true, true));
        assert!(should_release(false, true));
        assert!(!should_release(true, true));
    }
}
