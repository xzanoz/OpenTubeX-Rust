//! The stylesheet geometry of `FtTutorialOverlay.css`
//! (`src/renderer/components/FtTutorialOverlay/FtTutorialOverlay.css`),
//! the first-run tutorial card and its target highlight.
//!
//! Caller boundary: rendering steps, measuring the highlight
//! target, subpage content, and theme tokens stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks:
//! prompts and toasts opened from the tutorial stack above it,
//! the highlight uses physical coordinates so it does not mirror
//! in RTL, and WebViews without logical viewport units fall back
//! to `vw`/`vh` so the card cannot outgrow the screen.

/// Stacking: the overlay, and prompts/toasts above it.
pub const Z_INDEX: i32 = 1001;
pub const Z_INDEX_ABOVE: i32 = 1002;
/// Dim alpha for the centered overlay and around the highlight.
pub const DIM_ALPHA: f64 = 0.72;
/// Highlight ring width and the shadow that dims the rest.
pub const HIGHLIGHT_RING_PX: f64 = 2.0;
pub const HIGHLIGHT_SHADOW_PX: f64 = 9999.0;
/// Card padding, shrunk on narrow windows; the scroll viewport
/// spans this padding so its scrollbar runs along the card edge.
pub const CARD_PADDING_PX: f64 = 24.0;
pub const CARD_PADDING_SMALL_PX: f64 = 20.0;
pub const SMALL_MAX_WIDTH_PX: f64 = 500.0;
/// Card inline caps by kind, always leaving 24px of viewport.
pub const CARD_MAX_PX: f64 = 380.0;
pub const WIDE_CARD_MAX_PX: f64 = 680.0;
pub const GALLERY_CARD_MAX_PX: f64 = 1040.0;
pub const CARD_VIEWPORT_CLEARANCE_PX: f64 = 24.0;
/// Card shadow (offset, blur, alpha).
pub const CARD_SHADOW_OFFSET_PX: f64 = 18.0;
pub const CARD_SHADOW_BLUR_PX: f64 = 55.0;
pub const CARD_SHADOW_ALPHA: f64 = 0.55;
/// Skip button insets, shrunk with the padding.
pub const SKIP_INSET_PX: f64 = 12.0;
pub const SKIP_INSET_SMALL_PX: f64 = 8.0;
/// Progress dots: resting and active widths, gap, bottom margin.
pub const PROGRESS_DOT_PX: f64 = 7.0;
pub const PROGRESS_ACTIVE_PX: f64 = 22.0;
pub const PROGRESS_GAP_PX: f64 = 6.0;
pub const PROGRESS_MARGIN_BLOCK_END_PX: f64 = 20.0;
/// Step icon and heading.
pub const ICON_SIZE_PX: f64 = 48.0;
pub const ICON_FONT_PX: f64 = 22.0;
pub const HEADING_MARGIN_BLOCK_START_PX: f64 = 16.0;
pub const HEADING_MARGIN_BLOCK_END_PX: f64 = 8.0;
pub const HEADING_FONT_REM: f64 = 1.35;
pub const TEXT_MARGIN_BLOCK_END_PX: f64 = 20.0;
/// Subpage header and body padding; the header pulls back by
/// 8px so its buttons align with the text.
pub const SUBPAGE_PADDING_PX: f64 = 8.0;
pub const SUBPAGE_HEADER_GAP_PX: f64 = 8.0;
pub const SUBPAGE_HEADER_PULL_PX: f64 = -8.0;
pub const SUBPAGE_ACTIONS_MARGIN_BLOCK_START_PX: f64 = 16.0;
/// Preferences, controls, switches, and select rows.
pub const PREFERENCES_GAP_PX: f64 = 16.0;
pub const CONTROLS_GAP_PX: f64 = 20.0;
pub const SWITCHES_GAP_PX: f64 = 4.0;
pub const SELECT_ROW_GAP_BLOCK_PX: f64 = 20.0;
pub const SELECT_ROW_GAP_INLINE_PX: f64 = 4.0;
pub const SELECT_ROW_MARGIN_BLOCK_START_PX: f64 = 12.0;
/// Theme modes room for selection and focus outlines.
pub const THEME_MODES_PADDING_PX: f64 = 7.0;
pub const THEME_MODES_FONT_REM: f64 = 0.875;
/// Theme picker inline margin: room for its reset indicator,
/// mirrored at the start so the button stays centered.
pub const THEME_PICKER_MARGIN_INLINE_PX: f64 = 32.0;
/// Actions row gap.
pub const ACTIONS_GAP_PX: f64 = 8.0;

