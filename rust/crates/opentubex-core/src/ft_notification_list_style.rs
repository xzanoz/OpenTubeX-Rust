//! The stylesheet geometry of `FtNotificationList.css`
//! (`src/renderer/components/FtNotificationCenter/FtNotificationList.css`),
//! the notification rows with swipe-to-dismiss.
//!
//! Caller boundary: Vue rendering, the notifications and their
//! read state, swipe handling, and the theme custom properties
//! (`--shape-corner-medium`, `--shape-corner-small`,
//! `--shape-corner-extra-small`, `--primary-color`,
//! `--side-nav-color`, `--side-nav-hover-color`,
//! `--side-nav-hover-text-color`, `--secondary-text-color`, the
//! `--content-filter` tail of the blur, and the `--motion-*`
//! tokens) stay with the caller. There is no JavaScript unit
//! test for this stylesheet, so the tests below follow its
//! rules. Preserved quirks: dismissal slides toward the inline
//! end, so RTL flips the direction sign; a leaving row first
//! slides out (half the slow duration) and only then collapses,
//! ending with a negative margin that closes its gap; and an
//! unread row keeps its own text color on hover while a read
//! row takes the hover text color.

/// Gap between rows (`--notification-gap`) and list padding.
pub const LIST_GAP_PX: f64 = 4.0;
pub const LIST_PADDING_PX: f64 = 4.0;
/// Share of the primary color mixed into an unread row's
/// background, and on hover or focus within it:
/// `color-mix(in srgb, var(--primary-color) 12%, transparent)`
/// and `20%`.
pub const UNREAD_PRIMARY_MIX: f64 = 0.12;
pub const UNREAD_HOVER_PRIMARY_MIX: f64 = 0.20;
/// Entry: 12px gap, 10px padding, 1.4 line height.
pub const ENTRY_GAP_PX: f64 = 12.0;
pub const ENTRY_PADDING_PX: f64 = 10.0;
pub const ENTRY_LINE_HEIGHT: f64 = 1.4;
/// Unread dot before the title: 8px circle, 6px after it,
/// raised 0.1em.
pub const UNREAD_DOT_PX: f64 = 8.0;
pub const UNREAD_DOT_MARGIN_END_PX: f64 = 6.0;
pub const UNREAD_DOT_RISE_EM: f64 = 0.1;
/// Row action button: 36px circle, 6px from the top and 4px
/// from the inline end, 16px icon. Its hover mixes 12% of the
/// current color so it stands out on the row hover background.
pub const ACTION_PX: f64 = 36.0;
pub const ACTION_MARGIN_BLOCK_START_PX: f64 = 6.0;
pub const ACTION_MARGIN_INLINE_END_PX: f64 = 4.0;
pub const ACTION_FONT_PX: f64 = 16.0;
pub const ACTION_HOVER_MIX: f64 = 0.12;
/// Kind icon: 18px, 2px from the top.
pub const KIND_FONT_PX: f64 = 18.0;
pub const KIND_MARGIN_BLOCK_START_PX: f64 = 2.0;
/// Thumbnail: 112px wide at 16/9, blurred at 20px when blurred,
/// with a 22px retry placeholder icon.
pub const THUMBNAIL_INLINE_PX: f64 = 112.0;
pub const THUMBNAIL_ASPECT_W: f64 = 16.0;
pub const THUMBNAIL_ASPECT_H: f64 = 9.0;
pub const THUMBNAIL_BLUR_PX: f64 = 20.0;
pub const RETRY_ICON_PX: f64 = 22.0;
/// Kind badge over the thumbnail: 3px padding, 11px text, 4px
/// from the block and inline ends, on 70% black.
pub const BADGE_PADDING_PX: f64 = 3.0;
pub const BADGE_FONT_PX: f64 = 11.0;
pub const BADGE_INSET_PX: f64 = 4.0;
pub const BADGE_BACKGROUND_ALPHA: f64 = 0.70;
/// Text column gap, body line clamp, and time size.
pub const TEXT_GAP_PX: f64 = 2.0;
pub const BODY_MAX_LINES: u32 = 2;
pub const TIME_FONT_PX: f64 = 12.0;

/// The dismiss direction sign (`--dismiss-direction`): rows
/// slide toward the inline end, left in RTL.
pub fn dismiss_direction(rtl: bool) -> f64 {
    if rtl {
        -1.0
    } else {
        1.0
    }
}

