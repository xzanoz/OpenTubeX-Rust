//! The stylesheet geometry of `FtPrompt.css`
//! (`src/renderer/components/FtPrompt/FtPrompt.css`), the modal
//! prompt overlay and its card sizes.
//!
//! Caller boundary: rendering the prompt, focus handling, the
//! backdrop blur and dim handoff, and the motion tokens stay with
//! the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the dim fades on its own layer instead of fading the
//! backdrop (which flickers on Android), a leaving prompt takes
//! no pointer events, and on phone-sized windows every card
//! variant collapses to the full width with safe-area padding.

/// Backdrop dim alpha and the card shadow (offset, blur, alpha).
pub const BACKDROP_ALPHA: f64 = 0.7;
pub const CARD_SHADOW_OFFSET_PX: f64 = 12.0;
pub const CARD_SHADOW_BLUR_PX: f64 = 40.0;
pub const CARD_SHADOW_ALPHA: f64 = 0.38;
/// Stacking: above playlist info, and higher still over a
/// full-window player.
pub const Z_INDEX: i32 = 201;
pub const Z_INDEX_PLAYER_FULL_WINDOW: i32 = 1001;
/// Overlay padding and the card's inline padding, which inner
/// scrollers reach into so their scrollbar sits at the card edge.
pub const PADDING_PX: f64 = 15.0;
pub const CARD_PADDING_INLINE_PX: f64 = 16.0;
pub const CARD_MAX_BLOCK_PERCENT: f64 = 95.0;
/// Fixed footer and scroller content top padding.
pub const FOOTER_PADDING_BLOCK_START_PX: f64 = 12.0;
/// Card enter and leave transforms: (scale, translate Y px). The
/// enter keyframe only sets `from`, so it settles at identity.
pub const CARD_ENTER: (f64, f64) = (0.9, 16.0);
pub const CARD_LEAVE: (f64, f64) = (0.95, 8.0);
/// Autosize and plain card widths, in percent of the overlay.
pub const AUTOSIZE_MAX_PERCENT: f64 = 95.0;
pub const PLAIN_PERCENT: f64 = 95.0;
pub const PLAIN_INSET_INLINE_START_PERCENT: f64 = 2.5;
/// Option prompts cap at a readable measure, in em, so long
/// confirmation questions wrap instead of stretching.
pub const OPTION_MAX_EM: f64 = 40.0;
pub const READABLE_MAX_EM: f64 = 50.0;
/// Slim cards: narrower, with their own block padding.
pub const SLIM_MAX_PERCENT: f64 = 70.0;
pub const SLIM_INSET_INLINE_START_PERCENT: f64 = 15.0;
pub const SLIM_PADDING_BLOCK_PX: f64 = 10.0;
/// Slim breakpoints: padding shrinks at 680px, width grows and
/// the inset shrinks at 500px.
pub const SLIM_PADDING_MAX_WIDTH_PX: f64 = 680.0;
pub const SLIM_PADDING_BLOCK_SMALL_PX: f64 = 5.0;
pub const SLIM_WIDE_MAX_WIDTH_PX: f64 = 500.0;
pub const SLIM_MAX_PERCENT_SMALL: f64 = 80.0;
pub const SLIM_INSET_INLINE_START_SMALL_PERCENT: f64 = 10.0;
/// Phone-sized windows (either dimension at or below 600px) get
/// the full-bleed card and safe-area padding.
pub const PHONE_MAX_PX: f64 = 600.0;
pub const PHONE_CARD_PADDING_INLINE_PX: f64 = 12.0;
pub const PHONE_CARD_PADDING_BLOCK_PX: f64 = 12.0;
pub const PHONE_MIN_PADDING_PX: f64 = 8.0;
/// Short landscape windows shrink the fixed heading and footer.
pub const LANDSCAPE_FOOTER_PADDING_BLOCK_START_PX: f64 = 8.0;
pub const LANDSCAPE_HEADING_FONT_REM: f64 = 1.25;

/// The prompt's stacking level.
pub fn z_index(player_full_window: bool) -> i32 {
    if player_full_window {
        Z_INDEX_PLAYER_FULL_WINDOW
    } else {
        Z_INDEX
    }
}

/// Whether the phone layout applies: width or height at or below
/// 600px.
pub fn phone_layout(width_px: f64, height_px: f64) -> bool {
    width_px <= PHONE_MAX_PX || height_px <= PHONE_MAX_PX
}

/// Whether the short-landscape shrink applies.
pub fn short_landscape(landscape: bool, height_px: f64) -> bool {
    landscape && height_px <= PHONE_MAX_PX
}

/// The card's inline padding for the window size.
pub fn card_padding_inline_px(width_px: f64, height_px: f64) -> f64 {
    if phone_layout(width_px, height_px) {
        PHONE_CARD_PADDING_INLINE_PX
    } else {
        CARD_PADDING_INLINE_PX
    }
}

