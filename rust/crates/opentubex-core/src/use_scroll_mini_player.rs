//! Port of `src/renderer/components/FtShakaVideoPlayer/opentubex/useScrollMiniPlayer.js`.
//!
//! Caller boundary: Vue reactivity, DOM measurement and styling,
//! pointer sessions, observers, springs, cross-tab ownership, and
//! the store stay with the caller, which passes measured numbers
//! and flags in. Rect geometry helpers live in the scroll-mini
//! helper port; this module holds the composable's own constants
//! and decisions: the mobile mini bar, volume display, pinning,
//! detachment, dismissal, and auto picture-in-picture.

pub const SCROLL_MINI_DRAG_HANDLE_CONTRAST_MS: u64 = 400;
/// `--mobile-nav-float-gap` and `--mobile-mini-bar-float-gap`.
pub const FLOATING_MINI_BAR_INSET: f64 = 12.0;
pub const FLOATING_MINI_BAR_GAP: f64 = 8.0;
/// Room for the bar's buttons; also widens a narrower nav pill.
pub const FLOATING_MINI_BAR_MIN_WIDTH: f64 = 320.0;
pub const SCROLL_MINI_LAYOUT_ANIMATION_DURATION_MS: u64 = 300;
/// A restore scroll unmoved this long was stopped by a touch.
pub const SCROLL_MINI_RESTORE_SCROLL_STALL_MS: u64 = 300;
/// Floating navigation pill only exists at or below this width.
pub const FLOATING_NAV_PILL_MAX_WIDTH: f64 = 680.0;
pub const MOBILE_MINI_BAR_SINGLE_ROW_HEIGHT: f64 = 64.0;
pub const MOBILE_MINI_BAR_TWO_ROW_HEIGHT: f64 = 108.0;
/// Margin the mini bar keeps from the viewport insets (`MARGIN` in
/// the scroll-mini helper).
pub const MINI_BAR_MARGIN: f64 = 16.0;

pub fn mobile_mini_bar_height(single_row: bool) -> f64 {
    if single_row {
        MOBILE_MINI_BAR_SINGLE_ROW_HEIGHT
    } else {
        MOBILE_MINI_BAR_TWO_ROW_HEIGHT
    }
}

/// Auto picture-in-picture on tab change: only when playback does
/// not keep going across navigation, the tab is not a presented
/// detached one, and the `tab` trigger is enabled.
pub fn auto_picture_in_picture_on_tab_change(
    keep_playing_on_navigation: bool,
    detached: bool,
    tab_presented: bool,
    tab_trigger_enabled: bool,
) -> bool {
    !(keep_playing_on_navigation || detached && tab_presented) && tab_trigger_enabled
}

pub fn scroll_mini_volume_percent(volume: f64) -> f64 {
    (volume * 100.0).round()
}

/// Font Awesome icon name parts for the mini volume button.
pub fn scroll_mini_volume_icon(volume: f64) -> [&'static str; 2] {
    if volume == 0.0 {
        ["fas", "volume-xmark"]
    } else if volume < 0.5 {
        ["fas", "volume-low"]
    } else {
        ["fas", "volume-high"]
    }
}

