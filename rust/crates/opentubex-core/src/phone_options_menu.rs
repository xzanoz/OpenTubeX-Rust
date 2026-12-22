//! Port of the pure decision logic in
//! `src/renderer/helpers/player/phoneOptionsMenu.js`: presenting
//! Shaka's overflow menu as a phone sheet over the video.
//!
//! Caller boundary: DOM creation, Shaka controls, matchMedia,
//! Mutation/Resize observers, focus, animations, overlay scrollbars,
//! and event listeners stay with the caller; this module only holds
//! the class/selector names, geometry, and open/close/back decisions
//! from the values the caller measured.

pub const DIALOG_CLASS: &str = "phonePlayerOptions shaka-no-propagation";
pub const CLOSE_CLASS: &str = "phonePlayerOptionsClose";
pub const DIALOG_LABEL_KEY: &str = "Video.More Options";
pub const CLOSE_LABEL_KEY: &str = "Close";
pub const BACK_BUTTON_SELECTOR: &str = ".shaka-back-to-overflow-button";
pub const HEADER_ACTION_SELECTOR: &str = ":scope > .ft-submenu-header-action";
pub const VISIBLE_SUBMENU_SELECTOR: &str = ".shaka-sub-menu:not(.shaka-hidden)";
pub const OVERFLOW_BUTTON_SELECTOR: &str = ".shaka-overflow-menu-button";
pub const OVERFLOW_MENU_SELECTOR: &str = ":scope > .shaka-overflow-menu";
pub const PLAYER_SELECTOR: &str = ".ftVideoPlayer";
pub const SCROLLBAR_CLASS: &str = "os-scrollbar";
pub const HIDDEN_CLASS: &str = "shaka-hidden";
pub const GRID_CLASS: &str = "ft-menu-grid";
pub const HEADER_ACTION_ATTRIBUTE: &str = "data-header-action";
pub const TOUCH_INPUT_ATTRIBUTE: &str = "data-touch-input";
pub const CLOSING_DATASET_KEY: &str = "ftMenuClosing";
pub const KEEP_FOCUS_DATASET_KEY: &str = "ftMenuKeepFocus";
pub const INSTANT_CLOSE_ATTRIBUTE: &str = "data-ft-menu-instant-close";
/// Gap kept between the header title and a header action, in pixels.
pub const HEADER_ACTION_GAP: f64 = 8.0;
/// Outside taps dismiss only below this pointer travel, in pixels.
pub const OUTSIDE_TAP_MAX_DISTANCE: f64 = 8.0;
/// Outside taps dismiss only below this page scroll, in pixels.
pub const OUTSIDE_TAP_MAX_SCROLL: f64 = 2.0;
/// Event types the dialog stops from propagating to the player.
pub const STOPPED_EVENT_TYPES: [&str; 6] = [
    "click",
    "dblclick",
    "pointerdown",
    "pointerup",
    "touchstart",
    "touchend",
];

/// A measured rectangle, as `getBoundingClientRect` reports it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub right: f64,
    pub height: f64,
}

/// Whether the header snapshot must be rebuilt: a different source
/// element, or the same element with changed markup.
pub fn header_needs_update(same_source: bool, snapshot_changed: bool) -> bool {
    !same_source || snapshot_changed
}

/// Whether a header action overlaps the title (with the gap on both
/// sides), so it cannot sit beside it in the header.
pub fn header_action_overlaps(title: Rect, action: Rect) -> bool {
    title.right + HEADER_ACTION_GAP > action.left && action.right + HEADER_ACTION_GAP > title.left
}

/// Free space shared evenly above a grid submenu's header action,
/// between it and the options, and below them. `None` when there are
/// no visible options or no room to spare (the menu then scrolls and
/// keeps the default spacing).
pub fn space_around_action(
    header_bottom: f64,
    menu_bottom: f64,
    action_height: f64,
    options: &[Rect],
) -> Option<f64> {
    if options.is_empty() {
        return None;
    }
    let options_top = options.iter().map(|o| o.top).fold(f64::INFINITY, f64::min);
    let options_bottom = options
        .iter()
        .map(|o| o.bottom)
        .fold(f64::NEG_INFINITY, f64::max);
    let space =
        (menu_bottom - header_bottom - action_height - (options_bottom - options_top)) / 3.0;
    (space > 0.0).then_some(space)
}

/// The `marginBlock` for a spaced header action: `(start, end)` in
/// pixels, the end reduced by the grid's row gap.
pub fn action_margins(header_bottom: f64, space: f64, action_top: f64, row_gap: f64) -> (f64, f64) {
    (header_bottom + space - action_top, space - row_gap)
}

/// Whether the sheet is open: phone layout and Shaka's menu shown.
pub fn is_open(phone_layout: bool, menu_hidden: bool) -> bool {
    phone_layout && !menu_hidden
}

/// What an update does with the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateAction {
    /// Append the menu to the dialog and show it.
    Show,
    /// Begin closing (possibly fading).
    StartClosing,
    /// Already in the right state; only refresh the view if open.
    None,
}

