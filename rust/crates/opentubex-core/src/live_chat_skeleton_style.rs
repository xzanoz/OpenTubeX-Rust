//! Geometry of `LiveChatSkeleton.css`
//! (`src/renderer/components/LiveChatSkeleton/LiveChatSkeleton.css`),
//! the placeholder rows shown while live chat loads.
//!
//! Caller boundary: how many placeholder rows render, the shimmer
//! or background treatment, and the theme value behind
//! `--shape-corner-extra-small` stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirk: the text bar width cycles
//! with `:nth-child(3n + 1)` and `:nth-child(3n + 2)`, so every
//! third row keeps the base width.

/// Message row padding, block start and end.
pub const MESSAGE_PADDING_BLOCK_START_PX: f64 = 5.0;
pub const MESSAGE_PADDING_BLOCK_END_PX: f64 = 7.0;
/// Gap between a row's avatar and its content.
pub const MESSAGE_GAP_PX: f64 = 5.0;
/// Avatar size: `flex: 0 0 25px` and `block-size: 25px`, fully
/// round (`border-radius: 50%`).
pub const AVATAR_SIZE_PX: f64 = 25.0;
pub const AVATAR_BORDER_RADIUS_FRACTION: f64 = 0.5;
/// Gap between the author and text bars.
pub const CONTENT_GAP_PX: f64 = 6.0;
/// Height of both bars.
pub const BAR_BLOCK_SIZE_PX: f64 = 10.0;
/// Author bar width as a share of the content inline size.
pub const AUTHOR_INLINE_FRACTION: f64 = 0.24;
/// Text bar width shares: base, `:nth-child(3n + 1)`, and
/// `:nth-child(3n + 2)`.
pub const TEXT_INLINE_FRACTION: f64 = 0.55;
pub const TEXT_INLINE_FRACTION_FIRST: f64 = 0.70;
pub const TEXT_INLINE_FRACTION_SECOND: f64 = 0.40;

/// Text bar width share for a 1-based row position, following the
/// `3n + 1` / `3n + 2` cycle; every third row uses the base.
pub fn text_inline_fraction(child_index: u32) -> f64 {
    match child_index % 3 {
        1 => TEXT_INLINE_FRACTION_FIRST,
        2 => TEXT_INLINE_FRACTION_SECOND,
        _ => TEXT_INLINE_FRACTION,
    }
}

/// Author bar inline size within the content box.
pub fn author_inline_px(content_inline_px: f64) -> f64 {
    AUTHOR_INLINE_FRACTION * content_inline_px
}

/// Text bar inline size within the content box for a row position.
pub fn text_inline_px(content_inline_px: f64, child_index: u32) -> f64 {
    text_inline_fraction(child_index) * content_inline_px
}

/// One message row's block size: block padding plus the taller of
/// the avatar and the bars (the row centers them).
pub fn message_block_px() -> f64 {
    MESSAGE_PADDING_BLOCK_START_PX
        + AVATAR_SIZE_PX.max(BAR_BLOCK_SIZE_PX)
        + MESSAGE_PADDING_BLOCK_END_PX
}

/// Content inline size left in a row of the given inline size,
/// after the fixed avatar and the row gap.
pub fn content_inline_px(row_inline_px: f64) -> f64 {
    row_inline_px - AVATAR_SIZE_PX - MESSAGE_GAP_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_width_cycles_every_three_rows() {
        assert_eq!(text_inline_fraction(1), 0.70);
        assert_eq!(text_inline_fraction(2), 0.40);
        assert_eq!(text_inline_fraction(3), 0.55);
        assert_eq!(text_inline_fraction(4), 0.70);
        assert_eq!(text_inline_fraction(5), 0.40);
        assert_eq!(text_inline_fraction(6), 0.55);
    }

    #[test]
    fn bars_scale_with_content_width() {
        assert_eq!(author_inline_px(100.0), 24.0);
        assert_eq!(text_inline_px(100.0, 1), 70.0);
        assert_eq!(text_inline_px(100.0, 2), 40.0);
        assert!((text_inline_px(100.0, 3) - 55.0).abs() < 1e-9);
    }

    #[test]
    fn row_height_is_padding_plus_avatar() {
        assert_eq!(message_block_px(), 37.0);
        assert_eq!(content_inline_px(230.0), 200.0);
    }
}
