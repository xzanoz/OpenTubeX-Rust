//! Stylesheet geometry of `headerSelect.css`
//! (`src/renderer/components/FtSelect/headerSelect.css`), the
//! compact sort select used in page headers.
//!
//! Caller boundary: Vue rendering, the underlying `FtSelect`
//! internals reached via `:deep`, option data, and theme tokens
//! (`--tertiary-text-color`) stay with the caller. No JavaScript
//! unit test covers this stylesheet, so tests follow its rules.
//! Quirk: unlike the outlined select, the label sits inline inside
//! the field (legend is `display: contents`, outline starts at 0),
//! so the select text reserves 86px at the inline start for it and
//! the label itself caps at 68px with ellipsis.

/// Block size of the select text and the native select.
pub const BLOCK_PX: f64 = 36.0;
/// Block padding of the select text.
pub const TEXT_PADDING_BLOCK_PX: f64 = 2.0;
/// Inline-start padding reserving room for the inline label.
pub const TEXT_PADDING_INLINE_START_PX: f64 = 86.0;
/// Select text font size, in rem.
pub const TEXT_FONT_REM: f64 = 0.9;
/// Label inline-start offset.
pub const LABEL_INSET_INLINE_START_PX: f64 = 12.0;
/// Label maximum inline size before ellipsis.
pub const LABEL_MAX_INLINE_PX: f64 = 68.0;
/// Label font size, in rem.
pub const LABEL_FONT_REM: f64 = 0.8;
/// Label stacking order above the field.
pub const LABEL_Z_INDEX: i32 = 1;

/// Inline room between the label's widest extent and where the
/// select text starts: 86 - (12 + 68) = 6px.
pub fn label_to_text_gap_px() -> f64 {
    TEXT_PADDING_INLINE_START_PX - (LABEL_INSET_INLINE_START_PX + LABEL_MAX_INLINE_PX)
}

/// Content block size of the select text: 36px minus both 2px
/// block paddings (border-box field).
pub fn text_content_block_px() -> f64 {
    BLOCK_PX - 2.0 * TEXT_PADDING_BLOCK_PX
}

/// Inline size left for the selected value in a field of the given
/// width, after the label reservation.
pub fn value_inline_px(field_inline_px: f64) -> f64 {
    field_inline_px - TEXT_PADDING_INLINE_START_PX
}

/// Whether a label of the given rendered width is truncated by the
/// 68px cap (overflow hidden, ellipsis).
pub fn label_truncated(label_inline_px: f64) -> bool {
    label_inline_px > LABEL_MAX_INLINE_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_clears_the_value_text() {
        assert_eq!(label_to_text_gap_px(), 6.0);
    }

    #[test]
    fn text_content_block() {
        assert_eq!(text_content_block_px(), 32.0);
    }

    #[test]
    fn value_space_after_label_reservation() {
        assert_eq!(value_inline_px(240.0), 154.0);
        assert_eq!(value_inline_px(86.0), 0.0);
    }

    #[test]
    fn label_truncation_at_cap() {
        assert!(!label_truncated(68.0));
        assert!(label_truncated(69.0));
    }
}
