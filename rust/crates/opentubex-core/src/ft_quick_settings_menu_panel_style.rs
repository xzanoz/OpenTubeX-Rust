//! The stylesheet geometry of `FtQuickSettingsMenuPanel.css`
//! (`src/renderer/components/FtQuickSettingsMenu/FtQuickSettingsMenuPanel.css`),
//! the quick settings menu: profile header and list, control
//! sections, and menu links, as popup, phone sheet, or preview.
//!
//! Caller boundary: Vue rendering, profile data, control
//! components, and theme custom properties (`--card-bg-color`,
//! `--scrollbar-track-width`, switch/slider tokens, shape
//! corners, motion tokens) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the first control's
//! margin keeps its caption seven pixels below the section
//! heading, and coarse pointers trade grid gap for switch touch
//! padding so visible spacing stays put.

/// Profile header row: 44px auto columns, padding 4px/8px.
/// Summary: gap 12px, columns 40px/1fr/12px, padding 6px/12px,
/// 40px avatar, text gap 2px, small text 12px.
pub const PROFILE_HEADER_AUTO_COLUMN_PX: f64 = 44.0;
pub const PROFILE_HEADER_PADDING_BLOCK_PX: f64 = 4.0;
pub const PROFILE_HEADER_PADDING_INLINE_PX: f64 = 8.0;
pub const PROFILE_SUMMARY_GAP_PX: f64 = 12.0;
pub const PROFILE_AVATAR_PX: f64 = 40.0;
pub const PROFILE_SUMMARY_CHEVRON_PX: f64 = 12.0;
pub const PROFILE_SUMMARY_PADDING_BLOCK_PX: f64 = 6.0;
pub const PROFILE_SUMMARY_PADDING_INLINE_PX: f64 = 12.0;
pub const PROFILE_SUMMARY_TEXT_GAP_PX: f64 = 2.0;
pub const PROFILE_SUMMARY_SMALL_FONT_PX: f64 = 12.0;
/// Round shortcut / header buttons: 36px, phone touch target
/// (48px fallback) in the phone layout.
pub const ROUND_BUTTON_PX: f64 = 36.0;
pub const PHONE_TOUCH_TARGET_FALLBACK_PX: f64 = 48.0;
/// Profile panel header: columns 40px/1fr/40px, padding 6px/8px,
/// title 18px/700 with -0.01em letter spacing.
pub const PROFILE_PANEL_HEADER_PADDING_BLOCK_PX: f64 = 6.0;
pub const PROFILE_PANEL_HEADER_PADDING_INLINE_PX: f64 = 8.0;
pub const PROFILE_PANEL_TITLE_FONT_PX: f64 = 18.0;
pub const PROFILE_PANEL_TITLE_FONT_WEIGHT: u32 = 700;
pub const PROFILE_PANEL_TITLE_LETTER_SPACING_EM: f64 = -0.01;
/// Profile list: gap 2px, padding 4px/8px. Option: gap 12px,
/// columns 40px/1fr/20px, at least 54px tall, padding 7px/12px,
/// name gap 6px clamped to 2 lines, separate icon 0.85em.
pub const PROFILE_LIST_GAP_PX: f64 = 2.0;
pub const PROFILE_LIST_PADDING_BLOCK_PX: f64 = 4.0;
pub const PROFILE_LIST_PADDING_INLINE_PX: f64 = 8.0;
pub const PROFILE_OPTION_GAP_PX: f64 = 12.0;
pub const PROFILE_OPTION_CHECK_PX: f64 = 20.0;
pub const PROFILE_OPTION_MIN_BLOCK_PX: f64 = 54.0;
pub const PROFILE_OPTION_PADDING_BLOCK_PX: f64 = 7.0;
pub const PROFILE_OPTION_PADDING_INLINE_PX: f64 = 12.0;
pub const PROFILE_OPTION_NAME_GAP_PX: f64 = 6.0;
pub const PROFILE_OPTION_NAME_MAX_LINES: u32 = 2;
pub const SEPARATE_PROFILE_ICON_EM: f64 = 0.85;

