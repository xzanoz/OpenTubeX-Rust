//! The stylesheet geometry of `CapacitorTabletTabBar.css`
//! (`src/renderer/components/TabBar/CapacitorTabletTabBar.css`),
//! the tablet top tab bar on Capacitor builds.
//!
//! Caller boundary: Vue rendering, tab data and drag state,
//! overlay scrollbars, and the theme custom properties
//! (`--accent-color`, `--app-safe-area-inset-top`,
//! `--border-color`, `--card-bg-color`, `--destructive-color`,
//! `--fixed-tab-width`, `--inactive-tab-color`, `--motion-fast-*`,
//! `--primary-color`, `--primary-shadow-color`,
//! `--primary-text-color`, `--secondary-text-color`,
//! `--shape-corner-large-increased`, `--shape-corner-medium`,
//! `--side-nav-hover-color`, `--tab-bar-color`,
//! `--tab-bar-inline-padding`, `--tertiary-text-color`,
//! `--top-tab-bar-height`, `--ui-roundness`) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: hover
//! fills are gated to hover-capable pointers because touch keeps
//! `:hover` on the last tapped control, and the close button's
//! radius is half its 38px height so it stays concentric with
//! the tab's pill corner.

/// Bar gap and default inline padding.
pub const BAR_GAP_PX: f64 = 4.0;
pub const BAR_PADDING_INLINE_DEFAULT_PX: f64 = 4.0;
/// Bar block size default: `--top-tab-bar-height, 48px`.
pub const BAR_BLOCK_DEFAULT_PX: f64 = 48.0;
/// Bar stacking order.
pub const BAR_Z_INDEX: i32 = 8;
/// Width at or above which the bar shows without a layout class.
pub const SHOW_MIN_WIDTH_PX: f64 = 768.0;
/// Tabs viewport block padding, leaving room for pill borders and
/// the resting scrollbar.
pub const VIEWPORT_PADDING_BLOCK_PX: f64 = 4.0;
/// Tab gap.
pub const TAB_GAP_PX: f64 = 4.0;
/// Tab inline size bounds without `--fixed-tab-width`.
pub const TAB_MIN_INLINE_DEFAULT_PX: f64 = 100.0;
pub const TAB_MAX_INLINE_DEFAULT_PX: f64 = 200.0;
/// Tab border width.
pub const TAB_BORDER_PX: f64 = 1.0;
/// Tab translate transition duration.
pub const TAB_TRANSLATE_MS: f64 = 160.0;
/// Target paddings and gap.
pub const TARGET_PADDING_INLINE_START_PX: f64 = 14.0;
pub const TARGET_PADDING_INLINE_END_PX: f64 = 6.0;
pub const TARGET_GAP_PX: f64 = 10.0;
/// Close and selection boxes; new-tab box.
pub const CLOSE_PX: f64 = 38.0;
pub const SELECTION_PX: f64 = 38.0;
pub const SELECTION_INPUT_PX: f64 = 20.0;
pub const NEW_TAB_PX: f64 = 40.0;
/// Pill radius before `--ui-roundness`: half the 38px close box.
pub const PILL_RADIUS_PX: f64 = 19.0;
/// Destructive share mixed into the close hover and active fill.
pub const CLOSE_DESTRUCTIVE_MIX: f64 = 0.25;
/// Accent share mixed into a selected tab, stronger on hover.
pub const SELECTED_ACCENT_MIX: f64 = 0.22;
pub const SELECTED_HOVER_ACCENT_MIX: f64 = 0.28;
/// Unloaded tab target opacity.
pub const UNLOADED_OPACITY: f64 = 0.72;
/// Tab icon and state icon boxes; adjacent state icons overlap.
pub const ICON_PX: f64 = 18.0;
pub const STATE_ICON_PX: f64 = 16.0;
pub const STATE_ICON_OVERLAP_PX: f64 = 4.0;
/// Title font size and line height.
pub const TITLE_FONT_PX: f64 = 14.0;
pub const TITLE_LINE_HEIGHT: f64 = 1.25;

