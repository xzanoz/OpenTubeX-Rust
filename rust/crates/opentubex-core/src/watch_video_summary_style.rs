//! The stylesheet geometry of `WatchVideoSummary.css`
//! (`src/renderer/components/WatchVideoSummary/WatchVideoSummary.css`),
//! the collapsible summary card on the watch page, a `details`
//! element with a summary row and paragraphs.
//!
//! Caller boundary: Vue rendering, the summary text and open
//! state, the phone panel card surface (`phonePanelCard.css`), the
//! fixed background layer, and the theme custom properties
//! (`--shape-corner-medium`, `--card-bg-color`, `--card-bg-image`,
//! `--fixed-background-host-clip`, `--fixed-background-host-attachment`,
//! `--card-bg-blur`, `--primary-text-color`, `--secondary-text-color`,
//! `--motion-default-spatial`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the card surface is behind
//! `:where(:not(.phonePanelCard))` so panels that flatten their
//! cards can override it at the same specificity, and only the
//! chevron glyph rotates because the watch layout animator
//! counter-scales the chevron itself.

/// Inline padding of the summary card; block padding is zero
/// while closed.
pub const CARD_PADDING_INLINE_PX: f64 = 16.0;
/// Block-end padding added while the card is open.
pub const CARD_OPEN_PADDING_BLOCK_END_PX: f64 = 16.0;
/// Card shadow: `0 1px 2px rgb(0 0 0 / 10%)`, as offset, blur,
/// and alpha.
pub const CARD_SHADOW_OFFSET_BLOCK_PX: f64 = 1.0;
pub const CARD_SHADOW_BLUR_PX: f64 = 2.0;
pub const CARD_SHADOW_ALPHA: f64 = 0.10;

/// Gap inside the summary row.
pub const SUMMARY_GAP_PX: f64 = 16.0;
/// Minimum block size of the summary row.
pub const SUMMARY_MIN_BLOCK_PX: f64 = 48.0;
/// Block padding of the summary row.
pub const SUMMARY_PADDING_BLOCK_PX: f64 = 12.0;
/// Focus outline on the summary row: width and offset.
pub const SUMMARY_FOCUS_OUTLINE_PX: f64 = 2.0;
pub const SUMMARY_FOCUS_OUTLINE_OFFSET_PX: f64 = 4.0;

/// Font weight of the summary title outside the phone layout,
/// where it inherits instead.
pub const TITLE_FONT_WEIGHT: u32 = 600;
/// Letter spacing of the summary title, in em; normal on phones.
pub const TITLE_LETTER_SPACING_EM: f64 = -0.01;
/// Disclaimer font size relative to its parent, in em.
pub const DISCLAIMER_FONT_SIZE_EM: f64 = 0.875;
/// Disclaimer line height in the phone layout.
pub const PHONE_DISCLAIMER_LINE_HEIGHT: f64 = 1.4;

/// Chevron glyph rotation while open, in degrees.
pub const CHEVRON_OPEN_ROTATION_DEG: f64 = 180.0;

/// Paragraph line height and block-end margin; the last paragraph
/// has no bottom margin.
pub const PARAGRAPH_LINE_HEIGHT: f64 = 1.5;
pub const PARAGRAPH_MARGIN_BLOCK_END_PX: f64 = 12.0;

/// Gap inside the phone summary grid.
pub const PHONE_SUMMARY_GAP_PX: f64 = 8.0;

/// Whether the card paints its own surface (background, corners,
/// shadow): every variant except the phone panel card, whose
/// surface comes from `phonePanelCard.css`.
pub fn has_card_surface(phone_panel_card: bool) -> bool {
    !phone_panel_card
}

/// The card's block-end padding: 16px while open, zero closed.
pub fn card_padding_block_end_px(open: bool) -> f64 {
    if open {
        CARD_OPEN_PADDING_BLOCK_END_PX
    } else {
        0.0
    }
}

/// The summary row's content block size at its minimum: the 48px
/// minimum minus both block paddings. Taller content grows it.
pub fn summary_min_content_block_px() -> f64 {
    SUMMARY_MIN_BLOCK_PX - 2.0 * SUMMARY_PADDING_BLOCK_PX
}

/// The chevron glyph's rotation: flipped while open.
pub fn chevron_rotation_deg(open: bool) -> f64 {
    if open {
        CHEVRON_OPEN_ROTATION_DEG
    } else {
        0.0
    }
}

/// A summary paragraph's block-end margin: 12px, except the last
/// paragraph, which has none.
pub fn paragraph_margin_block_end_px(last_child: bool) -> f64 {
    if last_child {
        0.0
    } else {
        PARAGRAPH_MARGIN_BLOCK_END_PX
    }
}

/// The summary title's font weight: 600, or inherited (`None`)
/// in the phone layout.
pub fn title_font_weight(phone: bool) -> Option<u32> {
    if phone {
        None
    } else {
        Some(TITLE_FONT_WEIGHT)
    }
}

/// The summary row gap: 16px, or 8px in the phone grid.
pub fn summary_gap_px(phone: bool) -> f64 {
    if phone {
        PHONE_SUMMARY_GAP_PX
    } else {
        SUMMARY_GAP_PX
    }
}

/// Where the phone chevron sits in the summary grid: row 1,
/// column 3, with the disclaimer spanning the full second row
/// (`grid-column: 1 / -1`).
pub fn phone_chevron_grid_area() -> (u32, u32) {
    (1, 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_surface_skips_the_phone_panel_card() {
        assert!(has_card_surface(false));
        assert!(!has_card_surface(true));
    }

    #[test]
    fn open_card_gains_bottom_padding_and_flips_the_chevron() {
        assert_eq!(card_padding_block_end_px(true), 16.0);
        assert_eq!(card_padding_block_end_px(false), 0.0);
        assert_eq!(chevron_rotation_deg(true), 180.0);
        assert_eq!(chevron_rotation_deg(false), 0.0);
    }

    #[test]
    fn summary_row_minimum_leaves_24_for_content() {
        assert_eq!(summary_min_content_block_px(), 24.0);
    }

    #[test]
    fn last_paragraph_has_no_bottom_margin() {
        assert_eq!(paragraph_margin_block_end_px(false), 12.0);
        assert_eq!(paragraph_margin_block_end_px(true), 0.0);
    }

    #[test]
    fn phone_layout_inherits_the_title_weight_and_tightens_the_gap() {
        assert_eq!(title_font_weight(false), Some(600));
        assert_eq!(title_font_weight(true), None);
        assert_eq!(summary_gap_px(false), 16.0);
        assert_eq!(summary_gap_px(true), 8.0);
        assert_eq!(phone_chevron_grid_area(), (1, 3));
    }
}