/// Which card width applies: the plain step card, the wide card
/// for theme preview names and side-by-side selects, or the
/// theme gallery card.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CardKind {
    Plain,
    Wide,
    Gallery,
}

/// The card's inline size: its cap against the viewport inline
/// size minus the clearance. A gallery subpage widens even a
/// plain card, so `Gallery` wins over the other kinds.
pub fn card_inline_px(kind: CardKind, viewport_inline_px: f64) -> f64 {
    let cap = match kind {
        CardKind::Plain => CARD_MAX_PX,
        CardKind::Wide => WIDE_CARD_MAX_PX,
        CardKind::Gallery => GALLERY_CARD_MAX_PX,
    };
    cap.min(viewport_inline_px - CARD_VIEWPORT_CLEARANCE_PX)
}

/// The card's maximum block size, and a flush card's block size:
/// the viewport block size minus the clearance.
pub fn card_max_block_px(viewport_block_px: f64) -> f64 {
    viewport_block_px - CARD_VIEWPORT_CLEARANCE_PX
}

/// Card padding by window width.
pub fn card_padding_px(width_px: f64) -> f64 {
    if width_px <= SMALL_MAX_WIDTH_PX {
        CARD_PADDING_SMALL_PX
    } else {
        CARD_PADDING_PX
    }
}

/// Skip button inset by window width.
pub fn skip_inset_px(width_px: f64) -> f64 {
    if width_px <= SMALL_MAX_WIDTH_PX {
        SKIP_INSET_SMALL_PX
    } else {
        SKIP_INSET_PX
    }
}

/// The scroll viewport's inline margin: negative card padding,
/// so it spans the padding to the card edge.
pub fn scroll_margin_inline_px(width_px: f64) -> f64 {
    -card_padding_px(width_px)
}

/// One progress dot's inline size.
pub fn progress_dot_px(active: bool) -> f64 {
    if active {
        PROGRESS_ACTIVE_PX
    } else {
        PROGRESS_DOT_PX
    }
}

/// The whole progress row's inline size for `steps` dots with
/// one active.
pub fn progress_row_px(steps: u32) -> f64 {
    if steps == 0 {
        return 0.0;
    }
    PROGRESS_ACTIVE_PX + PROGRESS_DOT_PX * (steps - 1) as f64 + PROGRESS_GAP_PX * (steps - 1) as f64
}

/// Whether a prompt or toast stacks above the tutorial: only
/// while the overlay is open.
pub fn above_z_index(overlay_open: bool) -> Option<i32> {
    overlay_open.then_some(Z_INDEX_ABOVE)
}

/// Whether an empty subpage action renders: it does not.
pub fn subpage_action_visible(empty: bool) -> bool {
    !empty
}

/// Whether the highlight and progress transitions run.
pub fn transition(reduced_motion: bool) -> bool {
    !reduced_motion
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_widths_by_kind_and_viewport() {
        assert_eq!(card_inline_px(CardKind::Plain, 1200.0), 380.0);
        assert_eq!(card_inline_px(CardKind::Plain, 360.0), 336.0);
        assert_eq!(card_inline_px(CardKind::Wide, 1200.0), 680.0);
        assert_eq!(card_inline_px(CardKind::Gallery, 1200.0), 1040.0);
        assert_eq!(card_inline_px(CardKind::Gallery, 800.0), 776.0);
        assert_eq!(card_max_block_px(800.0), 776.0);
    }

    #[test]
    fn narrow_window_shrinks_padding_and_skip() {
        assert_eq!(card_padding_px(501.0), 24.0);
        assert_eq!(card_padding_px(500.0), 20.0);
        assert_eq!(skip_inset_px(501.0), 12.0);
        assert_eq!(skip_inset_px(500.0), 8.0);
        assert_eq!(scroll_margin_inline_px(800.0), -24.0);
        assert_eq!(scroll_margin_inline_px(400.0), -20.0);
    }

    #[test]
    fn progress_and_stacking() {
        assert_eq!(progress_dot_px(true), 22.0);
        assert_eq!(progress_dot_px(false), 7.0);
        assert_eq!(progress_row_px(0), 0.0);
        assert_eq!(progress_row_px(1), 22.0);
        assert_eq!(progress_row_px(4), 22.0 + 21.0 + 18.0);
        assert_eq!(above_z_index(true), Some(1002));
        assert_eq!(above_z_index(false), None);
        assert!(!subpage_action_visible(true));
        assert!(subpage_action_visible(false));
        assert!(!transition(true));
        assert!(transition(false));
    }
}