/// Whether the bar shows: the phone layout always hides it, the
/// tablet layout always shows it, otherwise width decides.
pub fn bar_visible(phone_layout: bool, tablet_layout: bool, width_px: f64) -> bool {
    if phone_layout {
        false
    } else if tablet_layout {
        true
    } else {
        width_px >= SHOW_MIN_WIDTH_PX
    }
}

/// The bar's overflow: visible while selection controls are open,
/// hidden otherwise.
pub fn bar_overflow_visible(has_selection_controls: bool) -> bool {
    has_selection_controls
}

/// The tabs viewport's content block size: the bar height minus
/// both 4px paddings.
pub fn viewport_content_block_px(bar_block_px: f64) -> f64 {
    bar_block_px - 2.0 * VIEWPORT_PADDING_BLOCK_PX
}

/// A tab's inline size: its content clamped between the fixed
/// width bounds, which default to 100px and 200px.
pub fn tab_inline_px(content_inline_px: f64, fixed_width_px: Option<f64>) -> f64 {
    let min = fixed_width_px.unwrap_or(TAB_MIN_INLINE_DEFAULT_PX);
    let max = fixed_width_px.unwrap_or(TAB_MAX_INLINE_DEFAULT_PX);
    content_inline_px.clamp(min, max)
}

/// A tab's stacking order: dragging or settling tabs above the
/// rest, which sit above the bar background.
pub fn tab_z_index(dragging: bool, settling: bool) -> i32 {
    if dragging || settling {
        3
    } else {
        1
    }
}

/// The scrollbar thumb's stacking order while in use, above tabs.
pub fn scrollbar_z_index() -> i32 {
    2
}

/// The idle scrollbar handle's block size: half its track.
pub fn idle_handle_block_px(track_block_px: f64) -> f64 {
    track_block_px / 2.0
}

/// A tab's background: the accent mix when selected for a bulk
/// action, the card color when active, dragged, settling, or
/// pressed or hovered (hover only on hover-capable pointers),
/// the inactive color otherwise. Returns the color token and,
/// for the selected mix, the accent share.
pub fn tab_background(
    selected: bool,
    active_or_dragging_or_settling: bool,
    target_active: bool,
    target_hover: bool,
    hover_capable: bool,
) -> (&'static str, Option<f64>) {
    if selected {
        let mix = if target_hover && hover_capable {
            SELECTED_HOVER_ACCENT_MIX
        } else {
            SELECTED_ACCENT_MIX
        };
        ("--accent-color", Some(mix))
    } else if active_or_dragging_or_settling || target_active || (target_hover && hover_capable) {
        ("--card-bg-color", None)
    } else {
        ("--inactive-tab-color", None)
    }
}

/// Whether a tab's transition runs: never while dragging or under
/// reduced motion.
pub fn tab_transition_runs(dragging: bool, reduced_motion: bool) -> bool {
    !dragging && !reduced_motion
}

/// A held or selected tab's outline: 2px inset by 2px. Focus
/// outlines inset by 3px; the selection input's sits 1px out.
pub fn outline_offset_px(focus_visible: bool, selection_input: bool) -> f64 {
    if selection_input {
        1.0
    } else if focus_visible {
        -3.0
    } else {
        -2.0
    }
}

/// The pill corner radius: `calc(19px * var(--ui-roundness))`,
/// or the medium token while the close or new-tab button is
/// pressed, so the morph starts at once.
pub fn pill_radius_px(active: bool, ui_roundness: f64) -> Option<f64> {
    if active {
        None
    } else {
        Some(PILL_RADIUS_PX * ui_roundness)
    }
}

/// An unloaded tab target's opacity: dimmed unless the tab is
/// active, pressed, or hovered on a hover-capable pointer.
pub fn unloaded_opacity(
    active: bool,
    target_active: bool,
    target_hover: bool,
    hover_capable: bool,
) -> f64 {
    if active || target_active || (target_hover && hover_capable) {
        1.0
    } else {
        UNLOADED_OPACITY
    }
}

