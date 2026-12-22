//! The stylesheet geometry of `WatchVideoLiveChat.css`
//! (`src/renderer/components/WatchVideoLiveChat/WatchVideoLiveChat.css`),
//! the live chat card, its fullscreen dock, Super Chat chips and
//! opened donation, message list fade, and settings menu.
//!
//! Caller boundary: Vue rendering, the messages and Super Chat data,
//! scroll state and the classes it toggles, overlay scrollbars, and
//! the theme custom properties (`--ui-density`, `--ui-roundness`,
//! `--primary-color`, `--accent-color`, `--shape-corner-*`,
//! `--scrollbar-track-width`, motion tokens) stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: the opened
//! donation bleeds 16px into the card padding on both sides, the
//! message list reaches through the card padding so its scrollbar
//! sits at the card edge while a solid mask strip keeps that
//! scrollbar sharp, channel names use physical padding so the gap
//! stays on the UI side when name and message directions differ,
//! and the Super Chat chip radius is half its height scaled by
//! roundness so the press morph stays smooth.

/// Card padding in the error state, and the base of the card's
/// inline padding before density scaling.
pub const CARD_PADDING_PX: f64 = 16.0;
/// Fullscreen dock content padding, block start and end; the
/// inline padding is fixed at 16px there, unscaled by density.
pub const FULLSCREEN_PADDING_BLOCK_START_PX: f64 = 12.0;
pub const FULLSCREEN_PADDING_BLOCK_END_PX: f64 = 16.0;
/// Skeleton padding in the fullscreen dock, block start and end.
pub const SKELETON_PADDING_BLOCK_START_PX: f64 = 6.0;
pub const SKELETON_PADDING_BLOCK_END_PX: f64 = 12.0;
/// Each skeleton message's flex basis and minimum block size.
pub const SKELETON_MESSAGE_MIN_BLOCK_PX: f64 = 25.0;

/// Dock header block size, its inline padding start and end, and
/// the divider under it.
pub const DOCK_HEADER_BLOCK_PX: f64 = 52.0;
pub const DOCK_HEADER_PADDING_INLINE_START_PX: f64 = 16.0;
pub const DOCK_HEADER_PADDING_INLINE_END_PX: f64 = 8.0;
pub const DOCK_HEADER_DIVIDER_PX: f64 = 1.0;
/// Header title gap and font size, and the title icon's size.
pub const DOCK_TITLE_GAP_PX: f64 = 10.0;
pub const DOCK_TITLE_FONT_PX: f64 = 18.0;
pub const DOCK_TITLE_ICON_PX: f64 = 18.0;
/// Watching-count offset and font size.
pub const WATCHING_COUNT_OFFSET_PX: f64 = 5.0;
pub const WATCHING_COUNT_FONT_PX: f64 = 15.0;
/// Dock action button size, the gap between actions, and the
/// hover, focus, and active background alpha.
pub const DOCK_ACTION_PX: f64 = 36.0;
pub const DOCK_ACTIONS_GAP_PX: f64 = 4.0;
pub const DOCK_ACTION_ACTIVE_ALPHA: f64 = 0.20;

/// Emoji inline margin on each side.
pub const EMOJI_MARGIN_INLINE_PX: f64 = 2.0;

