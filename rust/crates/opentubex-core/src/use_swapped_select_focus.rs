//! Port of `src/renderer/composables/useSwappedSelectFocus.js`.
//!
//! Caller boundary: the DOM elements, `querySelector`, `focus`, the
//! Vue `watch`, the store's prompt state, and the `ResizeObserver`
//! stay with the caller, which reports the facts these decisions
//! read and performs the focus, observe, and hide actions they name.
//! Focus is always restored with `preventScroll: true`. No
//! JavaScript unit test covers this composable directly, so the
//! tests follow the source branches.

/// Selector of the select shown at wide container widths.
pub const COMBOBOX_SELECTOR: &str = "[role=\"combobox\"]";
/// Selector of the icon button shown at narrow container widths.
pub const ICON_BUTTON_SELECTOR: &str = ".iconButton";
/// Selector of the icon button while its menu is open.
pub const EXPANDED_ICON_BUTTON_SELECTOR: &str = ".iconButton[aria-expanded=\"true\"]";

/// The control that replaces the one that lost focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Replacement {
    Combobox,
    IconButton,
}

impl Replacement {
    /// The `querySelector` argument the caller focuses within the
    /// control element.
    pub fn selector(self) -> &'static str {
        match self {
            Replacement::Combobox => COMBOBOX_SELECTOR,
            Replacement::IconButton => ICON_BUTTON_SELECTOR,
        }
    }
}

/// The `focusout` handler (`restoreFocus`): when focus went nowhere
/// (`relatedTarget` absent) and the blurred control is no longer
/// rendered (`getClientRects()` empty), the container query swapped
/// it for the other control, which takes focus instead. A blurred
/// combobox is replaced by the icon button and vice versa.
pub fn restore_focus(
    related_target_present: bool,
    target_has_client_rects: bool,
    target_is_combobox: bool,
) -> Option<Replacement> {
    if related_target_present || target_has_client_rects {
        return None;
    }
    Some(if target_is_combobox {
        Replacement::IconButton
    } else {
        Replacement::Combobox
    })
}

/// What one run of the watcher asks the caller to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WatchAction {
    /// Focus the combobox (the phone sheet that owned focus closed
    /// and focus fell back to the document body).
    pub focus_combobox: bool,
    /// Observe the expanded icon button for the container query
    /// hiding it; the caller disconnects on watcher cleanup.
    pub observe_trigger: bool,
}

/// What one `ResizeObserver` callback asks the caller to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResizeAction {
    /// Focus the select, because focus was inside the open menu.
    pub focus_select: bool,
    /// Hide the button's dropdown.
    pub hide_dropdown: bool,
}

/// The composable's one piece of state: whether focus should return
/// to the combobox once the phone sheet (a prompt) closes. The
/// portaled menu and the phone sheet own focus outside the control,
/// and hiding their trigger will not blur them, so the trigger is
/// watched while either is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwappedSelectFocus {
    focus_after_sheet: bool,
}

impl SwappedSelectFocus {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether focus is waiting for the sheet to close.
    pub fn focus_after_sheet(&self) -> bool {
        self.focus_after_sheet
    }

    /// One run of the watcher over the menu's shown state and
    /// whether any prompt is open. `active_element_is_body` is
    /// `document.activeElement === document.body` and
    /// `expanded_trigger_present` whether the control contains an
    /// expanded icon button.
    pub fn on_watch(
        &mut self,
        menu_open: bool,
        prompt_open: bool,
        active_element_is_body: bool,
        expanded_trigger_present: bool,
    ) -> WatchAction {
        let mut action = WatchAction::default();
        if self.focus_after_sheet && !prompt_open {
            self.focus_after_sheet = false;
            action.focus_combobox = active_element_is_body;
        }
        if !menu_open && !prompt_open {
            return action;
        }
        action.observe_trigger = expanded_trigger_present;
        action
    }