/// Whether the floating navigation pill can be present at all; the
/// caller still has to find it in the DOM.
pub fn floating_navigation_pill_possible(window_inner_width: f64, floating_nav_bar: bool) -> bool {
    window_inner_width <= FLOATING_NAV_PILL_MAX_WIDTH && floating_nav_bar
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MiniBarRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// Measured inputs for [`mobile_mini_bar_rect`]. `pill` is the
/// floating navigation pill's bounds with its parent nav's bounds
/// and horizontal padding; a zero-width pill counts as hidden.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MiniBarInputs {
    pub inset_left: f64,
    pub inset_right: f64,
    pub inset_bottom: f64,
    pub viewport_width: f64,
    pub viewport_height: f64,
    pub height: f64,
    pub pill: Option<PillBounds>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PillBounds {
    pub left: f64,
    pub width: f64,
    pub nav_left: f64,
    pub nav_right: f64,
    pub nav_padding_left: f64,
    pub nav_padding_right: f64,
}

/// The mobile mini bar's rect: inset from the viewport edges, and
/// above a floating navigation pill it floats too, as wide as the
/// pill (at least [`FLOATING_MINI_BAR_MIN_WIDTH`]) and centered on
/// it, staying within the nav's padding.
pub fn mobile_mini_bar_rect(inputs: MiniBarInputs) -> MiniBarRect {
    let floating = inputs.pill.is_some();
    let edge = if floating {
        FLOATING_MINI_BAR_INSET
    } else {
        0.0
    };
    let mut left = edge.max(inputs.inset_left - MINI_BAR_MARGIN);
    let mut end = inputs.viewport_width - edge.max(inputs.inset_right - MINI_BAR_MARGIN);
    let mut width = (end - left).max(0.0);
    if let Some(pill) = inputs.pill.filter(|pill| pill.width > 0.0) {
        left = left.max(pill.nav_left + pill.nav_padding_left);
        end = end.min(pill.nav_right - pill.nav_padding_right);
        width = (end - left)
            .max(0.0)
            .min(FLOATING_MINI_BAR_MIN_WIDTH.max(pill.width));
        left = left
            .max(pill.left + (pill.width - width) / 2.0)
            .min(end - width);
    }
    MiniBarRect {
        left,
        top: inputs.viewport_height
            - inputs.height
            - (inputs.inset_bottom - MINI_BAR_MARGIN).max(0.0)
            - if floating { FLOATING_MINI_BAR_GAP } else { 0.0 },
        width,
        height: inputs.height,
    }
}

/// The bar shows on Capacitor, or while the mini player is active,
/// animating, or being dragged on a surface that uses the bar.
pub fn mobile_mini_bar_shown(
    is_capacitor: bool,
    active: bool,
    animating: bool,
    dragging: bool,
    uses_mobile_mini_bar: bool,
) -> bool {
    is_capacitor || ((active || animating || dragging) && uses_mobile_mini_bar)
}

/// Detached: active on another tab while owning the cross-tab mini
/// player.
pub fn scroll_mini_player_detached(active: bool, is_active_tab: bool, is_owner: bool) -> bool {
    active && !is_active_tab && is_owner
}

/// A pinned player stays in the watch layout instead of docking,
/// while it fits and nothing else takes the player over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PinInputs {
    pub keep_visible_on_scroll: bool,
    pub fits: bool,
    pub is_active_tab: bool,
    pub player_suspended: bool,
    pub full_window_enabled: bool,
    pub mini_active: bool,
    pub mini_animating: bool,
    pub mini_dragging: bool,
}

pub fn scroll_pinned_player(inputs: PinInputs) -> bool {
    inputs.keep_visible_on_scroll
        && inputs.fits
        && inputs.is_active_tab
        && !inputs.player_suspended
        && !inputs.full_window_enabled
        && !inputs.mini_active
        && !inputs.mini_animating
        && !inputs.mini_dragging
}