/// Super Chat chip row block size and its end margin.
pub const SUPER_CHAT_ROW_BLOCK_PX: f64 = 38.0;
pub const SUPER_CHAT_ROW_MARGIN_BLOCK_END_PX: f64 = 8.0;
/// Chip block size, inline padding start and end, inline margin,
/// and inner gap.
pub const SUPER_CHAT_CHIP_BLOCK_PX: f64 = 30.0;
pub const SUPER_CHAT_CHIP_PADDING_INLINE_START_PX: f64 = 3.0;
pub const SUPER_CHAT_CHIP_PADDING_INLINE_END_PX: f64 = 10.0;
pub const SUPER_CHAT_CHIP_MARGIN_INLINE_PX: f64 = 2.0;
pub const SUPER_CHAT_CHIP_GAP_PX: f64 = 6.0;
/// Channel thumbnail size in a message, and inside a chip.
pub const CHANNEL_THUMBNAIL_PX: f64 = 25.0;
pub const SUPER_CHAT_THUMBNAIL_PX: f64 = 24.0;
/// Channel name end padding and timestamp end margin.
pub const CHANNEL_NAME_PADDING_PX: f64 = 5.0;
pub const TIMESTAMP_MARGIN_INLINE_END_PX: f64 = 5.0;
/// Owner name extra margin and inline padding, and its block
/// padding.
pub const OWNER_MARGIN_PX: f64 = 2.0;
pub const OWNER_PADDING_INLINE_PX: f64 = 5.0;
pub const OWNER_PADDING_BLOCK_PX: f64 = 1.0;
/// Badge image size.
pub const BADGE_PX: f64 = 14.0;

/// Opened donation scrim bleed into the padding, its block
/// padding, and the extra end bleed plus padding that reaches the
/// card or dock bottom padding.
pub const OPENED_BLEED_INLINE_PX: f64 = 16.0;
pub const OPENED_PADDING_BLOCK_PX: f64 = 12.0;
pub const OPENED_BLEED_BLOCK_END_PX: f64 = 16.0;
pub const OPENED_PADDING_BLOCK_END_PX: f64 = 28.0;
/// Scrim background alpha.
pub const OPENED_SCRIM_ALPHA: f64 = 0.70;
/// The donation card's inline share and margins outside the
/// opened state, and its block margin.
pub const DONATION_INLINE_SHARE: f64 = 0.90;
pub const DONATION_MARGIN_INLINE_SHARE: f64 = 0.05;
pub const DONATION_MARGIN_BLOCK_PX: f64 = 10.0;
/// Donation header grid gaps, padding, and thumbnail size.
pub const DONATION_HEADER_GAP_BLOCK_PX: f64 = 2.0;
pub const DONATION_HEADER_GAP_INLINE_PX: f64 = 10.0;
pub const DONATION_HEADER_PADDING_BLOCK_PX: f64 = 8.0;
pub const DONATION_HEADER_PADDING_INLINE_PX: f64 = 10.0;
pub const DONATION_THUMBNAIL_PX: f64 = 36.0;
/// Author and amount opacity over the donation header.
pub const DONATION_HEADER_TEXT_OPACITY: f64 = 0.85;
/// Donation body padding, block start and end and inline.
pub const DONATION_BODY_PADDING_BLOCK_START_PX: f64 = 8.0;
pub const DONATION_BODY_PADDING_BLOCK_END_PX: f64 = 10.0;
pub const DONATION_BODY_PADDING_INLINE_PX: f64 = 10.0;
/// A donation in the message list: block margin, no padding.
pub const DONATION_LIST_MARGIN_BLOCK_PX: f64 = 8.0;

/// Message row block padding start and end, and the gap between
/// the avatar column and the text column.
pub const COMMENT_PADDING_BLOCK_START_PX: f64 = 5.0;
pub const COMMENT_PADDING_BLOCK_END_PX: f64 = 7.0;
pub const COMMENT_GAP_PX: f64 = 5.0;
/// Message text block margins and font size.
pub const CHAT_CONTENT_MARGIN_BLOCK_START_PX: f64 = 5.0;
pub const CHAT_CONTENT_MARGIN_BLOCK_END_PX: f64 = 2.0;
pub const CHAT_CONTENT_FONT_PX: f64 = 12.0;
/// Member and moderator name colors.
pub const MEMBER_COLOR: &str = "#4caf50";
pub const MODERATOR_COLOR: &str = "#2196f3";

/// Message list fade size at the block edges.
pub const FADE_SIZE_PX: f64 = 16.0;
/// Fullscreen scrollbar thumb alphas, resting and hovered.
pub const FULLSCREEN_SCROLLBAR_ALPHA: f64 = 0.45;
pub const FULLSCREEN_SCROLLBAR_HOVER_ALPHA: f64 = 0.65;