/// A dismissed row's slide distance: its whole inline size in
/// the dismiss direction (`translate: calc(100% *
/// var(--dismiss-direction)) 0`).
pub fn dismiss_translate_px(row_inline_px: f64, rtl: bool) -> f64 {
    row_inline_px * dismiss_direction(rtl)
}

/// The leaving row's end margin: negative one gap, closing the
/// space the row held.
pub fn collapse_margin_block_end_px() -> f64 {
    -LIST_GAP_PX
}

/// The list's block size for rows of the given heights: padding
/// top and bottom, the rows, and a gap between each pair.
pub fn list_block_px(row_blocks_px: &[f64]) -> f64 {
    if row_blocks_px.is_empty() {
        return 2.0 * LIST_PADDING_PX;
    }
    2.0 * LIST_PADDING_PX
        + row_blocks_px.iter().sum::<f64>()
        + LIST_GAP_PX * (row_blocks_px.len() - 1) as f64
}

/// Share of the primary color in a row's background, or `None`
/// for a read row at rest (hover then uses the side-nav hover
/// color instead). `highlighted` is hover or focus within.
pub fn row_primary_mix(unread: bool, highlighted: bool) -> Option<f64> {
    match (unread, highlighted) {
        (true, true) => Some(UNREAD_HOVER_PRIMARY_MIX),
        (true, false) => Some(UNREAD_PRIMARY_MIX),
        (false, _) => None,
    }
}

/// The thumbnail's block size at 16/9: 63px at the fixed 112px
/// width.
pub fn thumbnail_block_px() -> f64 {
    THUMBNAIL_INLINE_PX * THUMBNAIL_ASPECT_H / THUMBNAIL_ASPECT_W
}

/// The entry text column's inline size: the row minus the
/// action column (36px plus its 4px end margin, when present),
/// the entry padding, the kind icon and thumbnail with their
/// 12px gaps. Either the kind icon or the thumbnail leads the
/// entry; pass the lead width that applies.
pub fn text_inline_px(row_inline_px: f64, lead_inline_px: f64, has_action: bool) -> f64 {
    let action = if has_action {
        ACTION_PX + ACTION_MARGIN_INLINE_END_PX
    } else {
        0.0
    };
    (row_inline_px - action - 2.0 * ENTRY_PADDING_PX - lead_inline_px - ENTRY_GAP_PX).max(0.0)
}

/// A row's minimum block size from its thumbnail: the entry
/// padding around the 63px thumbnail, unless the action column
/// (6px margin plus 36px) is taller.
pub fn row_min_block_px() -> f64 {
    (thumbnail_block_px() + 2.0 * ENTRY_PADDING_PX).max(ACTION_MARGIN_BLOCK_START_PX + ACTION_PX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dismiss_slides_toward_the_inline_end() {
        assert_eq!(dismiss_translate_px(320.0, false), 320.0);
        assert_eq!(dismiss_translate_px(320.0, true), -320.0);
        assert_eq!(collapse_margin_block_end_px(), -4.0);
    }

    #[test]
    fn list_block_sums_rows_gaps_and_padding() {
        assert_eq!(list_block_px(&[]), 8.0);
        assert_eq!(list_block_px(&[83.0]), 91.0);
        assert_eq!(list_block_px(&[83.0, 83.0, 60.0]), 242.0);
    }

    #[test]
    fn unread_rows_tint_stronger_when_highlighted() {
        assert_eq!(row_primary_mix(true, false), Some(0.12));
        assert_eq!(row_primary_mix(true, true), Some(0.20));
        assert_eq!(row_primary_mix(false, true), None);
        assert_eq!(row_primary_mix(false, false), None);
    }

    #[test]
    fn thumbnail_and_row_heights() {
        assert_eq!(thumbnail_block_px(), 63.0);
        assert_eq!(row_min_block_px(), 83.0);
    }

    #[test]
    fn text_column_takes_what_is_left() {
        // 400px row, thumbnail lead, action present:
        // 400 - 40 - 20 - 112 - 12.
        assert_eq!(text_inline_px(400.0, THUMBNAIL_INLINE_PX, true), 216.0);
        assert_eq!(text_inline_px(400.0, KIND_FONT_PX, false), 350.0);
        assert_eq!(text_inline_px(100.0, THUMBNAIL_INLINE_PX, true), 0.0);
    }
}
