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
    fn misc() {
        assert_eq!(menu_padding(true), 15);
        assert!(should_set_played(Some("x"), true, Some("y")));
        assert!(!should_set_played(Some("x"), true, Some("x")));
        assert!(needs_blank_duration(true, false));
        assert_eq!(compact_level([false, false, false, false], 100.0, 100.0), 2);
    }
}
