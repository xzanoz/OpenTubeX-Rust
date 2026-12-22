//! Port of the pure logic in
//! `src/renderer/components/FtStreamTogetherPopover/FtStreamTogetherPopover.vue`:
//! the hover/click open state, pinning, show/hide delays, dismissal
//! routes, and placement naming.
//!
//! Caller boundary: Vue, the popover element, timers, listeners, focus,
//! and popup placement stay with the caller. It feeds pointer/keyboard
//! events in and runs the timer and focus actions these decisions name.

/// Short, like Twitch's, but long enough that moving the pointer across a
/// feed opens nothing.
pub const SHOW_DELAY_MS: u32 = 250;
/// Lets the pointer move from the trigger into the popover.
pub const HIDE_DELAY_MS: u32 = 200;
/// Gap between trigger and popover, in pixels.
pub const GAP_PX: f64 = 6.0;

/// Where the popover sits relative to its trigger (`data-placement`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Below,
    Above,
}

impl Placement {
    pub fn as_str(self) -> &'static str {
        match self {
            Placement::Below => "below",
            Placement::Above => "above",
        }
    }

    /// Below its trigger, or above it where there is no room; any side
    /// other than top counts as below.
    pub fn from_side(side: &str) -> Placement {
        if side == "top" {
            Placement::Above
        } else {
            Placement::Below
        }
    }
}

/// The popover's open state. `rendered` latches on first open, so cards
/// that are never hovered add nothing; `pinned` is set by click/tap and
/// cleared on close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PopoverState {
    pub is_open: bool,
    pub pinned: bool,
    pub rendered: bool,
}

impl PopoverState {
    pub fn new() -> PopoverState {
        PopoverState {
            is_open: false,
            pinned: false,
            rendered: false,
        }
    }

    /// `open({ pin })`: pinning sticks for as long as it stays open, and
    /// opening renders the list. Returns whether this call opened it (the
    /// caller then shows and positions the element).
    pub fn open(&mut self, pin: bool) -> bool {
        self.pinned = self.pinned || pin;
        if self.is_open {
            return false;
        }
        self.is_open = true;
        self.rendered = true;
        true
    }

    /// `close()`: a no-op when already closed. Returns whether it closed.
    pub fn close(&mut self) -> bool {
        if !self.is_open {
            return false;
        }
        self.is_open = false;
        self.pinned = false;
        true
    }
}

impl Default for PopoverState {
    fn default() -> PopoverState {
        PopoverState::new()
    }
}

/// What a pointer event schedules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerAction {
    /// Clear any pending timer and schedule nothing.
    Clear,
    /// Schedule opening after `SHOW_DELAY_MS`.
    ShowAfterDelay,
    /// Schedule closing after `HIDE_DELAY_MS`.
    HideAfterDelay,
    /// Leave timers untouched.
    None,
}

/// Pointer entering the trigger: touch has no hover, and the tap that
/// follows opens it. Hovering an open popover just cancels a pending hide.
pub fn pointer_enter(state: PopoverState, pointer_type: &str) -> TimerAction {
    if pointer_type == "touch" {
        TimerAction::None
    } else if state.is_open {
        TimerAction::Clear
    } else {
        TimerAction::ShowAfterDelay
    }
}

/// Pointer leaving the trigger: pinned popovers stay, touch never hides.
pub fn pointer_leave(state: PopoverState, pointer_type: &str) -> TimerAction {
    if pointer_type == "touch" || state.pinned {
        TimerAction::None
    } else if state.is_open {
        TimerAction::HideAfterDelay
    } else {
        TimerAction::Clear
    }
}

/// Pointer entering the popover itself cancels a pending hide, unless
/// pinned (when no hide is pending anyway).
pub fn popover_pointer_enter(state: PopoverState) -> TimerAction {
    if state.pinned {
        TimerAction::None
    } else {
        TimerAction::Clear
    }
}

/// What a trigger click does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickAction {
    Close,
    OpenPinned { focus_list: bool },
}

/// Clicking a pinned-open popover closes it; otherwise the click pins it
/// open. Keyboards press buttons without a pointer (`detail === 0`) and
/// move focus into the list.
pub fn click(state: PopoverState, click_detail: i64) -> ClickAction {
    if state.is_open && state.pinned {
        ClickAction::Close
    } else {
        ClickAction::OpenPinned {
            focus_list: click_detail == 0,
        }
    }
}

/// A pointer down outside both trigger and popover closes it.
pub fn outside_pointer_down_closes(inside_target: bool, inside_popover: bool) -> bool {
    !inside_target && !inside_popover
}

/// What a keydown does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    None,
    /// Close, stop the event reaching the dialog or player behind, and
    /// refocus the trigger when focus was inside the popover.
    CloseAndRefocus {
        refocus_target: bool,
    },
}

pub fn keydown(key: &str, focus_inside_popover: bool) -> KeyAction {
    if key != "Escape" {
        KeyAction::None
    } else {
        KeyAction::CloseAndRefocus {
            refocus_target: focus_inside_popover,
        }
    }
}

/// Losing window focus closes an unpinned popover.
pub fn window_blur_closes(state: PopoverState) -> bool {
    !state.pinned
}

/// Focus leaving both popover and trigger closes it; focus moving to
/// nowhere (`relatedTarget === null`) does not.
pub fn focus_out_closes(
    has_next_focus: bool,
    next_inside_popover: bool,
    next_inside_target: bool,
) -> bool {
    has_next_focus && !next_inside_popover && !next_inside_target
}

