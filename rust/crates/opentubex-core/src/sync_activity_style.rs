//! The stylesheet geometry of `SyncActivity.css`
//! (`src/renderer/components/Settings/Sync/SyncActivity.css`),
//! the sync activity card with its segmented entry list.
//!
//! Caller boundary: Vue rendering, activity entries, expanded
//! or stacked state, theme custom properties, the scrollbar
//! track width, and scrolling stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the expanded scroller
//! reaches through the card padding so its scrollbar sits at the
//! edge; the title icon hides at container widths up to and
//! including 26rem while the whole activity icon hides at
//! viewport widths up to and including 480px; the preview mask
//! fades the last 3rem but disappears entirely on focus-within;
//! and the disclosure radius is half its 44px minimum height
//! times `--ui-roundness`, not full, so the press morph to the
//! medium token is smooth.

/// Card padding in rem, and its value at widths up to 700px.
pub const CARD_PADDING_REM: f64 = 1.25;
pub const CARD_PADDING_NARROW_REM: f64 = 1.0;
pub const NARROW_BREAKPOINT_PX: f64 = 700.0;
/// Card max inline size in rem.
pub const CARD_MAX_REM: f64 = 64.0;
/// Header gap and end margin in rem.
pub const HEADER_GAP_REM: f64 = 0.5;
pub const HEADER_MARGIN_END_REM: f64 = 1.25;
/// Container width at or below which the title icon hides.
pub const TITLE_ICON_CONTAINER_REM: f64 = 26.0;
/// Viewport width at or below which the activity icon hides.
pub const ICON_BREAKPOINT_PX: f64 = 480.0;
/// Scroller end margin; expanded max block size
/// `min(24rem, 50vb)`.
pub const SCROLLER_MARGIN_END_REM: f64 = 1.0;
pub const EXPANDED_MAX_REM: f64 = 24.0;
pub const EXPANDED_MAX_VB: f64 = 0.50;
/// Extra end padding beyond the scrollbar track when expanded.
pub const EXPANDED_SCROLLBAR_EXTRA_REM: f64 = 0.5;
/// Segmented list gap in px.
pub const LIST_GAP_PX: f64 = 2.0;
/// Entry gaps (block, inline) and paddings in rem.
pub const ENTRY_GAP_REM: (f64, f64) = (0.125, 1.0);
pub const ENTRY_PADDING_BLOCK_REM: f64 = 0.875;
pub const ENTRY_PADDING_INLINE_REM: (f64, f64) = (1.0, 1.25);
/// Entry focus outline width and offset in px (inset).
pub const ENTRY_OUTLINE_PX: f64 = 2.0;
pub const ENTRY_OUTLINE_OFFSET_PX: f64 = -2.0;
/// Entry icon square, font size, and primary mix share.
pub const ENTRY_ICON_REM: f64 = 2.5;
pub const ENTRY_ICON_FONT_REM: f64 = 1.125;
pub const PRIMARY_MIX: f64 = 0.16;
/// Disclosure hover primary mix share.
pub const DISCLOSURE_HOVER_MIX: f64 = 0.26;
/// Preview mask fade length in rem.
pub const PREVIEW_FADE_REM: f64 = 3.0;
/// Disclosure minimum block size, radius base, paddings, gap,
/// font weight, and outline width/offset.
pub const DISCLOSURE_MIN_BLOCK_PX: f64 = 44.0;
pub const DISCLOSURE_RADIUS_BASE_PX: f64 = 22.0;
pub const DISCLOSURE_PADDING_BLOCK_REM: f64 = 0.625;
pub const DISCLOSURE_PADDING_INLINE_REM: (f64, f64) = (1.5, 1.25);
pub const DISCLOSURE_GAP_REM: f64 = 0.5;
pub const DISCLOSURE_FONT_WEIGHT: u32 = 500;
pub const DISCLOSURE_OUTLINE_PX: f64 = 2.0;
pub const DISCLOSURE_OUTLINE_OFFSET_PX: f64 = 2.0;
/// Entry text line height; time font size in rem.
pub const ENTRY_LINE_HEIGHT: f64 = 1.4;
pub const TIME_FONT_REM: f64 = 0.8125;
/// Title gap; heading font size and weight.
pub const TITLE_GAP_REM: f64 = 0.875;
pub const HEADING_FONT_REM: f64 = 1.25;
pub const HEADING_WEIGHT: u32 = 600;
/// Activity icon square and font size in rem.
pub const ICON_REM: f64 = 2.75;
pub const ICON_FONT_REM: f64 = 1.25;
/// Setting link underline offset in em, outline offset in px.
pub const SETTING_UNDERLINE_OFFSET_EM: f64 = 0.15;
pub const SETTING_OUTLINE_OFFSET_PX: f64 = 3.0;
/// Header action button minimum square in px.
pub const ACTION_MIN_PX: f64 = 44.0;