/// A scroller's inline margin: negative card padding, so it
/// reaches the card edge; its own padding matches.
pub fn scroller_margin_inline_px(width_px: f64, height_px: f64) -> f64 {
    -card_padding_inline_px(width_px, height_px)
}

/// A slim card's maximum width percent and inline start inset
/// percent for a non-autosize card, by window width. The phone
/// layout overrides both to full width; see [`phone_layout`].
pub fn slim_geometry_percent(width_px: f64) -> (f64, f64) {
    if width_px <= SLIM_WIDE_MAX_WIDTH_PX {
        (
            SLIM_MAX_PERCENT_SMALL,
            SLIM_INSET_INLINE_START_SMALL_PERCENT,
        )
    } else {
        (SLIM_MAX_PERCENT, SLIM_INSET_INLINE_START_PERCENT)
    }
}

/// A slim card's block padding by window width.
pub fn slim_padding_block_px(width_px: f64) -> f64 {
    if width_px <= SLIM_PADDING_MAX_WIDTH_PX {
        SLIM_PADDING_BLOCK_SMALL_PX
    } else {
        SLIM_PADDING_BLOCK_PX
    }
}

/// An option prompt's maximum inline size in px: the percent cap
/// (95%, or 100% in the phone layout) against the 40em measure.
/// In wide phone windows the em cap keeps it readable.
pub fn option_max_inline_px(
    overlay_inline_px: f64,
    width_px: f64,
    height_px: f64,
    em_px: f64,
) -> f64 {
    let percent = if phone_layout(width_px, height_px) {
        100.0
    } else {
        AUTOSIZE_MAX_PERCENT
    };
    (overlay_inline_px * percent / 100.0).min(OPTION_MAX_EM * em_px)
}

/// The card's maximum block size percent: 95%, or the full
/// height in the phone layout.
pub fn card_max_block_percent(width_px: f64, height_px: f64) -> f64 {
    if phone_layout(width_px, height_px) {
        100.0
    } else {
        CARD_MAX_BLOCK_PERCENT
    }
}

/// Phone overlay padding on one side: at least 8px, or the
/// safe-area inset when larger.
pub fn phone_padding_px(safe_area_inset_px: f64) -> f64 {
    PHONE_MIN_PADDING_PX.max(safe_area_inset_px)
}

/// The fixed footer's top padding, shrunk in short landscape.
pub fn footer_padding_block_start_px(landscape: bool, height_px: f64) -> f64 {
    if short_landscape(landscape, height_px) {
        LANDSCAPE_FOOTER_PADDING_BLOCK_START_PX
    } else {
        FOOTER_PADDING_BLOCK_START_PX
    }
}

/// Whether the prompt takes pointer events: a leaving prompt
/// lets clicks through while it animates out.
pub fn pointer_events(leaving: bool) -> bool {
    !leaving
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stacking_and_phone_breakpoint() {
        assert_eq!(z_index(false), 201);
        assert_eq!(z_index(true), 1001);
        assert!(phone_layout(600.0, 900.0));
        assert!(phone_layout(1200.0, 600.0));
        assert!(!phone_layout(601.0, 601.0));
        assert!(short_landscape(true, 600.0));
        assert!(!short_landscape(false, 600.0));
        assert!(!short_landscape(true, 601.0));
    }

    #[test]
    fn card_padding_and_scroller_reach() {
        assert_eq!(card_padding_inline_px(1200.0, 900.0), 16.0);
        assert_eq!(card_padding_inline_px(500.0, 900.0), 12.0);
        assert_eq!(scroller_margin_inline_px(1200.0, 900.0), -16.0);
        assert_eq!(scroller_margin_inline_px(1200.0, 500.0), -12.0);
        assert_eq!(card_max_block_percent(1200.0, 900.0), 95.0);
        assert_eq!(card_max_block_percent(500.0, 900.0), 100.0);
    }

    #[test]
    fn slim_card_geometry() {
        assert_eq!(slim_geometry_percent(1200.0), (70.0, 15.0));
        assert_eq!(slim_geometry_percent(500.0), (80.0, 10.0));
        assert_eq!(slim_padding_block_px(1200.0), 10.0);
        assert_eq!(slim_padding_block_px(680.0), 5.0);
        assert_eq!(slim_padding_block_px(681.0), 10.0);
    }

    #[test]
    fn option_cap_safe_area_and_footer() {
        assert_eq!(option_max_inline_px(1000.0, 1200.0, 900.0, 16.0), 640.0);
        assert_eq!(option_max_inline_px(500.0, 1200.0, 900.0, 16.0), 475.0);
        // Wide but short: full percent cap, em cap still wins.
        assert_eq!(option_max_inline_px(1000.0, 1200.0, 500.0, 16.0), 640.0);
        assert_eq!(phone_padding_px(0.0), 8.0);
        assert_eq!(phone_padding_px(24.0), 24.0);
        assert_eq!(footer_padding_block_start_px(true, 500.0), 8.0);
        assert_eq!(footer_padding_block_start_px(false, 500.0), 12.0);
        assert!(!pointer_events(true));
        assert!(pointer_events(false));
    }
}