/// The target cursor: grabbing while its tab drags.
pub fn target_cursor(dragging: bool) -> &'static str {
    if dragging {
        "grabbing"
    } else {
        "pointer"
    }
}

/// The combined inline size of adjacent state icons: each 16px,
/// overlapping the previous by 4px.
pub fn state_icons_inline_px(count: u32) -> f64 {
    if count == 0 {
        0.0
    } else {
        STATE_ICON_PX * count as f64 - STATE_ICON_OVERLAP_PX * (count - 1) as f64
    }
}

/// The title's line block size: 14px at 1.25.
pub fn title_line_block_px() -> f64 {
    TITLE_FONT_PX * TITLE_LINE_HEIGHT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_visibility_by_layout_then_width() {
        assert!(!bar_visible(true, true, 1200.0));
        assert!(bar_visible(false, true, 400.0));
        assert!(bar_visible(false, false, 768.0));
        assert!(!bar_visible(false, false, 767.0));
        assert!(bar_overflow_visible(true));
        assert!(!bar_overflow_visible(false));
    }

    #[test]
    fn tab_sizing_and_stacking() {
        assert_eq!(viewport_content_block_px(48.0), 40.0);
        assert_eq!(tab_inline_px(50.0, None), 100.0);
        assert_eq!(tab_inline_px(150.0, None), 150.0);
        assert_eq!(tab_inline_px(300.0, None), 200.0);
        assert_eq!(tab_inline_px(150.0, Some(180.0)), 180.0);
        assert_eq!(tab_z_index(true, false), 3);
        assert_eq!(tab_z_index(false, true), 3);
        assert_eq!(tab_z_index(false, false), 1);
        assert_eq!(scrollbar_z_index(), 2);
        assert_eq!(idle_handle_block_px(12.0), 6.0);
    }

    #[test]
    fn tab_background_states() {
        assert_eq!(
            tab_background(true, false, false, false, true),
            ("--accent-color", Some(0.22))
        );
        assert_eq!(
            tab_background(true, false, false, true, true),
            ("--accent-color", Some(0.28))
        );
        // Touch hover does not strengthen the mix.
        assert_eq!(
            tab_background(true, false, false, true, false),
            ("--accent-color", Some(0.22))
        );
        assert_eq!(
            tab_background(false, true, false, false, false),
            ("--card-bg-color", None)
        );
        assert_eq!(
            tab_background(false, false, false, true, false),
            ("--inactive-tab-color", None)
        );
        assert_eq!(
            tab_background(false, false, false, false, true),
            ("--inactive-tab-color", None)
        );
    }

    #[test]
    fn transitions_outlines_and_pill() {
        assert!(tab_transition_runs(false, false));
        assert!(!tab_transition_runs(true, false));
        assert!(!tab_transition_runs(false, true));
        assert_eq!(outline_offset_px(false, false), -2.0);
        assert_eq!(outline_offset_px(true, false), -3.0);
        assert_eq!(outline_offset_px(true, true), 1.0);
        assert_eq!(pill_radius_px(false, 1.0), Some(19.0));
        assert_eq!(pill_radius_px(true, 1.0), None);
    }

    #[test]
    fn unloaded_cursor_and_icons() {
        assert_eq!(unloaded_opacity(false, false, false, true), 0.72);
        assert_eq!(unloaded_opacity(true, false, false, false), 1.0);
        assert_eq!(unloaded_opacity(false, false, true, false), 0.72);
        assert_eq!(unloaded_opacity(false, false, true, true), 1.0);
        assert_eq!(target_cursor(true), "grabbing");
        assert_eq!(target_cursor(false), "pointer");
        assert_eq!(state_icons_inline_px(0), 0.0);
        assert_eq!(state_icons_inline_px(1), 16.0);
        assert_eq!(state_icons_inline_px(3), 40.0);
        assert_eq!(title_line_block_px(), 17.5);
    }
}