pub fn update_action(open: bool, dialog_open: bool, closing: bool) -> UpdateAction {
    if open && !dialog_open {
        UpdateAction::Show
    } else if !open && dialog_open && !closing {
        UpdateAction::StartClosing
    } else {
        UpdateAction::None
    }
}

/// Whether closing finishes at once instead of fading: not on the
/// phone layout, not showing the root menu, instant-close requested,
/// or no fade animation running.
pub fn closes_immediately(
    phone_layout: bool,
    showing_root_menu: bool,
    instant_close: bool,
    fade_count: usize,
) -> bool {
    !phone_layout || !showing_root_menu || instant_close || fade_count == 0
}

/// Whether a pending close is cancelled because the menu reopened.
pub fn cancels_closing(closing: bool, phone_layout: bool, menu_hidden: bool) -> bool {
    closing && phone_layout && !menu_hidden
}

/// Which element focus returns to when the sheet finishes closing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusReturn {
    OverflowButton,
    PreviousFocus,
    None,
}

pub fn focus_return(trigger_connected: bool, previous_connected: bool) -> FocusReturn {
    if trigger_connected {
        FocusReturn::OverflowButton
    } else if previous_connected {
        FocusReturn::PreviousFocus
    } else {
        FocusReturn::None
    }
}

/// Whether the previously focused item is kept when a rebuilt menu
/// reopens: the keep-focus marker is set, focus is inside the menu,
/// and it is an element.
pub fn keeps_focus(marker_set: bool, focus_inside_menu: bool, focus_is_element: bool) -> bool {
    marker_set && focus_inside_menu && focus_is_element
}

/// Scroll offset that brings a kept focused item back into the menu:
/// down past the bottom edge, or up past the top edge, else zero.
pub fn kept_focus_offset(item: Rect, menu: Rect) -> f64 {
    let below = (item.bottom - menu.bottom).max(0.0);
    if below != 0.0 {
        below
    } else {
        (item.top - menu.top).min(0.0)
    }
}

/// What Back (or Escape, or a dialog cancel) does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackAction {
    /// Click the open submenu's back button.
    ClickBackButton,
    /// No submenu open: dismiss the sheet.
    Dismiss,
}

pub fn back_action(has_open_back_button: bool) -> BackAction {
    if has_open_back_button {
        BackAction::ClickBackButton
    } else {
        BackAction::Dismiss
    }
}

/// A pointer press that started outside the open dialog.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutsidePointer {
    pub id: i64,
    pub x: f64,
    pub y: f64,
    pub scroll_y: f64,
}

/// The press to remember on pointerdown, if it landed outside.
pub fn outside_pointer_start(
    dialog_open: bool,
    target_inside_dialog: bool,
    id: i64,
    x: f64,
    y: f64,
    scroll_y: f64,
) -> Option<OutsidePointer> {
    (dialog_open && !target_inside_dialog).then_some(OutsidePointer { id, x, y, scroll_y })
}

/// Whether a pointerup completes an outside tap that dismisses: same
/// pointer, little travel, and the page barely scrolled.
pub fn outside_tap_dismisses(
    start: Option<OutsidePointer>,
    id: i64,
    x: f64,
    y: f64,
    scroll_y: f64,
) -> bool {
    start.is_some_and(|start| {
        start.id == id
            && (x - start.x).hypot(y - start.y) < OUTSIDE_TAP_MAX_DISTANCE
            && (scroll_y - start.scroll_y).abs() < OUTSIDE_TAP_MAX_SCROLL
    })
}

/// Whether a click dismisses: it landed on the dialog backdrop or on
/// the menu element itself, not on an entry.
pub fn click_dismisses(target_is_dialog: bool, target_is_menu: bool) -> bool {
    target_is_dialog || target_is_menu
}

/// Whether a mutation record schedules an update: anything outside
/// the overlay scrollbars, except class writes that changed nothing.
pub fn mutation_schedules(
    inside_scrollbar: bool,
    is_attribute_record: bool,
    class_changed: bool,
) -> bool {
    !inside_scrollbar && (!is_attribute_record || class_changed)
}

/// Whether a child counts as a visible option/end marker: rendered
/// and not an overlay scrollbar.
pub fn is_visible_child(has_client_rects: bool, is_scrollbar: bool) -> bool {
    has_client_rects && !is_scrollbar
}

/// On teardown, where the menu goes when the dialog still holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeardownMenu {
    /// A replacement overflow menu already sits in the parent.
    Remove,
    /// Put the menu back in its parent.
    ReturnToParent,
    /// The dialog does not hold the menu; leave it.
    Leave,
}

