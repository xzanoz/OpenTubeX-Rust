//! The stylesheet geometry of `FtSubscribeButton.css`
//! (`src/renderer/components/FtSubscribeButton/FtSubscribeButton.css`),
//! the segmented subscribe button with its bell, profile dropdown
//! toggle, and profile popover.
//!
//! Caller boundary: Vue rendering, subscription state, popover
//! positioning, and the theme custom properties (`--primary-color`,
//! `--card-bg-color`, `--ui-roundness`, `--shape-corner-medium`,
//! `--shape-corner-large`, motion tokens) stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: the compact
//! label stays measurable but hidden so layouts know when it fits
//! again, and pressing any segment morphs the whole group's outer
//! corners to the medium corner at once.

/// Margin around the segmented group.
pub const GROUP_MARGIN_PX: f64 = 5.0;
/// Group corner radius base, scaled by `--ui-roundness`; the
/// coarse-pointer / narrow-viewport base is larger.
pub const RADIUS_BASE_PX: f64 = 20.0;
pub const RADIUS_BASE_COARSE_PX: f64 = 24.0;
/// Viewport width at or below which the coarse radius and taller
/// segments apply (also any coarse pointer).
pub const COARSE_MAX_WIDTH_PX: f64 = 680.0;

/// Minimum inline size of the subscribe segment, read by layouts
/// that decide when to show the compact button; smaller when a
/// profile dropdown toggle shares the group, smallest compact.
pub const BUTTON_MIN_INLINE_PX: f64 = 150.0;
pub const BUTTON_MIN_INLINE_WITH_PROFILE_PX: f64 = 100.0;
pub const BUTTON_MIN_INLINE_COMPACT_PX: f64 = 48.0;
/// Inline padding of the subscribe segment beside the profile
/// toggle; both segments pad block 5px, inline 6px.
pub const SEGMENT_PADDING_BLOCK_PX: f64 = 5.0;
pub const SEGMENT_PADDING_INLINE_PX: f64 = 6.0;
/// Minimum block size of bell / profile segments, taller coarse.
pub const SEGMENT_MIN_BLOCK_PX: f64 = 40.0;
pub const SEGMENT_MIN_BLOCK_COARSE_PX: f64 = 48.0;

/// Shares mixed for the subscribed (tonal) container and its
/// hover / active states.
pub const SUBSCRIBED_CONTAINER_MIX: f64 = 0.16;
pub const SUBSCRIBED_HOVER_MIX: f64 = 0.08;
pub const SUBSCRIBED_ACTIVE_MIX: f64 = 0.12;

/// Just-toggled pop: button scale from 0.9, check icon from 0.
pub const POP_FROM_SCALE: f64 = 0.9;
pub const CHECK_POP_FROM_SCALE: f64 = 0.0;

/// Profile dropdown enter/leave offset and scale; the offset
/// flips sign when the dropdown opens above.
pub const DROPDOWN_OFFSET_PX: f64 = 5.0;
pub const DROPDOWN_FROM_SCALE: f64 = 0.98;

/// Bell and profile-toggle text: 0.9rem, weight 500; the bell
/// icon itself is 18px.
pub const SEGMENT_FONT_REM: f64 = 0.9;
pub const SEGMENT_FONT_WEIGHT: u32 = 500;
pub const BELL_FONT_PX: f64 = 18.0;
/// Profile toggle minimum inline size in `em` and its padding.
pub const PROFILE_TOGGLE_MIN_INLINE_EM: f64 = 1.0;
pub const PROFILE_TOGGLE_PADDING_INLINE_PX: f64 = 10.0;