/// Sidebar card block size when no resize size is set.
pub const SIDEBAR_FALLBACK_BLOCK_PX: f64 = 500.0;

/// Scroll-to-bottom button size, its inline-start share, end
/// offset, and icon font size and offset.
pub const SCROLL_BUTTON_PX: f64 = 35.0;
pub const SCROLL_BUTTON_INLINE_START_SHARE: f64 = 0.45;
pub const SCROLL_BUTTON_BLOCK_END_PX: f64 = 20.0;
pub const SCROLL_ICON_FONT_PX: f64 = 22.0;
pub const SCROLL_ICON_OFFSET_REM: f64 = 0.45;

/// Title and action button padding; the action button font size.
pub const TITLE_PADDING_PX: f64 = 10.0;
pub const ACTION_BUTTON_FONT_PX: f64 = 20.0;
/// Settings menu offset below its button, the viewport inline
/// space it leaves, and its padding.
pub const SETTINGS_MENU_OFFSET_PX: f64 = 8.0;
pub const SETTINGS_MENU_VIEWPORT_MARGIN_PX: f64 = 48.0;
pub const SETTINGS_MENU_PADDING_BLOCK_PX: f64 = 10.0;
pub const SETTINGS_MENU_PADDING_INLINE_PX: f64 = 12.0;
/// Filter section spacing above its divider.
pub const FILTER_MARGIN_BLOCK_START_PX: f64 = 12.0;
pub const FILTER_PADDING_BLOCK_START_PX: f64 = 10.0;
/// The filter divider mixes this share of the border color.
pub const FILTER_DIVIDER_BORDER_MIX: f64 = 0.55;

/// Deleted-message hint offset, font size, and opacity.
pub const DELETED_HINT_MARGIN_INLINE_START_PX: f64 = 6.0;
pub const DELETED_HINT_FONT_REM: f64 = 0.6875;
pub const DELETED_HINT_OPACITY: f64 = 0.8;

/// Translation block margins, font size, icon margin and drop,
/// and the Super Chat translation padding and opacity.
pub const TRANSLATION_MARGIN_BLOCK_END_PX: f64 = 2.0;
pub const TRANSLATION_FONT_PX: f64 = 12.0;
pub const TRANSLATION_ICON_MARGIN_INLINE_END_PX: f64 = 4.0;
pub const TRANSLATION_ICON_VERTICAL_ALIGN_PX: f64 = -2.0;
pub const SUPER_CHAT_TRANSLATION_PADDING_BLOCK_END_PX: f64 = 8.0;
pub const SUPER_CHAT_TRANSLATION_PADDING_INLINE_PX: f64 = 16.0;
pub const SUPER_CHAT_TRANSLATION_OPACITY: f64 = 0.8;
/// Translate button size and its offsets from the message corner.
pub const TRANSLATE_BUTTON_PX: f64 = 26.0;
pub const TRANSLATE_BUTTON_OFFSET_PX: f64 = 2.0;

/// The card's inline padding: density-scaled normally, a fixed
/// 16px in the fullscreen dock, which pads its sections instead.
pub fn card_padding_inline_px(fullscreen: bool, ui_density: f64) -> f64 {
    if fullscreen {
        CARD_PADDING_PX
    } else {
        CARD_PADDING_PX * ui_density
    }
}

/// A dock action's corner radius token: the medium token while
/// pressed, fully round otherwise.
pub fn dock_action_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-medium"
    } else {
        "50%"
    }
}

/// A dock action's background alpha: shown on hover, focus, or
/// while active, transparent otherwise.
pub fn dock_action_background_alpha(hover_or_focus: bool, active: bool) -> f64 {
    if hover_or_focus || active {
        DOCK_ACTION_ACTIVE_ALPHA
    } else {
        0.0
    }
}