/// `--sync-activity-padding` for a viewport width: 1rem at
/// widths up to and including 700px, otherwise 1.25rem.
pub fn card_padding_rem(viewport_width_px: f64) -> f64 {
    if viewport_width_px <= NARROW_BREAKPOINT_PX {
        CARD_PADDING_NARROW_REM
    } else {
        CARD_PADDING_REM
    }
}

/// Card inline size: container capped at 64rem.
pub fn card_inline_rem(container_rem: f64) -> f64 {
    container_rem.min(CARD_MAX_REM)
}

/// Header grid columns: three, or two when stacked (the clear
/// button then spans the full second row).
pub fn header_columns(stacked: bool) -> u32 {
    if stacked {
        2
    } else {
        3
    }
}

/// Clear button placement when stacked: column `1 / -1`, row 2.
/// `None` when not stacked, where it flows in the header grid.
pub fn stacked_clear_placement(stacked: bool) -> Option<(&'static str, u32)> {
    if stacked {
        Some(("1 / -1", 2))
    } else {
        None
    }
}

/// Whether the title's icon shows at a container inline size:
/// hidden at or below 26rem.
pub fn title_icon_shown(container_rem: f64) -> bool {
    container_rem > TITLE_ICON_CONTAINER_REM
}

/// Whether the activity icon shows at a viewport width: hidden
/// at or below 480px.
pub fn activity_icon_shown(viewport_width_px: f64) -> bool {
    viewport_width_px > ICON_BREAKPOINT_PX
}

/// Expanded scroller max block size: `min(24rem, 50vb)`, with
/// the viewport block size given in rem.
pub fn expanded_max_block_rem(viewport_block_rem: f64) -> f64 {
    EXPANDED_MAX_REM.min(EXPANDED_MAX_VB * viewport_block_rem)
}

/// Expanded scroller end margin: negative card padding.
pub fn expanded_margin_inline_end_rem(viewport_width_px: f64) -> f64 {
    -card_padding_rem(viewport_width_px)
}

/// Expanded scroller end padding: the larger of the card
/// padding or the scrollbar track plus 0.5rem.
pub fn expanded_padding_inline_end_rem(viewport_width_px: f64, scrollbar_track_rem: f64) -> f64 {
    card_padding_rem(viewport_width_px).max(scrollbar_track_rem + EXPANDED_SCROLLBAR_EXTRA_REM)
}

/// Corner radius token for an entry corner: large-increased on
/// the outer corners of the first/last entries, extra-small
/// elsewhere. A single entry is both first and last.
pub fn entry_radius_token(is_first: bool, is_last: bool, is_start_corner: bool) -> &'static str {
    let outer = (is_first && is_start_corner) || (is_last && !is_start_corner);
    if outer {
        "--shape-corner-large-increased"
    } else {
        "--shape-corner-extra-small"
    }
}

/// Block size of the entry list: rows plus 2px gaps, in px.
pub fn list_block_px(count: u32, row_block_px: f64) -> f64 {
    if count == 0 {
        0.0
    } else {
        count as f64 * row_block_px + (count - 1) as f64 * LIST_GAP_PX
    }
}