/// Chevron drawn with 2px borders on a 7px box, nudged down 2px
/// and rotated 45deg closed, 225deg open.
pub const CHEVRON_SIZE_PX: f64 = 7.0;
pub const CHEVRON_BORDER_PX: f64 = 2.0;
pub const CHEVRON_TRANSLATE_Y_PX: f64 = 2.0;
pub const CHEVRON_ROTATE_CLOSED_DEG: f64 = 45.0;
pub const CHEVRON_ROTATE_OPEN_DEG: f64 = 225.0;
/// Gap between overlapping other-profile icons and the chevron,
/// and the chevron's inline-end margin in that layout.
pub const OTHER_PROFILES_GAP_PX: f64 = 6.0;
pub const CHEVRON_MARGIN_INLINE_END_PX: f64 = 2.0;
/// Other-profile icon: 22px, 2px ring, 11px/600 text, each
/// following icon overlapping the previous by 12px.
pub const OTHER_PROFILE_ICON_PX: f64 = 22.0;
pub const OTHER_PROFILE_ICON_BORDER_PX: f64 = 2.0;
pub const OTHER_PROFILE_ICON_FONT_PX: f64 = 11.0;
pub const OTHER_PROFILE_ICON_OVERLAP_PX: f64 = 12.0;

/// Profile popover: grows with content between these inline
/// bounds (each also capped at viewport inline minus 16px),
/// block capped at 540px or 70% of viewport block.
pub const DROPDOWN_MIN_INLINE_PX: f64 = 340.0;
pub const DROPDOWN_MAX_INLINE_PX: f64 = 440.0;
pub const DROPDOWN_VIEWPORT_INSET_PX: f64 = 16.0;
pub const DROPDOWN_MAX_BLOCK_PX: f64 = 540.0;
pub const DROPDOWN_MAX_BLOCK_VB_SHARE: f64 = 0.70;
pub const DROPDOWN_PADDING_PX: f64 = 5.0;
pub const DROPDOWN_FONT_PX: f64 = 14.0;
pub const DROPDOWN_Z_INDEX: i32 = 1001;
/// Popover background / border color mixes and shadow.
pub const DROPDOWN_BG_MIX: f64 = 0.96;
pub const DROPDOWN_BORDER_MIX: f64 = 0.55;
pub const DROPDOWN_SHADOW_OFFSET_Y_PX: f64 = 12.0;
pub const DROPDOWN_SHADOW_BLUR_PX: f64 = 32.0;
pub const DROPDOWN_SHADOW_ALPHA: f64 = 0.34;
/// Inside the phone bottom sheet the popover is static, unpadded
/// inline, 12px block-end, 1rem text; its scrollers pad 12px.
pub const SHEET_PADDING_BLOCK_END_PX: f64 = 12.0;
pub const SHEET_SCROLLER_PADDING_INLINE_PX: f64 = 12.0;
/// Feed-type chip icon and the profile scroller's floor height.
pub const PROFILE_CHIP_ICON_PX: f64 = 18.0;
pub const PROFILE_CHIP_ICON_FONT_PX: f64 = 9.0;
pub const SCROLLER_MIN_BLOCK_PX: f64 = 46.0;
pub const SCROLLER_FLEX_SHRINK: f64 = 1000.0;

/// Group corner radius for a UI roundness; pressing a segment
/// replaces this with the caller's medium corner token.
pub fn radius_px(ui_roundness: f64, coarse_or_narrow: bool) -> f64 {
    let base = if coarse_or_narrow {
        RADIUS_BASE_COARSE_PX
    } else {
        RADIUS_BASE_PX
    };
    base * ui_roundness
}

/// Whether the coarse layout applies at a viewport width.
pub fn coarse_layout(viewport_width_px: f64, any_pointer_coarse: bool) -> bool {
    any_pointer_coarse || viewport_width_px <= COARSE_MAX_WIDTH_PX
}

/// Minimum inline size of the subscribe segment.
pub fn button_min_inline_px(has_profile_toggle: bool, compact: bool) -> f64 {
    if compact {
        BUTTON_MIN_INLINE_COMPACT_PX
    } else if has_profile_toggle {
        BUTTON_MIN_INLINE_WITH_PROFILE_PX
    } else {
        BUTTON_MIN_INLINE_PX
    }
}

