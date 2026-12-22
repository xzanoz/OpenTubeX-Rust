//! The stylesheet geometry of `TwitchRewards.css`
//! (`src/renderer/views/ExternalMedia/TwitchRewards.css`), the
//! channel-points rewards panel that takes the messages' place.
//!
//! Caller boundary: Vue rendering, reward data and balances,
//! redemption state, theme custom properties
//! (`--live-chat-padding-inline`, `--scrollbar-track-width`, and
//! the color tokens), and scrolling stay with the caller. There
//! is no JavaScript unit test for this stylesheet, so the tests
//! below follow its rules. Preserved quirks: scrollers reach
//! through the chat card's padding with a negative end margin
//! and take the larger of that padding or the scrollbar track
//! as end padding; a disabled reward still highlights on
//! focus-visible but not on hover; and the emote picker scroller
//! adds its own 6px to both sides of that same calculation.

/// Gap between the panel's header, list, and detail areas.
pub const PANEL_GAP_PX: f64 = 8.0;
/// Header minimum block size, gap, and end padding.
pub const HEADER_MIN_BLOCK_PX: f64 = 40.0;
pub const HEADER_GAP_PX: f64 = 4.0;
pub const HEADER_PADDING_INLINE_END_PX: f64 = 6.0;
/// Title inline padding and font size in rem.
pub const TITLE_PADDING_INLINE_PX: f64 = 10.0;
pub const TITLE_FONT_REM: f64 = 1.0;
/// Gap inside balance and cost readouts; points icon size.
pub const POINTS_GAP_PX: f64 = 4.0;
pub const POINTS_ICON_PX: f64 = 18.0;
/// Round header action button size and font size.
pub const ACTION_PX: f64 = 40.0;
pub const ACTION_FONT_PX: f64 = 20.0;
/// Gap between reward rows.
pub const ITEMS_GAP_PX: f64 = 4.0;
/// Reward row padding and gap.
pub const REWARD_PADDING_PX: f64 = 6.0;
pub const REWARD_GAP_PX: f64 = 10.0;
/// Disabled reward opacity.
pub const REWARD_DISABLED_OPACITY: f64 = 0.55;
/// Reward image box and the image/icon inside it.
pub const REWARD_IMAGE_PX: f64 = 40.0;
pub const REWARD_IMAGE_INNER_PX: f64 = 28.0;
/// Status and empty-message font size in rem.
pub const STATUS_FONT_REM: f64 = 0.875;
/// Detail and emote-picker inline/end padding, detail gap.
pub const DETAIL_PADDING_PX: f64 = 6.0;
pub const DETAIL_GAP_PX: f64 = 12.0;
/// Chosen emote image size and gap; its font weight.
pub const CHOSEN_EMOTE_PX: f64 = 56.0;
pub const CHOSEN_EMOTE_GAP_PX: f64 = 12.0;
pub const CHOSEN_EMOTE_FONT_WEIGHT: u32 = 600;

/// Scroller end margin: negative live-chat inline padding, so
/// the bar sits at the card's edge.
pub fn scroller_margin_inline_end_px(live_chat_padding_inline_px: f64) -> f64 {
    -live_chat_padding_inline_px
}

/// Scroller end padding: the larger of the live-chat padding or
/// the scrollbar track width.
pub fn scroller_padding_inline_end_px(
    live_chat_padding_inline_px: f64,
    scrollbar_track_px: f64,
) -> f64 {
    live_chat_padding_inline_px.max(scrollbar_track_px)
}

/// Emote picker scroller end margin: its 6px padding plus the
/// live-chat padding, negated.
pub fn emote_scroller_margin_inline_end_px(live_chat_padding_inline_px: f64) -> f64 {
    -DETAIL_PADDING_PX - live_chat_padding_inline_px
}

/// Emote picker scroller end padding: 6px plus the scroller
/// padding rule above.
pub fn emote_scroller_padding_inline_end_px(
    live_chat_padding_inline_px: f64,
    scrollbar_track_px: f64,
) -> f64 {
    DETAIL_PADDING_PX
        + scroller_padding_inline_end_px(live_chat_padding_inline_px, scrollbar_track_px)
}

/// Whether a reward row is highlighted: focus-visible always,
/// hover only while enabled.
pub fn reward_highlighted(focus_visible: bool, hover: bool, disabled: bool) -> bool {
    focus_visible || (hover && !disabled)
}

