//! The stylesheet geometry of `TvNavRail.css`
//! (`src/renderer/components/TvNavRail/TvNavRail.css`), the TV
//! navigation rail collapsed to its icons.
//!
//! Caller boundary: Vue rendering, destinations and current-page
//! state, safe-area and `--tv-nav-rail-width` values, theme
//! custom properties, and focus/hover state stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: the rail is
//! fixed, so widening moves nothing else; labels are present but
//! opacity 0 while collapsed; item focus fills the item instead
//! of an outline the rail would clip, while the profile trigger
//! keeps a 3px outline; and the profile item is excluded from
//! both the focus-fill and hover rules, getting its fill from
//! `:has(:focus-visible)` instead.

/// Stacking order of the fixed rail.
pub const Z_INDEX: i32 = 8;
/// Gap between the rail's destination block and its bottom block.
pub const RAIL_GAP_PX: f64 = 16.0;
/// Extra inline size while focus-within or hovered.
pub const EXPANDED_EXTRA_PX: f64 = 176.0;
/// Padding added to top/bottom safe-area insets.
pub const PADDING_BLOCK_EXTRA_PX: f64 = 8.0;
/// Inline padding: safe-area start + 12px, then 12px.
pub const PADDING_INLINE_PX: f64 = 12.0;
/// Expanded shadow: `0 0 48px 24px rgb(0 0 0 / 45%)`.
pub const EXPANDED_SHADOW_BLUR_PX: f64 = 48.0;
pub const EXPANDED_SHADOW_SPREAD_PX: f64 = 24.0;
pub const EXPANDED_SHADOW_ALPHA: f64 = 0.45;
/// Item minimum block size, gap, and inline padding.
pub const ITEM_MIN_BLOCK_PX: f64 = 42.0;
pub const ITEM_GAP_PX: f64 = 16.0;
pub const ITEM_PADDING_INLINE_PX: f64 = 12.0;
/// Item font size in rem.
pub const ITEM_FONT_REM: f64 = 1.05;
/// Icon and thumbnail square size.
pub const ICON_PX: f64 = 24.0;
/// Divider block margin and border width.
pub const DIVIDER_MARGIN_BLOCK_PX: f64 = 6.0;
pub const DIVIDER_BORDER_PX: f64 = 1.0;
/// Profile item gap, inline padding, and trigger square size.
pub const PROFILE_GAP_PX: f64 = 8.0;
pub const PROFILE_PADDING_INLINE_PX: f64 = 4.0;
pub const PROFILE_TRIGGER_PX: f64 = 40.0;
/// Profile trigger focus outline width, offset 0.
pub const PROFILE_OUTLINE_PX: f64 = 3.0;
/// Item radius fallback when `--shape-corner-full` is unset.
pub const ITEM_RADIUS_FALLBACK_PX: f64 = 24.0;

/// Whether the rail is expanded: focus-within or hovered.
pub fn expanded(focus_within: bool, hover: bool) -> bool {
    focus_within || hover
}

/// Rail inline size for a collapsed width (`--tv-nav-rail-width`).
pub fn rail_inline_px(collapsed_px: f64, focus_within: bool, hover: bool) -> f64 {
    if expanded(focus_within, hover) {
        collapsed_px + EXPANDED_EXTRA_PX
    } else {
        collapsed_px
    }
}

/// Rail block padding: top inset + 8px, bottom inset + 8px.
pub fn padding_block_px(safe_area_top_px: f64, safe_area_bottom_px: f64) -> (f64, f64) {
    (
        safe_area_top_px + PADDING_BLOCK_EXTRA_PX,
        safe_area_bottom_px + PADDING_BLOCK_EXTRA_PX,
    )
}

/// Rail inline padding: safe-area start + 12px, then 12px.
pub fn padding_inline_px(safe_area_inline_start_px: f64) -> (f64, f64) {
    (
        safe_area_inline_start_px + PADDING_INLINE_PX,
        PADDING_INLINE_PX,
    )
}

/// Label opacity: hidden while collapsed, full while expanded.
pub fn label_opacity(focus_within: bool, hover: bool) -> f64 {
    if expanded(focus_within, hover) {
        1.0
    } else {
        0.0
    }
}

/// Content inline size inside the rail for a given rail width.
pub fn content_inline_px(rail_px: f64, safe_area_inline_start_px: f64) -> f64 {
    let (start, end) = padding_inline_px(safe_area_inline_start_px);
    rail_px - start - end
}

/// Item content inline size: item width minus both paddings.
pub fn item_content_inline_px(item_px: f64) -> f64 {
    item_px - 2.0 * ITEM_PADDING_INLINE_PX
}

/// Whether an item is current: any of the three markers.
pub fn is_current(tv_nav_current: bool, active_class: bool, aria_current_page: bool) -> bool {
    tv_nav_current || active_class || aria_current_page
}

