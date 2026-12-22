//! The reorder announcement and picker key handling of
//! `NavigationCustomizer.vue`
//! (`src/renderer/components/NavigationCustomizer/NavigationCustomizer.vue`)
//! that `navigation_customizer` left with the caller: the
//! `announceItemMoved` message parameters, when `moveItem` announces
//! at all, the scroll-clamp guard, and the picker's template keys.
//!
//! Caller boundary: Vue rendering, i18n translation of the message
//! key, the store write, the reorder itself
//! (`moveItemByVisibleOffset`, ported in `ordered_items`), and the
//! actual focus and scroll calls stay with the caller.

/// The i18n key of the reorder status message.
pub const SECTION_MOVED_KEY: &str = "Home Page.Section moved";

/// The parameters `announceItemMoved` hands the translation: the
/// section's label (its id when the catalog has no such item), the
/// 1-based position, and the total number of navigation items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovedAnnouncement {
    pub key: &'static str,
    pub section: String,
    pub position: i64,
    pub total: usize,
}

pub fn announce_item_moved(
    item_id: &str,
    label: Option<&str>,
    position: i64,
    total: usize,
) -> MovedAnnouncement {
    MovedAnnouncement {
        key: SECTION_MOVED_KEY,
        section: label.unwrap_or(item_id).to_string(),
        position: position + 1,
        total,
    }
}

/// `moveItem`'s announcement: the target is the item's visible index
/// plus the offset (`indexOf` is -1 for an item that is not visible),
/// and nothing is announced when the reorder returned the list
/// unchanged, as when moving past either end. The total counts all
/// navigation items, not only the visible ones.
pub fn move_announcement(
    visible_ids: &[String],
    item_id: &str,
    label: Option<&str>,
    offset: i64,
    reordered_changed: bool,
    total: usize,
) -> Option<MovedAnnouncement> {
    if !reordered_changed {
        return None;
    }
    let visible_index = visible_ids
        .iter()
        .position(|id| id == item_id)
        .map_or(-1, |index| index as i64);
    Some(announce_item_moved(
        item_id,
        label,
        visible_index + offset,
        total,
    ))
}

/// `clampItemPickerScroll` only clamps once both the list and its
/// content element exist.
pub fn should_clamp_picker_scroll(list_present: bool, content_present: bool) -> bool {
    list_present && content_present
}

/// What a key press in the open picker does, from the template:
/// Escape closes it restoring focus, the arrows move focus by one
/// option (wrapping is `navigation_customizer::adjacent_option`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerKeyAction {
    CloseAndRestoreFocus,
    FocusAdjacent(i64),
}

pub fn picker_key_action(key: &str) -> Option<PickerKeyAction> {
    match key {
        "Escape" => Some(PickerKeyAction::CloseAndRestoreFocus),
        "ArrowDown" => Some(PickerKeyAction::FocusAdjacent(1)),
        "ArrowUp" => Some(PickerKeyAction::FocusAdjacent(-1)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn the_announcement_names_the_section_and_counts_from_one() {
        assert_eq!(
            announce_item_moved("home", Some("Home"), 0, 3),
            MovedAnnouncement {
                key: "Home Page.Section moved",
                section: "Home".into(),
                position: 1,
                total: 3,
            }
        );
    }

    #[test]
    fn an_item_missing_from_the_catalog_announces_its_id() {
        let announcement = announce_item_moved("notes", None, 2, 4);
        assert_eq!(announcement.section, "notes");
        assert_eq!(announcement.position, 3);
    }

    #[test]
    fn an_unchanged_reorder_announces_nothing() {
        let visible = ids(&["home", "subscriptions"]);
        assert_eq!(
            move_announcement(&visible, "home", Some("Home"), -1, false, 2),
            None
        );
    }

    #[test]
    fn the_target_is_the_visible_index_plus_the_offset() {
        let visible = ids(&["home", "subscriptions", "history"]);
        let announcement =
            move_announcement(&visible, "subscriptions", Some("Subscriptions"), 1, true, 5)
                .unwrap();
        // Visible index 1 + 1, announced 1-based; the total counts
        // the hidden navigation items too.
        assert_eq!(announcement.position, 3);
        assert_eq!(announcement.total, 5);
    }

    #[test]
    fn an_invisible_item_starts_from_minus_one() {
        // `indexOf` misses, so moving it down announces position 1
        // (target 0) and moving it up announces position -1, exactly
        // as the source computes them.
        let visible = ids(&["home"]);
        let down = move_announcement(&visible, "notes", None, 1, true, 1).unwrap();
        assert_eq!(down.position, 1);
        let up = move_announcement(&visible, "notes", None, -1, true, 1).unwrap();
        assert_eq!(up.position, -1);
    }

    #[test]
    fn the_scroll_clamp_needs_both_elements() {
        assert!(should_clamp_picker_scroll(true, true));
        assert!(!should_clamp_picker_scroll(true, false));
        assert!(!should_clamp_picker_scroll(false, true));
        assert!(!should_clamp_picker_scroll(false, false));
    }

    #[test]
    fn picker_keys_close_or_step() {
        assert_eq!(
            picker_key_action("Escape"),
            Some(PickerKeyAction::CloseAndRestoreFocus)
        );
        assert_eq!(
            picker_key_action("ArrowDown"),
            Some(PickerKeyAction::FocusAdjacent(1))
        );
        assert_eq!(
            picker_key_action("ArrowUp"),
            Some(PickerKeyAction::FocusAdjacent(-1))
        );
        assert_eq!(picker_key_action("Enter"), None);
        assert_eq!(picker_key_action(""), None);
    }
}