/// Hidden tabs and kept-alive pages leave nothing above the page that
/// shows instead: only an explicitly unpresented tab closes it.
pub fn tab_presented_closes(presented: Option<bool>) -> bool {
    presented == Some(false)
}

/// Channel rows are links unless channel links are disabled.
pub fn enable_channel_links(disable_channel_links: bool) -> bool {
    !disable_channel_links
}

/// The summary line shows only with a non-empty summary.
pub fn show_summary(summary: &str) -> bool {
    !summary.is_empty()
}

/// A channel subtitle shows only when present and non-empty.
pub fn show_subtitle(subtitle: Option<&str>) -> bool {
    subtitle.is_some_and(|subtitle| !subtitle.is_empty())
}

/// The `maxBlockSize` style: empty without a fitted maximum height.
pub fn max_block_size(max_height: Option<f64>) -> String {
    match max_height {
        None => String::new(),
        Some(height) => format!("{}px", js_number(height)),
    }
}

/// JS number-to-string for pixel values: integers without a decimal
/// point, `-0` as `0`.
fn js_number(number: f64) -> String {
    if number == 0.0 {
        return "0".to_string();
    }
    if number.fract() == 0.0 && number.is_finite() {
        return format!("{}", number as i64);
    }
    format!("{number}")
}

/// A placement result only applies while it is still the latest request
/// and the popover is open.
pub fn placement_applies(request: u64, latest_request: u64, is_open: bool) -> bool {
    request == latest_request && is_open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_pin_close_cycle() {
        let mut state = PopoverState::new();
        assert!(!state.is_open && !state.pinned && !state.rendered);
        assert!(state.open(false));
        assert!(state.is_open && state.rendered && !state.pinned);
        // Re-opening with pin sticks, without re-opening.
        assert!(!state.open(true));
        assert!(state.pinned);
        // Pinning never unpins while open.
        assert!(!state.open(false));
        assert!(state.pinned);
        assert!(state.close());
        assert!(!state.is_open && !state.pinned);
        // Rendered latches across closes.
        assert!(state.rendered);
        assert!(!state.close());
    }

    #[test]
    fn hover_timers() {
        let closed = PopoverState::new();
        assert_eq!(pointer_enter(closed, "mouse"), TimerAction::ShowAfterDelay);
        assert_eq!(pointer_enter(closed, "touch"), TimerAction::None);
        assert_eq!(pointer_leave(closed, "mouse"), TimerAction::Clear);
        let mut open = PopoverState::new();
        open.open(false);
        assert_eq!(pointer_enter(open, "mouse"), TimerAction::Clear);
        assert_eq!(pointer_leave(open, "mouse"), TimerAction::HideAfterDelay);
        assert_eq!(pointer_leave(open, "touch"), TimerAction::None);
        assert_eq!(popover_pointer_enter(open), TimerAction::Clear);
        open.open(true);
        assert_eq!(pointer_leave(open, "mouse"), TimerAction::None);
        assert_eq!(popover_pointer_enter(open), TimerAction::None);
    }

    #[test]
    fn click_toggles_pinned() {
        let closed = PopoverState::new();
        assert_eq!(
            click(closed, 1),
            ClickAction::OpenPinned { focus_list: false }
        );
        assert_eq!(
            click(closed, 0),
            ClickAction::OpenPinned { focus_list: true }
        );
        let mut hover_open = PopoverState::new();
        hover_open.open(false);
        // Clicking a hover-open popover pins it instead of closing.
        assert_eq!(
            click(hover_open, 1),
            ClickAction::OpenPinned { focus_list: false }
        );
        hover_open.open(true);
        assert_eq!(click(hover_open, 1), ClickAction::Close);
    }

    #[test]
    fn dismissal_routes() {
        assert!(outside_pointer_down_closes(false, false));
        assert!(!outside_pointer_down_closes(true, false));
        assert!(!outside_pointer_down_closes(false, true));
        assert_eq!(
            keydown("Escape", true),
            KeyAction::CloseAndRefocus {
                refocus_target: true
            }
        );
        assert_eq!(
            keydown("Escape", false),
            KeyAction::CloseAndRefocus {
                refocus_target: false
            }
        );
        assert_eq!(keydown("Enter", true), KeyAction::None);
        let mut pinned = PopoverState::new();
        pinned.open(true);
        assert!(!window_blur_closes(pinned));
        assert!(window_blur_closes(PopoverState::new()));
        assert!(focus_out_closes(true, false, false));
        assert!(!focus_out_closes(false, false, false));
        assert!(!focus_out_closes(true, true, false));
        assert!(!focus_out_closes(true, false, true));
        assert!(tab_presented_closes(Some(false)));
        assert!(!tab_presented_closes(Some(true)));
        assert!(!tab_presented_closes(None));
    }

    #[test]
    fn placement_and_rows() {
        assert_eq!(Placement::from_side("top"), Placement::Above);
        assert_eq!(Placement::from_side("bottom"), Placement::Below);
        assert_eq!(Placement::Above.as_str(), "above");
        assert!(enable_channel_links(false));
        assert!(!enable_channel_links(true));
        assert!(show_summary("1.2K watching"));
        assert!(!show_summary(""));
        assert!(show_subtitle(Some("300 viewers")));
        assert!(!show_subtitle(Some("")));
        assert!(!show_subtitle(None));
        assert_eq!(max_block_size(None), "");
        assert_eq!(max_block_size(Some(240.0)), "240px");
        assert_eq!(max_block_size(Some(240.5)), "240.5px");
        assert!(placement_applies(2, 2, true));
        assert!(!placement_applies(1, 2, true));
        assert!(!placement_applies(2, 2, false));
    }
}