    /// One `ResizeObserver` callback for the expanded trigger.
    /// `trigger_width` is `entry.contentRect.width`;
    /// `trigger_still_expanded` whether it still matches
    /// `[aria-expanded="true"]`; `select_has_client_rects` whether
    /// the combobox is rendered; `active_element_inside_menu`
    /// whether focus is inside the button's menu class. Returns
    /// `None` when the trigger is still shown, no longer expanded,
    /// or the select is not rendered either. The sheet keeps the
    /// page inert until its exit transition finishes, so when no
    /// menu was open the focus return waits for the prompt to close.
    pub fn on_trigger_resize(
        &mut self,
        trigger_width: f64,
        trigger_still_expanded: bool,
        select_has_client_rects: bool,
        menu_open: bool,
        active_element_inside_menu: bool,
    ) -> Option<ResizeAction> {
        // JavaScript truthiness: NaN is falsy, like zero.
        let width_shown = trigger_width != 0.0 && !trigger_width.is_nan();
        if width_shown || !trigger_still_expanded || !select_has_client_rects {
            return None;
        }
        self.focus_after_sheet = !menu_open;
        Some(ResizeAction {
            focus_select: active_element_inside_menu,
            hide_dropdown: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focusout_moves_focus_to_the_replacement_control() {
        assert_eq!(
            restore_focus(false, false, true),
            Some(Replacement::IconButton)
        );
        assert_eq!(
            restore_focus(false, false, false),
            Some(Replacement::Combobox)
        );
        assert_eq!(Replacement::Combobox.selector(), COMBOBOX_SELECTOR);
        assert_eq!(Replacement::IconButton.selector(), ICON_BUTTON_SELECTOR);
    }

    #[test]
    fn focusout_leaves_real_focus_moves_and_visible_controls_alone() {
        assert_eq!(restore_focus(true, false, true), None);
        assert_eq!(restore_focus(false, true, false), None);
        assert_eq!(restore_focus(true, true, true), None);
    }

    #[test]
    fn watcher_observes_only_while_menu_or_prompt_is_open_with_a_trigger() {
        let mut focus = SwappedSelectFocus::new();
        assert_eq!(
            focus.on_watch(false, false, true, true),
            WatchAction::default()
        );
        assert!(focus.on_watch(true, false, false, true).observe_trigger);
        assert!(focus.on_watch(false, true, false, true).observe_trigger);
        assert!(!focus.on_watch(true, true, false, false).observe_trigger);
    }

    #[test]
    fn hidden_trigger_hides_the_dropdown_and_remembers_sheet_focus() {
        let mut focus = SwappedSelectFocus::new();
        // Menu open: focus inside it moves to the select at once.
        let action = focus
            .on_trigger_resize(0.0, true, true, true, true)
            .expect("hidden trigger acts");
        assert!(action.focus_select);
        assert!(action.hide_dropdown);
        assert!(!focus.focus_after_sheet());
        // Sheet open instead: the focus return waits for it to close.
        let action = focus
            .on_trigger_resize(0.0, true, true, false, false)
            .expect("hidden trigger acts");
        assert!(!action.focus_select);
        assert!(action.hide_dropdown);
        assert!(focus.focus_after_sheet());
    }

    #[test]
    fn shown_or_collapsed_trigger_and_hidden_select_do_nothing() {
        let mut focus = SwappedSelectFocus::new();
        assert_eq!(focus.on_trigger_resize(24.0, true, true, false, true), None);
        assert_eq!(focus.on_trigger_resize(0.0, false, true, false, true), None);
        assert_eq!(focus.on_trigger_resize(0.0, true, false, false, true), None);
        assert!(!focus.focus_after_sheet());
        // A NaN width is falsy in JavaScript, so it counts as hidden.
        assert!(focus
            .on_trigger_resize(f64::NAN, true, true, true, false)
            .is_some());
    }

    #[test]
    fn closing_the_sheet_returns_focus_from_the_body_once() {
        let mut focus = SwappedSelectFocus::new();
        focus.on_trigger_resize(0.0, true, true, false, false);
        // Still open: nothing yet, and the wait survives.
        assert_eq!(
            focus.on_watch(false, true, true, false),
            WatchAction::default()
        );
        assert!(focus.focus_after_sheet());
        let action = focus.on_watch(false, false, true, false);
        assert!(action.focus_combobox);
        assert!(!action.observe_trigger);
        assert!(!focus.focus_after_sheet());
        // The wait is spent; a later close does not refocus.
        assert!(!focus.on_watch(false, false, true, false).focus_combobox);
    }

    #[test]
    fn closing_the_sheet_leaves_focus_that_landed_elsewhere() {
        let mut focus = SwappedSelectFocus::new();
        focus.on_trigger_resize(0.0, true, true, false, false);
        let action = focus.on_watch(false, false, false, false);
        assert!(!action.focus_combobox);
        assert!(!focus.focus_after_sheet());
    }
}