/// Preview mask fade start: height minus 3rem, or `None` when
/// focus-within removes the mask entirely.
pub fn preview_fade_start_rem(height_rem: f64, focus_within: bool) -> Option<f64> {
    if focus_within {
        None
    } else {
        Some(height_rem - PREVIEW_FADE_REM)
    }
}

/// Disclosure background primary mix: 26% on hover, else 16%.
pub fn disclosure_primary_mix(hover: bool) -> f64 {
    if hover {
        DISCLOSURE_HOVER_MIX
    } else {
        PRIMARY_MIX
    }
}

/// Disclosure radius in px: 22px times `--ui-roundness`, or the
/// medium token while active, returned as `None` for the token.
pub fn disclosure_radius_px(active: bool, ui_roundness: f64) -> Option<f64> {
    if active {
        None
    } else {
        Some(DISCLOSURE_RADIUS_BASE_PX * ui_roundness)
    }
}

/// Disclosure icon rotation in degrees: 180 when expanded.
pub fn disclosure_icon_rotation_deg(expanded: bool) -> f64 {
    if expanded {
        180.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding_shrinks_at_700_inclusive() {
        assert_eq!(card_padding_rem(701.0), 1.25);
        assert_eq!(card_padding_rem(700.0), 1.0);
        assert_eq!(card_inline_rem(80.0), 64.0);
        assert_eq!(card_inline_rem(40.0), 40.0);
    }

    #[test]
    fn header_stacks_the_clear_button() {
        assert_eq!(header_columns(false), 3);
        assert_eq!(header_columns(true), 2);
        assert_eq!(stacked_clear_placement(true), Some(("1 / -1", 2)));
        assert_eq!(stacked_clear_placement(false), None);
    }

    #[test]
    fn icons_hide_at_their_own_breakpoints() {
        assert!(!title_icon_shown(26.0));
        assert!(title_icon_shown(26.5));
        assert!(!activity_icon_shown(480.0));
        assert!(activity_icon_shown(481.0));
    }

    #[test]
    fn expanded_scroller_reaches_the_card_edge() {
        assert_eq!(expanded_max_block_rem(60.0), 24.0);
        assert_eq!(expanded_max_block_rem(30.0), 15.0);
        assert_eq!(expanded_margin_inline_end_rem(800.0), -1.25);
        assert_eq!(expanded_margin_inline_end_rem(700.0), -1.0);
        assert_eq!(expanded_padding_inline_end_rem(800.0, 0.5), 1.25);
        assert_eq!(expanded_padding_inline_end_rem(800.0, 1.0), 1.5);
    }

    #[test]
    fn segmented_corners_are_large_only_outside() {
        assert_eq!(
            entry_radius_token(true, false, true),
            "--shape-corner-large-increased"
        );
        assert_eq!(
            entry_radius_token(true, false, false),
            "--shape-corner-extra-small"
        );
        assert_eq!(
            entry_radius_token(false, true, false),
            "--shape-corner-large-increased"
        );
        assert_eq!(
            entry_radius_token(true, true, true),
            "--shape-corner-large-increased"
        );
        assert_eq!(
            entry_radius_token(true, true, false),
            "--shape-corner-large-increased"
        );
        assert_eq!(list_block_px(3, 60.0), 184.0);
        assert_eq!(list_block_px(0, 60.0), 0.0);
    }

    #[test]
    fn preview_and_disclosure_states() {
        assert_eq!(preview_fade_start_rem(10.0, false), Some(7.0));
        assert_eq!(preview_fade_start_rem(10.0, true), None);
        assert_eq!(disclosure_primary_mix(false), 0.16);
        assert_eq!(disclosure_primary_mix(true), 0.26);
        assert_eq!(disclosure_radius_px(false, 1.0), Some(22.0));
        assert_eq!(disclosure_radius_px(false, 0.5), Some(11.0));
        assert_eq!(disclosure_radius_px(true, 1.0), None);
        assert_eq!(disclosure_icon_rotation_deg(true), 180.0);
        assert_eq!(disclosure_icon_rotation_deg(false), 0.0);
    }
}