/// A Super Chat chip's corner radius: half its height scaled by
/// roundness, the small token while pressed.
pub fn super_chat_chip_radius_px(active: bool, ui_roundness: f64) -> Option<f64> {
    if active {
        None
    } else {
        Some(SUPER_CHAT_CHIP_BLOCK_PX / 2.0 * ui_roundness)
    }
}

/// The channel name's physical padding: on the right normally,
/// moved to the left in a right-to-left message, so the gap stays
/// on the UI's side. Returns (right, left).
pub fn channel_name_padding_px(rtl: bool) -> (f64, f64) {
    if rtl {
        (0.0, CHANNEL_NAME_PADDING_PX)
    } else {
        (CHANNEL_NAME_PADDING_PX, 0.0)
    }
}

/// The owner name's physical margin, likewise. Returns
/// (right, left).
pub fn owner_margin_px(rtl: bool) -> (f64, f64) {
    if rtl {
        (0.0, OWNER_MARGIN_PX)
    } else {
        (OWNER_MARGIN_PX, 0.0)
    }
}

/// The opened donation's corner radius token: medium in the
/// fullscreen dock, small in the card.
pub fn opened_radius_token(fullscreen: bool) -> &'static str {
    if fullscreen {
        "--shape-corner-medium"
    } else {
        "--shape-corner-small"
    }
}

/// The opened donation card's inline size: the container minus
/// both 16px insets. Outside the opened state it is 90% of the
/// container with 5% margins.
pub fn opened_donation_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px - 2.0 * OPENED_BLEED_INLINE_PX
}

pub fn donation_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px * DONATION_INLINE_SHARE
}

/// A message's text column inline size: the row minus the avatar
/// column and the gap.
pub fn comment_text_inline_px(row_inline_px: f64, avatar_inline_px: f64) -> f64 {
    row_inline_px - avatar_inline_px - COMMENT_GAP_PX
}

/// The message list's inline size: it reaches through the card
/// padding by the bleed, and its negative end margin pulls it
/// back, so the scrollbar sits at the card's edge.
pub fn comments_inline_px(container_inline_px: f64, bleed_px: f64) -> f64 {
    container_inline_px + bleed_px
}

pub fn comments_margin_inline_end_px(bleed_px: f64) -> f64 {
    -bleed_px
}

/// The list content's end padding: whichever is larger, the
/// scrollbar reserve or the bleed.
pub fn comment_list_padding_inline_end_px(scrollbar_reserve_px: f64, bleed_px: f64) -> f64 {
    scrollbar_reserve_px.max(bleed_px)
}

/// The top fade size: the full fade while the top fade class is
/// on, none otherwise. At the live edge the bottom fade drops
/// out entirely.
pub fn top_fade_px(fade_top: bool) -> f64 {
    if fade_top {
        FADE_SIZE_PX
    } else {
        0.0
    }
}

pub fn bottom_fade_px(at_live_edge: bool) -> f64 {
    if at_live_edge {
        0.0
    } else {
        FADE_SIZE_PX
    }
}

/// Mask layer positions as inline shares: the fading message
/// layer and the solid scrollbar strip swap sides in RTL.
/// Returns (message layer, scrollbar strip).
pub fn mask_positions(rtl: bool) -> (f64, f64) {
    if rtl {
        (1.0, 0.0)
    } else {
        (0.0, 1.0)
    }
}

/// The sidebar card's block size: the resize size when set, the
/// 500px fallback otherwise. The error card sizes to content.
pub fn sidebar_block_px(resize_px: Option<f64>, has_error: bool) -> Option<f64> {
    if has_error {
        None
    } else {
        Some(resize_px.unwrap_or(SIDEBAR_FALLBACK_BLOCK_PX))
    }
}

/// The scroll-to-bottom button's radius token: medium while
/// pressed, fully round otherwise; its background token follows
/// hover and focus.
pub fn scroll_button_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-medium"
    } else {
        "50%"
    }
}

pub fn scroll_button_background_token(hover_or_focus: bool) -> &'static str {
    if hover_or_focus {
        "--accent-color-light"
    } else {
        "--accent-color"
    }
}

