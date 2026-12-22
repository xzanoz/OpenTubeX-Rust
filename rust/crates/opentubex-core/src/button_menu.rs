//! Port of `src/renderer/helpers/buttonMenu.js`.
//!
//! Caller boundary: the caller owns the DOM and events. It reads
//! `process.env.IS_CAPACITOR` and `window.matchMedia(PHONE_LAYOUT_QUERY)`
//! (the query string lives in `usePhoneLayout.js`), focuses the button,
//! reads its bounding rect and `document.body.dir`, and dispatches the
//! `CustomEvent`s. This module only decides which presentation a menu
//! gets and where a popover menu anchors.

/// Event that opens the bottom sheet phones use for context menus.
pub const OPEN_MOBILE_CONTEXT_MENU_EVENT: &str = "opentubex:mobile-context-menu";

/// Event that opens a popover context menu.
pub const OPEN_CONTEXT_MENU_EVENT: &str = "opentubex:context-menu";

/// Phones and the mobile apps show menus as bottom sheets instead of
/// popovers. `phone_layout_matches` is whether the phone layout media
/// query matches.
pub fn uses_mobile_context_sheet(is_capacitor: bool, phone_layout_matches: bool) -> bool {
    is_capacitor || phone_layout_matches
}

/// Where an app menu opened from a menu button goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ButtonMenuPlacement {
    /// A bottom sheet; the caller dispatches
    /// [`OPEN_MOBILE_CONTEXT_MENU_EVENT`] with the menu as its detail.
    MobileSheet,
    /// A popover below the button; the caller dispatches
    /// [`OPEN_CONTEXT_MENU_EVENT`] with these coordinates, the items,
    /// and `touchFriendly: true` (rows grow to touch size on coarse
    /// pointers).
    Popover {
        x: f64,
        y: f64,
        anchor_top: f64,
        touch_friendly: bool,
    },
}

/// The button's bounding rect, as `getBoundingClientRect()` reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonBounds {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

/// Decides how `openButtonMenu` presents its menu. In a right-to-left
/// layout the popover anchors to the button's right edge instead of its
/// left. The caller focuses the button (with `preventScroll`) only on
/// the popover path, as the original does.
pub fn button_menu_placement(
    is_capacitor: bool,
    phone_layout_matches: bool,
    bounds: ButtonBounds,
    rtl: bool,
) -> ButtonMenuPlacement {
    if uses_mobile_context_sheet(is_capacitor, phone_layout_matches) {
        return ButtonMenuPlacement::MobileSheet;
    }
    ButtonMenuPlacement::Popover {
        x: if rtl { bounds.right } else { bounds.left },
        y: bounds.bottom,
        anchor_top: bounds.top,
        touch_friendly: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // No JavaScript unit test covers buttonMenu.js; these mirror the
    // branches of the source directly.
    const BOUNDS: ButtonBounds = ButtonBounds {
        left: 10.0,
        right: 110.0,
        top: 20.0,
        bottom: 60.0,
    };

    #[test]
    fn mobile_apps_and_phones_use_the_bottom_sheet() {
        assert!(uses_mobile_context_sheet(true, false));
        assert!(uses_mobile_context_sheet(false, true));
        assert!(uses_mobile_context_sheet(true, true));
        assert!(!uses_mobile_context_sheet(false, false));
        assert_eq!(
            button_menu_placement(true, false, BOUNDS, false),
            ButtonMenuPlacement::MobileSheet
        );
        assert_eq!(
            button_menu_placement(false, true, BOUNDS, true),
            ButtonMenuPlacement::MobileSheet
        );
    }

    #[test]
    fn a_desktop_popover_anchors_below_the_button() {
        assert_eq!(
            button_menu_placement(false, false, BOUNDS, false),
            ButtonMenuPlacement::Popover {
                x: 10.0,
                y: 60.0,
                anchor_top: 20.0,
                touch_friendly: true,
            }
        );
        // Right-to-left anchors to the right edge instead
        assert_eq!(
            button_menu_placement(false, false, BOUNDS, true),
            ButtonMenuPlacement::Popover {
                x: 110.0,
                y: 60.0,
                anchor_top: 20.0,
                touch_friendly: true,
            }
        );
    }
}