/// Whether a header action is highlighted: hover or
/// focus-visible, with no disabled rule in the stylesheet.
pub fn action_highlighted(hover: bool, focus_visible: bool) -> bool {
    hover || focus_visible
}

/// Reward row opacity and cursor by disabled state.
pub fn reward_opacity(disabled: bool) -> f64 {
    if disabled {
        REWARD_DISABLED_OPACITY
    } else {
        1.0
    }
}
pub fn reward_cursor(disabled: bool) -> &'static str {
    if disabled {
        "default"
    } else {
        "pointer"
    }
}

/// Reward text inline size: row width minus both paddings, the
/// image box, and the gap before the text.
pub fn reward_text_inline_px(row_inline_px: f64) -> f64 {
    row_inline_px - 2.0 * REWARD_PADDING_PX - REWARD_IMAGE_PX - REWARD_GAP_PX
}

/// Block size of the reward list: `count` rows of `row_block_px`
/// plus the gaps between them.
pub fn items_block_px(count: u32, row_block_px: f64) -> f64 {
    if count == 0 {
        0.0
    } else {
        count as f64 * row_block_px + (count - 1) as f64 * ITEMS_GAP_PX
    }
}

/// Minimum reward row block size from its content: the 40px
/// image plus both 6px paddings.
pub fn reward_min_block_px() -> f64 {
    REWARD_IMAGE_PX + 2.0 * REWARD_PADDING_PX
}

/// Title inline size: header width minus its own padding, the
/// balance readout, gaps, and the end padding. The caller
/// supplies the balance and action widths it rendered.
pub fn title_inline_px(
    header_inline_px: f64,
    balance_inline_px: f64,
    actions_inline_px: f64,
    gaps: u32,
) -> f64 {
    header_inline_px
        - 2.0 * TITLE_PADDING_INLINE_PX
        - balance_inline_px
        - actions_inline_px
        - gaps as f64 * HEADER_GAP_PX
        - HEADER_PADDING_INLINE_END_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrollers_reach_through_card_padding() {
        assert_eq!(scroller_margin_inline_end_px(16.0), -16.0);
        assert_eq!(scroller_padding_inline_end_px(16.0, 12.0), 16.0);
        assert_eq!(scroller_padding_inline_end_px(8.0, 12.0), 12.0);
        assert_eq!(emote_scroller_margin_inline_end_px(16.0), -22.0);
        assert_eq!(emote_scroller_padding_inline_end_px(16.0, 12.0), 22.0);
        assert_eq!(emote_scroller_padding_inline_end_px(8.0, 12.0), 18.0);
    }

    #[test]
    fn disabled_reward_highlights_on_focus_not_hover() {
        assert!(reward_highlighted(true, false, true));
        assert!(!reward_highlighted(false, true, true));
        assert!(reward_highlighted(false, true, false));
        assert!(!reward_highlighted(false, false, false));
        assert!(action_highlighted(true, false));
        assert!(action_highlighted(false, true));
        assert!(!action_highlighted(false, false));
    }

    #[test]
    fn disabled_reward_dims_and_loses_pointer() {
        assert_eq!(reward_opacity(true), 0.55);
        assert_eq!(reward_opacity(false), 1.0);
        assert_eq!(reward_cursor(true), "default");
        assert_eq!(reward_cursor(false), "pointer");
    }

    #[test]
    fn row_geometry() {
        assert_eq!(reward_text_inline_px(300.0), 238.0);
        assert_eq!(reward_min_block_px(), 52.0);
        assert_eq!(items_block_px(3, 52.0), 164.0);
        assert_eq!(items_block_px(0, 52.0), 0.0);
        assert_eq!(items_block_px(1, 52.0), 52.0);
    }

    #[test]
    fn title_takes_what_the_header_leaves() {
        assert_eq!(title_inline_px(320.0, 60.0, 80.0, 2), 146.0);
        assert_eq!(HEADER_MIN_BLOCK_PX, 40.0);
        assert_eq!(ACTION_PX, 40.0);
        assert_eq!(POINTS_ICON_PX, 18.0);
    }

    #[test]
    fn detail_and_emote_sizes() {
        assert_eq!(DETAIL_GAP_PX, 12.0);
        assert_eq!(CHOSEN_EMOTE_PX, 56.0);
        assert_eq!(REWARD_IMAGE_INNER_PX, 28.0);
        assert_eq!(STATUS_FONT_REM, 0.875);
    }
}