/// Menu popup: 48px from the top, inline size min(440px,
/// viewport inline minus scrollbar and 20px), block at most
/// viewport block minus 76px and the viewport offset; at or
/// below 680px it hangs 3px past the end and caps at minus
/// 72px. Shadow 16px/40px at 55% plus 3px/10px at 45%.
pub const MENU_INSET_BLOCK_START_PX: f64 = 48.0;
pub const MENU_INLINE_PX: f64 = 440.0;
pub const MENU_INLINE_INSET_PX: f64 = 20.0;
pub const MENU_MAX_BLOCK_INSET_PX: f64 = 76.0;
pub const MENU_MAX_BLOCK_INSET_NARROW_PX: f64 = 72.0;
pub const MENU_INSET_INLINE_END_NARROW_PX: f64 = -3.0;
pub const MENU_NARROW_MAX_WIDTH_PX: f64 = 680.0;
pub const MENU_SHADOW_ALPHA: f64 = 0.55;
pub const MENU_SHADOW_SMALL_ALPHA: f64 = 0.45;
/// Menu enter/leave: translateY(-8px) scale(0.92), opacity 0;
/// reduced motion removes the transition.
pub const MENU_ENTER_TRANSLATE_Y_PX: f64 = -8.0;
pub const MENU_ENTER_SCALE: f64 = 0.92;
/// Preview menu: min(440px, 100%) wide, block at most the
/// container minus 48px.
pub const PREVIEW_MAX_BLOCK_INSET_PX: f64 = 48.0;

/// Menu section: label overhang 7px (9px coarse/narrow), row
/// gap 16px, gaps row/8px, two columns, padding 10px/16px
/// block and 12px inline. Heading 12px/600 uppercase, gap 6px,
/// line height 1.2, icon 14px.
pub const LABEL_OVERHANG_PX: f64 = 7.0;
pub const LABEL_OVERHANG_COARSE_PX: f64 = 9.0;
pub const SECTION_ROW_GAP_PX: f64 = 16.0;
pub const SECTION_COLUMN_GAP_PX: f64 = 8.0;
pub const SECTION_COLUMNS: u32 = 2;
pub const SECTION_PADDING_BLOCK_START_PX: f64 = 10.0;
pub const SECTION_PADDING_BLOCK_END_PX: f64 = 16.0;
pub const SECTION_PADDING_INLINE_PX: f64 = 12.0;
pub const SECTION_HEADING_FONT_PX: f64 = 12.0;
pub const SECTION_HEADING_FONT_WEIGHT: u32 = 600;
pub const SECTION_HEADING_GAP_PX: f64 = 6.0;
pub const SECTION_HEADING_LINE_HEIGHT: f64 = 1.2;
pub const SECTION_HEADING_ICON_PX: f64 = 14.0;
/// First caption sits seven pixels below its heading: margin
/// 7px minus the row gap.
pub const FIRST_CAPTION_OFFSET_PX: f64 = 7.0;
/// Paired controls share a row until 400px, where each spans
/// the full row; phone sections are single column.
pub const PAIRED_FULL_MAX_WIDTH_PX: f64 = 400.0;