pub fn teardown_menu(dialog_holds_menu: bool, parent_has_overflow_menu: bool) -> TeardownMenu {
    if !dialog_holds_menu {
        TeardownMenu::Leave
    } else if parent_has_overflow_menu {
        TeardownMenu::Remove
    } else {
        TeardownMenu::ReturnToParent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(top: f64, bottom: f64, left: f64, right: f64) -> Rect {
        Rect {
            top,
            bottom,
            left,
            right,
            height: bottom - top,
        }
    }

    #[test]
    fn header_action_overlap_uses_the_gap() {
        let title = rect(0.0, 20.0, 0.0, 100.0);
        assert!(header_action_overlaps(title, rect(0.0, 20.0, 107.0, 150.0)));
        assert!(!header_action_overlaps(
            title,
            rect(0.0, 20.0, 108.0, 150.0)
        ));
        assert!(!header_action_overlaps(
            title,
            rect(0.0, 20.0, 200.0, 240.0)
        ));
    }

    #[test]
    fn space_around_action_shares_free_space_in_thirds() {
        let options = [rect(100.0, 140.0, 0.0, 50.0), rect(140.0, 190.0, 0.0, 50.0)];
        // (400 - 50 - 40 - 90) / 3 = 73.33..
        let space = space_around_action(50.0, 400.0, 40.0, &options).unwrap();
        assert!((space - 220.0 / 3.0).abs() < 1e-9);
        assert_eq!(space_around_action(50.0, 400.0, 40.0, &[]), None);
        assert_eq!(space_around_action(50.0, 180.0, 40.0, &options), None);
        assert_eq!(action_margins(50.0, 30.0, 60.0, 4.0), (20.0, 26.0));
    }

    #[test]
    fn open_close_decisions() {
        assert!(is_open(true, false));
        assert!(!is_open(true, true));
        assert!(!is_open(false, false));
        assert_eq!(update_action(true, false, false), UpdateAction::Show);
        assert_eq!(
            update_action(false, true, false),
            UpdateAction::StartClosing
        );
        assert_eq!(update_action(false, true, true), UpdateAction::None);
        assert_eq!(update_action(true, true, false), UpdateAction::None);
        assert!(closes_immediately(false, true, false, 1));
        assert!(closes_immediately(true, false, false, 1));
        assert!(closes_immediately(true, true, true, 1));
        assert!(closes_immediately(true, true, false, 0));
        assert!(!closes_immediately(true, true, false, 1));
        assert!(cancels_closing(true, true, false));
        assert!(!cancels_closing(true, true, true));
    }

    #[test]
    fn focus_decisions() {
        assert_eq!(focus_return(true, true), FocusReturn::OverflowButton);
        assert_eq!(focus_return(false, true), FocusReturn::PreviousFocus);
        assert_eq!(focus_return(false, false), FocusReturn::None);
        assert!(keeps_focus(true, true, true));
        assert!(!keeps_focus(false, true, true));
        let menu = rect(0.0, 200.0, 0.0, 100.0);
        assert_eq!(kept_focus_offset(rect(180.0, 230.0, 0.0, 10.0), menu), 30.0);
        assert_eq!(kept_focus_offset(rect(-20.0, 10.0, 0.0, 10.0), menu), -20.0);
        assert_eq!(kept_focus_offset(rect(10.0, 40.0, 0.0, 10.0), menu), 0.0);
    }

    #[test]
    fn outside_tap_thresholds() {
        let start = outside_pointer_start(true, false, 7, 100.0, 100.0, 500.0);
        assert!(start.is_some());
        assert_eq!(outside_pointer_start(true, true, 7, 0.0, 0.0, 0.0), None);
        assert_eq!(outside_pointer_start(false, false, 7, 0.0, 0.0, 0.0), None);
        assert!(outside_tap_dismisses(start, 7, 103.0, 104.0, 501.0));
        assert!(!outside_tap_dismisses(start, 7, 108.0, 100.0, 500.0));
        assert!(!outside_tap_dismisses(start, 7, 100.0, 100.0, 502.0));
        assert!(!outside_tap_dismisses(start, 8, 100.0, 100.0, 500.0));
        assert!(!outside_tap_dismisses(None, 7, 100.0, 100.0, 500.0));
    }

    #[test]
    fn misc_decisions() {
        assert!(header_needs_update(false, false));
        assert!(header_needs_update(true, true));
        assert!(!header_needs_update(true, false));
        assert_eq!(back_action(true), BackAction::ClickBackButton);
        assert_eq!(back_action(false), BackAction::Dismiss);
        assert!(click_dismisses(true, false));
        assert!(!click_dismisses(false, false));
        assert!(mutation_schedules(false, false, false));
        assert!(mutation_schedules(false, true, true));
        assert!(!mutation_schedules(false, true, false));
        assert!(!mutation_schedules(true, false, true));
        assert!(is_visible_child(true, false));
        assert!(!is_visible_child(true, true));
        assert_eq!(teardown_menu(true, true), TeardownMenu::Remove);
        assert_eq!(teardown_menu(true, false), TeardownMenu::ReturnToParent);
        assert_eq!(teardown_menu(false, true), TeardownMenu::Leave);
        assert_eq!(STOPPED_EVENT_TYPES.len(), 6);
    }
}