/// The bar can be dismissed while dragging, or while active away
/// from its own tab (detached or in a detached navigation).
pub fn mobile_mini_bar_can_dismiss(
    dragging: bool,
    active: bool,
    detached: bool,
    nav_detached: bool,
) -> bool {
    dragging || (active && (detached || nav_detached))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(pill: Option<PillBounds>) -> MiniBarInputs {
        MiniBarInputs {
            inset_left: 0.0,
            inset_right: 0.0,
            inset_bottom: 0.0,
            viewport_width: 400.0,
            viewport_height: 800.0,
            height: mobile_mini_bar_height(true),
            pill,
        }
    }

    #[test]
    fn bar_height_volume_and_icon() {
        assert_eq!(mobile_mini_bar_height(true), 64.0);
        assert_eq!(mobile_mini_bar_height(false), 108.0);
        assert_eq!(scroll_mini_volume_percent(0.456), 46.0);
        assert_eq!(scroll_mini_volume_icon(0.0), ["fas", "volume-xmark"]);
        assert_eq!(scroll_mini_volume_icon(0.49), ["fas", "volume-low"]);
        assert_eq!(scroll_mini_volume_icon(0.5), ["fas", "volume-high"]);
    }

    #[test]
    fn auto_pip_and_pill_gates() {
        assert!(auto_picture_in_picture_on_tab_change(
            false, false, false, true
        ));
        assert!(!auto_picture_in_picture_on_tab_change(
            true, false, false, true
        ));
        assert!(!auto_picture_in_picture_on_tab_change(
            false, true, true, true
        ));
        assert!(auto_picture_in_picture_on_tab_change(
            false, true, false, true
        ));
        assert!(!auto_picture_in_picture_on_tab_change(
            false, false, false, false
        ));
        assert!(floating_navigation_pill_possible(680.0, true));
        assert!(!floating_navigation_pill_possible(681.0, true));
        assert!(!floating_navigation_pill_possible(400.0, false));
    }

    #[test]
    fn plain_bar_spans_between_insets() {
        let rect = mobile_mini_bar_rect(inputs(None));
        assert_eq!(rect.left, 0.0);
        assert_eq!(rect.width, 400.0);
        assert_eq!(rect.top, 800.0 - 64.0);
        let mut inset = inputs(None);
        inset.inset_left = 40.0;
        inset.inset_bottom = 30.0;
        let rect = mobile_mini_bar_rect(inset);
        assert_eq!(rect.left, 24.0);
        assert_eq!(rect.top, 800.0 - 64.0 - 14.0);
    }

    #[test]
    fn floating_bar_centers_on_pill_with_min_width() {
        let pill = PillBounds {
            left: 100.0,
            width: 200.0,
            nav_left: 0.0,
            nav_right: 400.0,
            nav_padding_left: 16.0,
            nav_padding_right: 16.0,
        };
        let rect = mobile_mini_bar_rect(inputs(Some(pill)));
        // Wider than the pill: the 320 minimum, centered on it.
        assert_eq!(rect.width, FLOATING_MINI_BAR_MIN_WIDTH);
        assert_eq!(rect.left, 40.0);
        assert_eq!(rect.top, 800.0 - 64.0 - FLOATING_MINI_BAR_GAP);
        // A hidden (zero-width) pill keeps the inset width.
        let hidden = mobile_mini_bar_rect(inputs(Some(PillBounds { width: 0.0, ..pill })));
        assert_eq!(hidden.left, FLOATING_MINI_BAR_INSET);
        assert_eq!(hidden.width, 400.0 - 2.0 * FLOATING_MINI_BAR_INSET);
    }

    #[test]
    fn shown_detached_pinned_and_dismiss() {
        assert!(mobile_mini_bar_shown(true, false, false, false, false));
        assert!(mobile_mini_bar_shown(false, true, false, false, true));
        assert!(!mobile_mini_bar_shown(false, true, false, false, false));
        assert!(scroll_mini_player_detached(true, false, true));
        assert!(!scroll_mini_player_detached(true, true, true));
        let pin = PinInputs {
            keep_visible_on_scroll: true,
            fits: true,
            is_active_tab: true,
            ..Default::default()
        };
        assert!(scroll_pinned_player(pin));
        assert!(!scroll_pinned_player(PinInputs {
            mini_active: true,
            ..pin
        }));
        assert!(!scroll_pinned_player(PinInputs {
            player_suspended: true,
            ..pin
        }));
        assert!(mobile_mini_bar_can_dismiss(true, false, false, false));
        assert!(mobile_mini_bar_can_dismiss(false, true, false, true));
        assert!(!mobile_mini_bar_can_dismiss(false, true, false, false));
    }
}
