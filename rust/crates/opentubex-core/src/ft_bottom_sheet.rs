//! Port of the pure decisions in
//! `src/renderer/components/FtBottomSheet/FtBottomSheet.vue`.
//!
//! Caller boundary: the transition, drag/scroll handling from
//! `useBottomSheetDismiss`, focus trapping, DOM focus, and rendering
//! stay with the caller, which reports the facts the decisions below
//! need (whether a submenu is open, whether Back may dismiss, whether
//! the context-menu target is a text field, and whether the sheet
//! holds the active element). There is no JavaScript unit test for
//! this component; the tests below follow the source branches.

/// Default of the `open` prop.
pub const DEFAULT_OPEN: bool = false;
/// Default of the `layerClass` prop: no extra class.
pub const DEFAULT_LAYER_CLASS: Option<&str> = None;
/// Default of the `canDismissOnBack` prop: Back and Escape dismiss.
pub const DEFAULT_CAN_DISMISS_ON_BACK: bool = true;
/// The component does not inherit attrs onto its root; they fall
/// through to the sheet section instead.
pub const INHERIT_ATTRS: bool = false;
/// Class on the layer wrapping backdrop and sheet.
pub const LAYER_CLASS: &str = "bottomSheetLayer";
/// Class on the backdrop.
pub const BACKDROP_CLASS: &str = "bottomSheetBackdrop";
/// Attribute marking the backdrop.
pub const BACKDROP_ATTRIBUTE: &str = "data-bottom-sheet-backdrop";
/// Class on the sheet section.
pub const SHEET_CLASS: &str = "bottomSheet";
/// Attribute marking the sheet section.
pub const SHEET_ATTRIBUTE: &str = "data-bottom-sheet";
/// The sheet is focusable only programmatically.
pub const SHEET_TABINDEX: i32 = -1;
/// Class on the handle button, the sheet's keyboard close control.
pub const HANDLE_CLASS: &str = "bottomSheetHandle";
/// Type of the handle button.
pub const HANDLE_TYPE: &str = "button";
/// Translation key for the handle's aria label.
pub const HANDLE_LABEL_KEY: &str = "Close";
/// Selector for targets that keep their native context menu.
pub const TEXT_FIELD_SELECTOR: &str = "input, textarea, [contenteditable=\"true\"]";

/// An event the component emits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetEvent {
    /// Backdrop or handle clicked, or Escape with nothing to go back to.
    Dismiss,
    /// The leave transition finished.
    Closed,
}

/// Whether the layer renders at all: only while `open`.
pub fn is_rendered(open: bool) -> bool {
    open
}

/// What pressing Escape does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EscapeAction {
    /// Return from the open submenu to its parent instead of closing.
    SubmenuBack,
    /// Emit `dismiss`.
    Dismiss,
}

/// The `escape` handler: with a submenu open that Back may not dismiss
/// past, Escape goes back; in every other case it dismisses. Note a
/// submenu that Back *can* dismiss past still dismisses.
pub fn escape_action(has_submenu: bool, can_dismiss_on_back: bool) -> EscapeAction {
    if has_submenu && !can_dismiss_on_back {
        EscapeAction::SubmenuBack
    } else {
        EscapeAction::Dismiss
    }
}

/// What the `keepFocus` context-menu handler decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeepFocus {
    /// Suppress the context menu. Android ends the long press that
    /// opened the sheet with one, which would move focus out.
    pub prevent_default: bool,
    /// Pull focus back into the sheet, so Escape and Back still reach
    /// it. False when the sheet already holds the active element, and
    /// when there is no sheet element to focus.
    pub focus_sheet: bool,
}

/// The `keepFocus` handler. Text fields keep their native menu, so
/// their context menu is not prevented; focus is still pulled back
/// whenever the sheet does not contain the active element.
/// `sheet_contains_active` is the caller's
/// `sheet.contains(document.activeElement)` verdict, and
/// `sheet_present` whether the sheet element exists at all.
pub fn keep_focus(
    target_is_text_field: bool,
    sheet_present: bool,
    sheet_contains_active: bool,
) -> KeepFocus {
    KeepFocus {
        prevent_default: !target_is_text_field,
        focus_sheet: sheet_present && !sheet_contains_active,
    }
}

#[cfg(test)]
#[allow(clippy::assertions_on_constants, clippy::bool_assert_comparison)]
mod tests {
    use super::*;

    #[test]
    fn layer_renders_only_while_open() {
        assert!(is_rendered(true));
        assert!(!is_rendered(false));
        assert!(!is_rendered(DEFAULT_OPEN));
    }

    #[test]
    fn escape_goes_back_only_for_a_held_submenu() {
        assert_eq!(escape_action(true, false), EscapeAction::SubmenuBack);
        assert_eq!(escape_action(true, true), EscapeAction::Dismiss);
        assert_eq!(escape_action(false, false), EscapeAction::Dismiss);
        assert_eq!(escape_action(false, true), EscapeAction::Dismiss);
        assert_eq!(
            escape_action(false, DEFAULT_CAN_DISMISS_ON_BACK),
            EscapeAction::Dismiss
        );
    }

    #[test]
    fn context_menu_is_prevented_outside_text_fields() {
        assert!(keep_focus(false, true, true).prevent_default);
        assert!(!keep_focus(true, true, true).prevent_default);
        assert_eq!(
            TEXT_FIELD_SELECTOR,
            "input, textarea, [contenteditable=\"true\"]"
        );
    }

    #[test]
    fn focus_is_pulled_back_only_when_the_sheet_lacks_it() {
        assert!(keep_focus(false, true, false).focus_sheet);
        assert!(keep_focus(true, true, false).focus_sheet);
        assert!(!keep_focus(false, true, true).focus_sheet);
        // No sheet element: the optional-chained focus call is a no-op.
        assert!(!keep_focus(false, false, false).focus_sheet);
    }

    #[test]
    fn fixed_presentation_values_match_the_template() {
        assert_eq!(DEFAULT_LAYER_CLASS, None);
        assert_eq!(!INHERIT_ATTRS, true);
        assert_eq!(LAYER_CLASS, "bottomSheetLayer");
        assert_eq!(BACKDROP_CLASS, "bottomSheetBackdrop");
        assert_eq!(BACKDROP_ATTRIBUTE, "data-bottom-sheet-backdrop");
        assert_eq!(SHEET_CLASS, "bottomSheet");
        assert_eq!(SHEET_ATTRIBUTE, "data-bottom-sheet");
        assert_eq!(SHEET_TABINDEX, -1);
        assert_eq!(HANDLE_CLASS, "bottomSheetHandle");
        assert_eq!(HANDLE_TYPE, "button");
        assert_eq!(HANDLE_LABEL_KEY, "Close");
        assert_ne!(SheetEvent::Dismiss, SheetEvent::Closed);
    }
}