/// Quick select indicator space: 0 without indicators, else 8px
/// plus tooltip/sync/reset spaces, 14px base when both synced
/// and changed indicators show. Sync/reset spaces are 1em each
/// when their indicator shows.
pub const SELECT_INDICATOR_BASE_PX: f64 = 8.0;
pub const SELECT_INDICATOR_BASE_BOTH_PX: f64 = 14.0;
pub const SELECT_INDICATOR_SPACE_EM: f64 = 1.0;
/// Slider row gap 2px for native hit testing; input height
/// 36px, 48px coarse/narrow, phone touch target on phones.
/// Grouped sliders: input 24px, track 8px, handle 20px, gap
/// 3px, stop 2px; coarse/narrow and phone: track 16px, handle
/// 44px, gap 6px, stop 4px.
pub const SLIDER_ROW_GAP_PX: f64 = 2.0;
pub const SLIDER_INPUT_PX: f64 = 36.0;
pub const SLIDER_INPUT_COARSE_PX: f64 = 48.0;
pub const SLIDER_GROUP_INPUT_PX: f64 = 24.0;
pub const SLIDER_GROUP_TRACK_PX: f64 = 8.0;
pub const SLIDER_GROUP_HANDLE_PX: f64 = 20.0;
pub const SLIDER_GROUP_HANDLE_GAP_PX: f64 = 3.0;
pub const SLIDER_GROUP_STOP_PX: f64 = 2.0;
pub const SLIDER_COARSE_TRACK_PX: f64 = 16.0;
pub const SLIDER_COARSE_HANDLE_PX: f64 = 44.0;
pub const SLIDER_COARSE_HANDLE_GAP_PX: f64 = 6.0;
pub const SLIDER_COARSE_STOP_PX: f64 = 4.0;
pub const SLIDER_GROUP_GAP_PX: f64 = 8.0;
/// Switches align their visible track (built-in 6px inset) and
/// pad their label 6px block; mouse-only switches drop that
/// padding and shrink to the track height.
pub const SWITCH_ALIGN_MARGIN_INLINE_START_PX: f64 = -6.0;
pub const SWITCH_LABEL_PADDING_BLOCK_PX: f64 = 6.0;
/// Coarse row gap floor and touch block floor.
pub const COARSE_ROW_GAP_MIN_PX: f64 = 16.0;
pub const COARSE_TOUCH_MIN_PX: f64 = 48.0;

/// Menu links: padding 4px/8px; buttons gap 14px, columns
/// 20px/1fr/12px, at least 40px tall, padding 6px/12px.
/// Row hover mixes 16% primary into the card background.
pub const MENU_LINKS_PADDING_BLOCK_PX: f64 = 4.0;
pub const MENU_LINKS_PADDING_INLINE_PX: f64 = 8.0;
pub const MENU_LINK_GAP_PX: f64 = 14.0;
pub const MENU_LINK_ICON_PX: f64 = 20.0;
pub const MENU_LINK_ARROW_PX: f64 = 12.0;
pub const MENU_LINK_MIN_BLOCK_PX: f64 = 40.0;
pub const MENU_LINK_PADDING_BLOCK_PX: f64 = 6.0;
pub const MENU_LINK_PADDING_INLINE_PX: f64 = 12.0;
pub const ROW_HOVER_MIX: f64 = 0.16;
/// Phone header shortcut icon size.
pub const PHONE_HEADER_ICON_FONT_PX: f64 = 20.0;

/// Menu inline size for a viewport inline size and scrollbar
/// track width.
pub fn menu_inline_px(viewport_inline_px: f64, scrollbar_track_px: f64) -> f64 {
    MENU_INLINE_PX.min(viewport_inline_px - scrollbar_track_px - MENU_INLINE_INSET_PX)
}

/// Menu maximum block size; narrow viewports cap 4px taller.
pub fn menu_max_block_px(
    viewport_block_px: f64,
    viewport_offset_px: f64,
    viewport_width_px: f64,
) -> f64 {
    let inset = if viewport_width_px <= MENU_NARROW_MAX_WIDTH_PX {
        MENU_MAX_BLOCK_INSET_NARROW_PX
    } else {
        MENU_MAX_BLOCK_INSET_PX
    };
    viewport_block_px - inset - viewport_offset_px
}

/// Floating label overhang for the pointer/viewport combination.
pub fn label_overhang_px(viewport_width_px: f64, any_pointer_coarse: bool) -> f64 {
    if any_pointer_coarse || viewport_width_px <= MENU_NARROW_MAX_WIDTH_PX {
        LABEL_OVERHANG_COARSE_PX
    } else {
        LABEL_OVERHANG_PX
    }
}

/// First control margin-block-start: seven pixels below the
/// heading once the row gap is counted.
pub fn first_control_margin_block_start_px(row_gap_px: f64) -> f64 {
    FIRST_CAPTION_OFFSET_PX - row_gap_px
}

