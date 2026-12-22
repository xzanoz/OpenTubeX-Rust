//! The stylesheet geometry of `PodcastSearchPrompt.css`
//! (`src/renderer/components/Settings/Subscriptions/PodcastSearchPrompt.css`),
//! the podcast search prompt in subscription settings: a search
//! form over a list of results with artwork, title, author, and a
//! follow button.
//!
//! Caller boundary: Vue rendering, the search and follow state,
//! and the theme custom properties (`--tertiary-text-color`,
//! `--error-text-color`, `--shape-corner-small`,
//! `--secondary-card-bg-color`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the form width is
//! `min(600px, calc(100vi - 100px))` yet also capped at 100% of
//! its container, long titles clamp to two lines so narrow
//! screens get a second line before cut-off, and a pending follow
//! button keeps focus with a `progress` cursor.

/// Gap between the form's rows.
pub const FORM_GAP_PX: f64 = 16.0;
/// The form's maximum inline size and the viewport margin its
/// width formula reserves: `min(600px, calc(100vi - 100px))`.
pub const FORM_MAX_INLINE_PX: f64 = 600.0;
pub const FORM_VIEWPORT_RESERVE_PX: f64 = 100.0;
/// Padding below the form.
pub const FORM_PADDING_BLOCK_END_PX: f64 = 8.0;

/// Gap between a message's icon and text.
pub const MESSAGE_GAP_PX: f64 = 8.0;
/// Gap between result rows.
pub const RESULTS_GAP_PX: f64 = 8.0;
/// Gap between a result's artwork, text, and follow button.
pub const RESULT_GAP_PX: f64 = 12.0;

/// Artwork box size, square, `flex: none`, `object-fit: cover`.
pub const ARTWORK_PX: f64 = 48.0;
/// The artwork placeholder's glyph font size.
pub const ARTWORK_PLACEHOLDER_FONT_PX: f64 = 24.0;
/// Lines a result title may take before it is cut off.
pub const TITLE_LINE_CLAMP: u32 = 2;
/// The author line's font size relative to its parent.
pub const AUTHOR_FONT_SIZE_EM: f64 = 0.85;

/// Viewport inline size at or below which the form takes the full
/// container width (`@media (width <= 680px)`).
pub const NARROW_BREAKPOINT_PX: f64 = 680.0;

/// Whether the narrow layout applies at a viewport inline size.
pub fn is_narrow(viewport_inline_px: f64) -> bool {
    viewport_inline_px <= NARROW_BREAKPOINT_PX
}

/// The form's inline size: the full container when narrow,
/// otherwise `min(600px, 100vi - 100px)` capped at the container
/// by `max-inline-size: 100%`.
pub fn form_inline_px(viewport_inline_px: f64, container_inline_px: f64) -> f64 {
    if is_narrow(viewport_inline_px) {
        container_inline_px
    } else {
        FORM_MAX_INLINE_PX
            .min(viewport_inline_px - FORM_VIEWPORT_RESERVE_PX)
            .min(container_inline_px)
    }
}

/// The inline size left for a result's text column: the row minus
/// the fixed artwork, the follow button, and the two gaps. The
/// column is `flex: 1` with `min-inline-size: 0`, so it shrinks
/// and the title and author truncate instead of overflowing.
pub fn result_text_inline_px(row_inline_px: f64, follow_button_inline_px: f64) -> f64 {
    row_inline_px - ARTWORK_PX - follow_button_inline_px - 2.0 * RESULT_GAP_PX
}

/// The artwork's corner radius fallback is the caller's
/// `--shape-corner-small`; its placeholder glyph is half the box.
pub fn artwork_placeholder_font_px() -> f64 {
    ARTWORK_PX / 2.0
}

/// The author line's font size for a given parent font size.
pub fn author_font_size_px(parent_font_px: f64) -> f64 {
    AUTHOR_FONT_SIZE_EM * parent_font_px
}

/// The follow button's cursor: `progress` while a follow is
/// pending (the button keeps focus), the inherited cursor
/// otherwise, reported here as `auto`.
pub fn follow_button_cursor(pending: bool) -> &'static str {
    if pending {
        "progress"
    } else {
        "auto"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_layout_starts_at_the_breakpoint() {
        assert!(is_narrow(680.0));
        assert!(!is_narrow(681.0));
    }

    #[test]
    fn form_width_follows_its_min_formula() {
        assert_eq!(form_inline_px(1280.0, 900.0), 600.0);
        assert_eq!(form_inline_px(800.0, 900.0), 600.0);
        assert_eq!(form_inline_px(690.0, 900.0), 590.0);
        assert_eq!(form_inline_px(1280.0, 500.0), 500.0);
    }

    #[test]
    fn narrow_form_takes_the_full_container() {
        assert_eq!(form_inline_px(680.0, 640.0), 640.0);
        assert_eq!(form_inline_px(360.0, 320.0), 320.0);
    }

    #[test]
    fn result_text_takes_what_artwork_and_button_leave() {
        assert_eq!(result_text_inline_px(600.0, 96.0), 432.0);
        assert_eq!(result_text_inline_px(320.0, 80.0), 168.0);
    }

    #[test]
    fn placeholder_glyph_is_half_the_artwork() {
        assert_eq!(artwork_placeholder_font_px(), 24.0);
        assert_eq!(author_font_size_px(16.0), 13.6);
        assert_eq!(follow_button_cursor(true), "progress");
        assert_eq!(follow_button_cursor(false), "auto");
    }
}