/// Item background token by state. Focus-visible fills a
/// non-profile item with the primary color; hover (not profile,
/// not focus-visible) uses the side-nav hover color; a profile
/// item containing focus-visible also fills with primary.
pub fn item_background_token(
    is_profile: bool,
    focus_visible: bool,
    hover: bool,
    contains_focus_visible: bool,
) -> Option<&'static str> {
    if is_profile {
        if contains_focus_visible {
            Some("--primary-color")
        } else {
            None
        }
    } else if focus_visible {
        Some("--primary-color")
    } else if hover {
        Some("--side-nav-hover-color")
    } else {
        None
    }
}

/// Item text color token by state, mirroring the background
/// rules; current items use primary text, others secondary.
pub fn item_color_token(
    is_profile: bool,
    focus_visible: bool,
    hover: bool,
    contains_focus_visible: bool,
    current: bool,
) -> &'static str {
    if is_profile {
        if contains_focus_visible {
            "--text-with-main-color"
        } else if current {
            "--primary-text-color"
        } else {
            "--secondary-text-color"
        }
    } else if focus_visible {
        "--text-with-main-color"
    } else if hover {
        "--side-nav-hover-text-color"
    } else if current {
        "--primary-text-color"
    } else {
        "--secondary-text-color"
    }
}

/// Icon color: primary on a current item, inherited on a
/// focus-filled item, otherwise the item's own color.
pub fn icon_color_token(current: bool, focus_visible: bool, is_profile: bool) -> &'static str {
    if focus_visible && !is_profile {
        "inherit"
    } else if current {
        "--primary-color"
    } else {
        "inherit"
    }
}

/// Cursor: default on the profile item, pointer elsewhere.
pub fn item_cursor(is_profile: bool) -> &'static str {
    if is_profile {
        "default"
    } else {
        "pointer"
    }
}

/// Whether transitions run: none under reduced motion (rail and
/// label), otherwise the motion tokens apply.
pub fn transitions_enabled(reduced_motion: bool) -> bool {
    !reduced_motion
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rail_widens_on_focus_or_hover_only() {
        assert_eq!(rail_inline_px(72.0, false, false), 72.0);
        assert_eq!(rail_inline_px(72.0, true, false), 248.0);
        assert_eq!(rail_inline_px(72.0, false, true), 248.0);
        assert_eq!(label_opacity(false, false), 0.0);
        assert_eq!(label_opacity(true, false), 1.0);
    }

    #[test]
    fn padding_adds_safe_area_insets() {
        assert_eq!(padding_block_px(0.0, 0.0), (8.0, 8.0));
        assert_eq!(padding_block_px(20.0, 10.0), (28.0, 18.0));
        assert_eq!(padding_inline_px(0.0), (12.0, 12.0));
        assert_eq!(padding_inline_px(48.0), (60.0, 12.0));
        assert_eq!(content_inline_px(248.0, 0.0), 224.0);
        assert_eq!(item_content_inline_px(224.0), 200.0);
    }

    #[test]
    fn current_accepts_any_marker() {
        assert!(is_current(true, false, false));
        assert!(is_current(false, true, false));
        assert!(is_current(false, false, true));
        assert!(!is_current(false, false, false));
    }

    #[test]
    fn focus_fill_beats_hover_and_skips_profile() {
        assert_eq!(
            item_background_token(false, true, true, false),
            Some("--primary-color")
        );
        assert_eq!(
            item_background_token(false, false, true, false),
            Some("--side-nav-hover-color")
        );
        assert_eq!(item_background_token(false, false, false, false), None);
        assert_eq!(item_background_token(true, true, true, false), None);
        assert_eq!(
            item_background_token(true, false, false, true),
            Some("--primary-color")
        );
    }

    #[test]
    fn colors_follow_state() {
        assert_eq!(
            item_color_token(false, true, false, false, false),
            "--text-with-main-color"
        );
        assert_eq!(
            item_color_token(false, false, true, false, true),
            "--side-nav-hover-text-color"
        );
        assert_eq!(
            item_color_token(false, false, false, false, true),
            "--primary-text-color"
        );
        assert_eq!(
            item_color_token(false, false, false, false, false),
            "--secondary-text-color"
        );
        assert_eq!(icon_color_token(true, false, false), "--primary-color");
        assert_eq!(icon_color_token(true, true, false), "inherit");
    }

    #[test]
    fn profile_and_motion_quirks() {
        assert_eq!(item_cursor(true), "default");
        assert_eq!(item_cursor(false), "pointer");
        assert!(!transitions_enabled(true));
        assert!(transitions_enabled(false));
        assert_eq!(PROFILE_TRIGGER_PX, 40.0);
        assert_eq!(ITEM_MIN_BLOCK_PX, 42.0);
        assert_eq!(Z_INDEX, 8);
    }
}
