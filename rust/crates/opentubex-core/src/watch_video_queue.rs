//! Pure rules from `src/renderer/components/WatchVideoQueue/WatchVideoQueue.vue`.
//! Caller owns Vue/store commits, DOM drag, menus, focus and announcements.
pub const INITIALLY_VISIBLE_ROWS: usize = 10;
pub const TOUCH_MENU_PADDING_PX: u32 = 15;
pub const MENU_PADDING_PX: u32 = 6;
pub fn menu_padding(touch_layout: bool) -> u32 {
    if touch_layout {
        TOUCH_MENU_PADDING_PX
    } else {
        MENU_PADDING_PX
    }
}
/// Which menu a queue row opens (upstream 252c67eadd). A YouTube
/// video's single edge button opens the card's own menu
/// (`openOptionsMenu`) with the queue actions first; media from
/// other sites has no video menu, so its menu is the queue actions
/// alone. Right-click and long-press open the same menu either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueMenuKind {
    /// The video's full menu, led by the queue actions.
    FullVideoMenu,
    /// Only the queue actions.
    QueueActionsOnly,
}
/// The one menu button decision for a queue row. The card's own
/// menu button never shows on a queue row, so the edge button is
/// the only one; with its setting off, right-click and long-press
/// still open the same menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueueMenuDecision {
    pub show_edge_menu_button: bool,
    pub menu: QueueMenuKind,
    /// Lead the menu with the queue actions, then a separator.
    pub row_actions_first: bool,
}
/// Decide the menu button and menu for a queue row.
/// `show_queue_menu_buttons` is the store's
/// `getShowQueueMenuButtons` verdict.
pub fn queue_menu_decision(
    is_youtube_video: bool,
    show_queue_menu_buttons: bool,
) -> QueueMenuDecision {
    QueueMenuDecision {
        show_edge_menu_button: show_queue_menu_buttons,
        menu: if is_youtube_video {
            QueueMenuKind::FullVideoMenu
        } else {
            QueueMenuKind::QueueActionsOnly
        },
        row_actions_first: is_youtube_video,
    }
}
/// Queue ids keep identity when order is unchanged (drag must not cancel).
pub fn ids_unchanged(previous: &[String], next: &[String]) -> bool {
    previous == next
}
/// Index a keyboard move targets, or None at either end / unknown item.
pub fn move_target(index: Option<usize>, offset: i32, total: usize) -> Option<usize> {
    let i = index? as i64 + offset as i64;
    if i < 0 || i as usize >= total {
        None
    } else {
        Some(i as usize)
    }
}
pub fn move_up_enabled(index: usize) -> bool {
    index > 0
}
pub fn move_down_enabled(index: usize, total: usize) -> bool {
    index + 1 < total
}
/// Playing a queued video sets the played id only when it opens the Watch
/// page and is not the video already shown.
pub fn should_set_played(video_id: Option<&str>, opens_watch: bool, current: Option<&str>) -> bool {
    matches!(video_id, Some(id) if opens_watch && Some(id) != current)
}
/// Downloads (routed, no duration) must not render as live.
pub fn needs_blank_duration(has_route: bool, length_seconds_known: bool) -> bool {
    has_route && !length_seconds_known
}
pub fn show_save_queue(hide_playlists: bool, playlist_video_count: usize) -> bool {
    !hide_playlists && playlist_video_count > 0
}
/// Drag reorder: the moved id is the one whose removal makes both orders
/// equal; returns (moved id, its position in new order, moved after target).
pub fn drag_move<'a>(current: &[&'a str], order: &[&'a str]) -> Option<(&'a str, usize, bool)> {
    let index = order.iter().zip(current).position(|(a, b)| a != b)?;
    let without = |ids: &[&'a str], id: &str| {
        ids.iter()
            .filter(|x| **x != id)
            .copied()
            .collect::<Vec<_>>()
    };
    let unchanged = |id: &str| without(order, id) == without(current, id);
    let id = if unchanged(order[index]) {
        order[index]
    } else {
        current[index]
    };
    let position = order.iter().position(|x| *x == id)?;
    let after = position > current.iter().position(|x| *x == id)?;
    Some((id, position, after))
}
/// Fullscreen header compaction levels 0..=3; level 3 falls back to 2 when
/// hiding the count freed no width.
pub fn compact_level(fits_at: [bool; 4], width_at_2: f64, width_at_3: f64) -> u8 {
    for (level, fits) in fits_at.iter().enumerate() {
        if *fits {
            return level as u8;
        }
    }
    if width_at_3 - width_at_2 < 0.001 {
        2
    } else {
        3
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moves() {
        assert_eq!(move_target(Some(0), -1, 3), None);
        assert_eq!(move_target(Some(0), 1, 3), Some(1));
        assert_eq!(move_target(None, 1, 3), None);
        assert!(!move_up_enabled(0));
        assert!(move_down_enabled(1, 3));
    }
    #[test]
    fn drag() {
        assert_eq!(
            drag_move(&["a", "b", "c"], &["b", "c", "a"]),
            Some(("a", 2, true))
        );
        assert_eq!(drag_move(&["a", "b"], &["a", "b"]), None);
    }
    #[test]
    fn queue_menu_full_for_youtube_actions_only_for_other_media() {
        let youtube = queue_menu_decision(true, true);
        assert!(youtube.show_edge_menu_button);
        assert_eq!(youtube.menu, QueueMenuKind::FullVideoMenu);
        assert!(youtube.row_actions_first);

        let other = queue_menu_decision(false, true);
        assert!(other.show_edge_menu_button);
        assert_eq!(other.menu, QueueMenuKind::QueueActionsOnly);
        assert!(!other.row_actions_first);
    }
    #[test]
    fn queue_button_setting_off_keeps_the_same_context_menu() {
        // No edge button, but right-click and long-press still open
        // the full menu for YouTube and the queue actions otherwise.
        let youtube = queue_menu_decision(true, false);
        assert!(!youtube.show_edge_menu_button);
        assert_eq!(youtube.menu, QueueMenuKind::FullVideoMenu);
        assert!(youtube.row_actions_first);

        let other = queue_menu_decision(false, false);
        assert!(!other.show_edge_menu_button);
        assert_eq!(other.menu, QueueMenuKind::QueueActionsOnly);
    }
    #[test]
    fn misc() {
        assert_eq!(menu_padding(true), 15);
        assert!(should_set_played(Some("x"), true, Some("y")));
        assert!(!should_set_played(Some("x"), true, Some("x")));
        assert!(needs_blank_duration(true, false));
        assert_eq!(compact_level([false, false, false, false], 100.0, 100.0), 2);
    }
}