/// Whether paired controls each span the full row.
pub fn paired_full_width(viewport_width_px: f64, phone: bool) -> bool {
    phone || viewport_width_px <= PAIRED_FULL_MAX_WIDTH_PX
}

/// Quick select indicator space from its indicator spaces (px;
/// callers resolve the 1em sync/reset spaces).
pub fn select_indicator_space_px(
    has_indicators: bool,
    synced: bool,
    changed: bool,
    tooltip_px: f64,
    sync_px: f64,
    reset_px: f64,
) -> f64 {
    if !has_indicators {
        0.0
    } else {
        let base = if synced && changed {
            SELECT_INDICATOR_BASE_BOTH_PX
        } else {
            SELECT_INDICATOR_BASE_PX
        };
        base + tooltip_px + sync_px + reset_px
    }
}

/// Coarse-pointer section row gap: room for both switches'
/// invisible touch padding, at least 16px.
pub fn coarse_row_gap_px(switch_touch_height_px: f64, switch_track_height_px: f64) -> f64 {
    COARSE_ROW_GAP_MIN_PX
        .max(COARSE_TOUCH_MIN_PX.max(switch_touch_height_px) - switch_track_height_px)
}

/// Coarse switch label padding (and negative container margin):
/// half the touch height beyond the track.
pub fn coarse_switch_padding_px(switch_touch_height_px: f64, switch_track_height_px: f64) -> f64 {
    (COARSE_TOUCH_MIN_PX.max(switch_touch_height_px) - switch_track_height_px) / 2.0
}

/// Slider control margin-block-end: count the visible handle
/// while keeping the input below its caption, at least -8px.
pub fn slider_margin_block_end_px(handle_height_px: f64, input_height_px: f64) -> f64 {
    ((handle_height_px - input_height_px) / 2.0).max(-8.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_size_caps_at_440_and_viewport() {
        assert_eq!(menu_inline_px(1200.0, 15.0), 440.0);
        assert_eq!(menu_inline_px(400.0, 15.0), 365.0);
        assert_eq!(menu_max_block_px(900.0, 0.0, 1200.0), 824.0);
        assert_eq!(menu_max_block_px(900.0, 0.0, 680.0), 828.0);
        assert_eq!(menu_max_block_px(900.0, 24.0, 1200.0), 800.0);
    }

    #[test]
    fn overhang_and_first_caption() {
        assert_eq!(label_overhang_px(1200.0, false), 7.0);
        assert_eq!(label_overhang_px(680.0, false), 9.0);
        assert_eq!(label_overhang_px(1200.0, true), 9.0);
        assert_eq!(first_control_margin_block_start_px(16.0), -9.0);
        assert!(paired_full_width(400.0, false));
        assert!(!paired_full_width(401.0, false));
        assert!(paired_full_width(1200.0, true));
    }

    #[test]
    fn select_indicator_space_grows_with_indicators() {
        assert_eq!(
            select_indicator_space_px(false, true, true, 20.0, 16.0, 16.0),
            0.0
        );
        assert_eq!(
            select_indicator_space_px(true, false, false, 20.0, 0.0, 0.0),
            28.0
        );
        assert_eq!(
            select_indicator_space_px(true, true, true, 20.0, 16.0, 16.0),
            66.0
        );
    }

    #[test]
    fn coarse_switch_spacing_keeps_touch_targets() {
        // Phone switch tokens: touch 48, track 32.
        assert_eq!(coarse_row_gap_px(48.0, 32.0), 16.0);
        assert_eq!(coarse_switch_padding_px(48.0, 32.0), 8.0);
        // Desktop tokens under a coarse pointer: touch 36, track 24.
        assert_eq!(coarse_row_gap_px(36.0, 24.0), 24.0);
        assert_eq!(coarse_switch_padding_px(36.0, 24.0), 12.0);
    }

    #[test]
    fn slider_margin_counts_the_handle() {
        assert_eq!(slider_margin_block_end_px(20.0, 36.0), -8.0);
        assert_eq!(slider_margin_block_end_px(44.0, 48.0), -2.0);
        assert_eq!(slider_margin_block_end_px(44.0, 36.0), 4.0);
    }
}