/// Minimum block size of the bell / profile segments.
pub fn segment_min_block_px(coarse_or_narrow: bool) -> f64 {
    if coarse_or_narrow {
        SEGMENT_MIN_BLOCK_COARSE_PX
    } else {
        SEGMENT_MIN_BLOCK_PX
    }
}

/// Chevron `(translate_y_px, rotate_deg)` for its open state.
pub fn chevron_transform(open: bool) -> (f64, f64) {
    if open {
        (CHEVRON_TRANSLATE_Y_PX, CHEVRON_ROTATE_OPEN_DEG)
    } else {
        (-CHEVRON_TRANSLATE_Y_PX, CHEVRON_ROTATE_CLOSED_DEG)
    }
}

/// Inline size of `count` overlapping other-profile icons.
pub fn other_profiles_inline_px(count: u32) -> f64 {
    if count == 0 {
        0.0
    } else {
        OTHER_PROFILE_ICON_PX
            + f64::from(count - 1) * (OTHER_PROFILE_ICON_PX - OTHER_PROFILE_ICON_OVERLAP_PX)
    }
}

/// Popover inline size: max-content clamped between the minimum
/// and maximum, each capped at viewport inline minus 16px.
pub fn dropdown_inline_px(content_inline_px: f64, viewport_inline_px: f64) -> f64 {
    let cap = viewport_inline_px - DROPDOWN_VIEWPORT_INSET_PX;
    let min = DROPDOWN_MIN_INLINE_PX.min(cap);
    let max = DROPDOWN_MAX_INLINE_PX.min(cap);
    content_inline_px.clamp(min, max)
}

/// Popover maximum block size at a viewport block size.
pub fn dropdown_max_block_px(viewport_block_px: f64) -> f64 {
    DROPDOWN_MAX_BLOCK_PX.min(viewport_block_px * DROPDOWN_MAX_BLOCK_VB_SHARE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radius_scales_with_roundness_and_coarse_base() {
        assert_eq!(radius_px(1.0, false), 20.0);
        assert_eq!(radius_px(1.0, true), 24.0);
        assert_eq!(radius_px(0.5, false), 10.0);
        assert!(coarse_layout(680.0, false));
        assert!(!coarse_layout(681.0, false));
        assert!(coarse_layout(1200.0, true));
    }

    #[test]
    fn button_minimum_shrinks_with_profile_then_compact() {
        assert_eq!(button_min_inline_px(false, false), 150.0);
        assert_eq!(button_min_inline_px(true, false), 100.0);
        assert_eq!(button_min_inline_px(true, true), 48.0);
        assert_eq!(segment_min_block_px(false), 40.0);
        assert_eq!(segment_min_block_px(true), 48.0);
    }

    #[test]
    fn chevron_flips_when_open() {
        assert_eq!(chevron_transform(false), (-2.0, 45.0));
        assert_eq!(chevron_transform(true), (2.0, 225.0));
    }

    #[test]
    fn other_profile_icons_overlap_by_twelve() {
        assert_eq!(other_profiles_inline_px(0), 0.0);
        assert_eq!(other_profiles_inline_px(1), 22.0);
        assert_eq!(other_profiles_inline_px(3), 42.0);
    }

    #[test]
    fn dropdown_clamps_between_bounds_and_viewport() {
        assert_eq!(dropdown_inline_px(200.0, 1000.0), 340.0);
        assert_eq!(dropdown_inline_px(400.0, 1000.0), 400.0);
        assert_eq!(dropdown_inline_px(600.0, 1000.0), 440.0);
        assert_eq!(dropdown_inline_px(600.0, 360.0), 344.0);
        assert_eq!(dropdown_max_block_px(1000.0), 540.0);
        assert_eq!(dropdown_max_block_px(600.0), 420.0);
    }
}