/// The settings menu's maximum inline size: the viewport inline
/// size minus 48px.
pub fn settings_menu_max_inline_px(viewport_inline_px: f64) -> f64 {
    viewport_inline_px - SETTINGS_MENU_VIEWPORT_MARGIN_PX
}

/// A live chat action button's radius token and state colors.
pub fn action_button_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-medium"
    } else {
        "50%"
    }
}

/// The translate button's cursor: progress while disabled,
/// pointer otherwise.
pub fn translate_button_cursor(disabled: bool) -> &'static str {
    if disabled {
        "progress"
    } else {
        "pointer"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_padding_scales_with_density_except_fullscreen() {
        assert_eq!(card_padding_inline_px(false, 1.0), 16.0);
        assert_eq!(card_padding_inline_px(false, 0.5), 8.0);
        assert_eq!(card_padding_inline_px(true, 0.5), 16.0);
    }

    #[test]
    fn dock_actions_and_chips_morph_while_pressed() {
        assert_eq!(dock_action_radius_token(true), "--shape-corner-medium");
        assert_eq!(dock_action_radius_token(false), "50%");
        assert_eq!(dock_action_background_alpha(false, false), 0.0);
        assert_eq!(dock_action_background_alpha(true, false), 0.20);
        assert_eq!(dock_action_background_alpha(false, true), 0.20);
        assert_eq!(super_chat_chip_radius_px(false, 1.0), Some(15.0));
        assert_eq!(super_chat_chip_radius_px(false, 0.5), Some(7.5));
        assert_eq!(super_chat_chip_radius_px(true, 1.0), None);
    }

    #[test]
    fn physical_name_spacing_flips_with_direction() {
        assert_eq!(channel_name_padding_px(false), (5.0, 0.0));
        assert_eq!(channel_name_padding_px(true), (0.0, 5.0));
        assert_eq!(owner_margin_px(false), (2.0, 0.0));
        assert_eq!(owner_margin_px(true), (0.0, 2.0));
    }

    #[test]
    fn opened_donation_bleeds_and_insets() {
        assert_eq!(opened_radius_token(true), "--shape-corner-medium");
        assert_eq!(opened_radius_token(false), "--shape-corner-small");
        assert_eq!(opened_donation_inline_px(400.0), 368.0);
        assert_eq!(donation_inline_px(400.0), 360.0);
        assert_eq!(comment_text_inline_px(400.0, 25.0), 370.0);
    }

    #[test]
    fn comments_reach_through_padding_and_fade() {
        assert_eq!(comments_inline_px(400.0, 16.0), 416.0);
        assert_eq!(comments_margin_inline_end_px(16.0), -16.0);
        assert_eq!(comment_list_padding_inline_end_px(10.0, 16.0), 16.0);
        assert_eq!(comment_list_padding_inline_end_px(20.0, 16.0), 20.0);
        assert_eq!(top_fade_px(true), 16.0);
        assert_eq!(top_fade_px(false), 0.0);
        assert_eq!(bottom_fade_px(true), 0.0);
        assert_eq!(bottom_fade_px(false), 16.0);
        assert_eq!(mask_positions(false), (0.0, 1.0));
        assert_eq!(mask_positions(true), (1.0, 0.0));
    }

    #[test]
    fn sidebar_scroll_and_menu_geometry() {
        assert_eq!(sidebar_block_px(None, false), Some(500.0));
        assert_eq!(sidebar_block_px(Some(640.0), false), Some(640.0));
        assert_eq!(sidebar_block_px(Some(640.0), true), None);
        assert_eq!(scroll_button_radius_token(true), "--shape-corner-medium");
        assert_eq!(scroll_button_background_token(true), "--accent-color-light");
        assert_eq!(scroll_button_background_token(false), "--accent-color");
        assert_eq!(settings_menu_max_inline_px(400.0), 352.0);
        assert_eq!(action_button_radius_token(false), "50%");
        assert_eq!(translate_button_cursor(true), "progress");
        assert_eq!(translate_button_cursor(false), "pointer");
    }
}
