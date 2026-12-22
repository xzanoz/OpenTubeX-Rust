//! The stylesheet geometry of `FtCommandPalette.css`
//! (`src/renderer/components/FtCommandPalette/FtCommandPalette.css`),
//! the command palette overlay: its backdrop, card, search row,
//! grouped results, and footer.
//!
//! Caller boundary: Vue rendering, the command data and selection,
//! the result window anchoring, `modalBackdropHandoff.js`, and the
//! theme properties (`--card-bg-color`, `--divider-color`,
//! `--primary-text-color`, `--secondary-text-color`,
//! `--primary-color`, `--accent-color`, the shape corners,
//! `--modal-backdrop-blur`, and the motion tokens) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! palette sits lower in full window stacking, each group's
//! results form one segmented list, and the footer disappears on
//! narrow screens.

/// Backdrop dim share of black and its stacking orders.
pub const BACKDROP_DIM_SHARE: f64 = 0.68;
pub const BACKDROP_Z_INDEX: i32 = 10002;
pub const BACKDROP_FULL_WINDOW_Z_INDEX: i32 = 1002;
/// Backdrop padding: the top is 14vb capped at 120px.
pub const BACKDROP_TOP_SHARE: f64 = 0.14;
pub const BACKDROP_TOP_MAX_PX: f64 = 120.0;
pub const BACKDROP_PADDING_BLOCK_END_PX: f64 = 24.0;
pub const BACKDROP_PADDING_INLINE_PX: f64 = 16.0;
/// Palette inline size cap, block size cap and floor, border.
pub const PALETTE_MAX_INLINE_PX: f64 = 680.0;
pub const PALETTE_MAX_BLOCK_PX: f64 = 680.0;
pub const PALETTE_MIN_BLOCK_PX: f64 = 260.0;
pub const PALETTE_BORDER_PX: f64 = 1.0;
/// Header grid: the search row plus a 44px close column.
pub const HEADER_CLOSE_COLUMN_PX: f64 = 44.0;
pub const HEADER_GAP_PX: f64 = 4.0;
pub const HEADER_PADDING_BLOCK_PX: f64 = 12.0;
pub const HEADER_PADDING_INLINE_START_PX: f64 = 14.0;
pub const HEADER_PADDING_INLINE_END_PX: f64 = 8.0;
/// Close button size.
pub const CLOSE_PX: f64 = 40.0;
/// Search row: icon column, gap, padding, input height, and the
/// card share of its background mix.
pub const SEARCH_ICON_COLUMN_PX: f64 = 20.0;
pub const SEARCH_GAP_PX: f64 = 10.0;
pub const SEARCH_PADDING_INLINE_START_PX: f64 = 16.0;
pub const SEARCH_PADDING_INLINE_END_PX: f64 = 12.0;
pub const SEARCH_INPUT_MIN_BLOCK_PX: f64 = 46.0;
pub const SEARCH_CARD_MIX: f64 = 0.88;
/// Results padding and group heading type and margins.
pub const RESULTS_PADDING_BLOCK_START_PX: f64 = 6.0;
pub const RESULTS_PADDING_BLOCK_END_PX: f64 = 10.0;
pub const GROUP_HEADING_FONT_PX: f64 = 11.0;
pub const GROUP_HEADING_MARGIN_BLOCK_START_PX: f64 = 12.0;
pub const GROUP_HEADING_MARGIN_BLOCK_END_PX: f64 = 6.0;
pub const GROUP_HEADING_PADDING_INLINE_PX: f64 = 20.0;
/// Option row: minimum height, margins, padding, gap, icon column.
pub const OPTION_MIN_BLOCK_PX: f64 = 48.0;
pub const OPTION_MARGIN_INLINE_PX: f64 = 8.0;
pub const OPTION_MARGIN_BLOCK_START_PX: f64 = 2.0;
pub const OPTION_PADDING_BLOCK_PX: f64 = 6.0;
pub const OPTION_PADDING_INLINE_PX: f64 = 12.0;
pub const OPTION_GAP_PX: f64 = 12.0;
pub const OPTION_ICON_COLUMN_PX: f64 = 22.0;
/// Option background mixes: resting text share, selected and
/// pressed primary shares.
pub const OPTION_TEXT_MIX: f64 = 0.05;
pub const OPTION_SELECTED_PRIMARY_MIX: f64 = 0.16;
pub const OPTION_ACTIVE_PRIMARY_MIX: f64 = 0.26;
/// Option icon and small text sizes.
pub const OPTION_ICON_FONT_PX: f64 = 16.0;
pub const OPTION_ICON_IMAGE_PX: f64 = 20.0;
pub const OPTION_SMALL_FONT_PX: f64 = 12.0;
/// Keyboard hint chip.
pub const KBD_MIN_INLINE_PX: f64 = 20.0;
pub const KBD_PADDING_BLOCK_PX: f64 = 4.0;
pub const KBD_PADDING_INLINE_PX: f64 = 6.0;
pub const KBD_FONT_PX: f64 = 11.0;
pub const KBD_CARD_MIX: f64 = 0.78;
/// Empty state margin and type.
pub const EMPTY_MARGIN_BLOCK_PX: f64 = 48.0;
pub const EMPTY_FONT_REM: f64 = 1.0625;
/// Footer padding, gap, and type.
pub const FOOTER_PADDING_BLOCK_PX: f64 = 9.0;
pub const FOOTER_PADDING_INLINE_PX: f64 = 18.0;
pub const FOOTER_GAP_PX: f64 = 14.0;
pub const FOOTER_FONT_PX: f64 = 11.0;
/// Enter and leave travel and scale.
pub const ENTER_SHIFT_PX: f64 = -8.0;
pub const ENTER_SCALE: f64 = 0.985;
/// Narrow-screen breakpoint and its backdrop padding.
pub const NARROW_MAX_WIDTH_PX: f64 = 520.0;
pub const NARROW_PADDING_PX: f64 = 12.0;
pub const NARROW_PADDING_INLINE_PX: f64 = 8.0;

/// The backdrop's stacking order, lower inside the full window
/// player.
pub fn backdrop_z_index(player_full_window: bool) -> i32 {
    if player_full_window {
        BACKDROP_FULL_WINDOW_Z_INDEX
    } else {
        BACKDROP_Z_INDEX
    }
}

/// The backdrop's top padding: 14vb capped at 120px.
pub fn backdrop_padding_block_start_px(viewport_block_px: f64) -> f64 {
    (BACKDROP_TOP_SHARE * viewport_block_px).min(BACKDROP_TOP_MAX_PX)
}

/// The palette's inline size: 680px, or the whole backdrop content
/// box when narrower.
pub fn palette_inline_px(available_inline_px: f64) -> f64 {
    PALETTE_MAX_INLINE_PX.min(available_inline_px)
}

/// The palette's maximum block size: 680px, or the viewport minus
/// the backdrop top padding and 48px.
pub fn palette_max_block_px(viewport_block_px: f64) -> f64 {
    let room = viewport_block_px - backdrop_padding_block_start_px(viewport_block_px) - 48.0;
    PALETTE_MAX_BLOCK_PX.min(room)
}

/// Whether the narrow layout applies.
pub fn narrow(viewport_width_px: f64) -> bool {
    viewport_width_px <= NARROW_MAX_WIDTH_PX
}

/// The narrow palette's maximum block size: the dynamic viewport
/// minus both safe areas and 24px.
pub fn narrow_palette_max_block_px(
    viewport_block_px: f64,
    safe_top_px: f64,
    safe_bottom_px: f64,
) -> f64 {
    viewport_block_px - safe_top_px - safe_bottom_px - 24.0
}

/// The footer hides on narrow screens.
pub fn footer_shown(viewport_width_px: f64) -> bool {
    !narrow(viewport_width_px)
}

/// An option's corner token: the large-increased corner on the
/// segmented list's outer ends and on the selected option, the
/// medium corner while pressed, the extra-small corner inside.
pub fn option_radius_token(
    first: bool,
    last: bool,
    selected: bool,
    active: bool,
    disabled: bool,
) -> &'static str {
    if active && !disabled {
        "--shape-corner-medium"
    } else if selected || first || last {
        "--shape-corner-large-increased"
    } else {
        "--shape-corner-extra-small"
    }
}

/// An option's background mix: the primary share when selected or
/// pressed, the resting text share otherwise. Pressing a disabled
/// option changes nothing.
pub fn option_background_mix(selected: bool, active: bool, disabled: bool) -> f64 {
    if active && !disabled {
        OPTION_ACTIVE_PRIMARY_MIX
    } else if selected {
        OPTION_SELECTED_PRIMARY_MIX
    } else {
        OPTION_TEXT_MIX
    }
}

/// An option's cursor.
pub fn option_cursor(disabled: bool) -> &'static str {
    if disabled {
        "not-allowed"
    } else {
        "pointer"
    }
}

/// Animations stop under reduced motion; leaving also blocks
/// pointer events.
pub fn animation_shown(reduced_motion: bool) -> bool {
    !reduced_motion
}

pub fn pointer_events(leaving: bool) -> &'static str {
    if leaving {
        "none"
    } else {
        "auto"
    }
}

/// The search row's content inline size: the icon column, gap,
/// both paddings, and both borders come off its width.
pub fn search_content_inline_px(row_inline_px: f64) -> f64 {
    row_inline_px
        - SEARCH_ICON_COLUMN_PX
        - SEARCH_GAP_PX
        - SEARCH_PADDING_INLINE_START_PX
        - SEARCH_PADDING_INLINE_END_PX
        - 2.0 * PALETTE_BORDER_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backdrop_and_palette_sizing() {
        assert_eq!(backdrop_z_index(false), 10002);
        assert_eq!(backdrop_z_index(true), 1002);
        assert_eq!(backdrop_padding_block_start_px(1000.0), 120.0);
        assert_eq!(backdrop_padding_block_start_px(500.0), 70.0);
        assert_eq!(palette_inline_px(900.0), 680.0);
        assert_eq!(palette_inline_px(500.0), 500.0);
        assert_eq!(palette_max_block_px(1000.0), 680.0);
        assert_eq!(palette_max_block_px(600.0), 600.0 - 84.0 - 48.0);
    }

    #[test]
    fn narrow_layout_drops_the_footer() {
        assert!(narrow(520.0));
        assert!(!narrow(521.0));
        assert!(!footer_shown(480.0));
        assert!(footer_shown(800.0));
        assert_eq!(narrow_palette_max_block_px(700.0, 20.0, 10.0), 646.0);
    }

    #[test]
    fn option_corners_form_a_segmented_list() {
        assert_eq!(
            option_radius_token(true, false, false, false, false),
            "--shape-corner-large-increased"
        );
        assert_eq!(
            option_radius_token(false, true, false, false, false),
            "--shape-corner-large-increased"
        );
        assert_eq!(
            option_radius_token(false, false, false, false, false),
            "--shape-corner-extra-small"
        );
        assert_eq!(
            option_radius_token(false, false, true, false, false),
            "--shape-corner-large-increased"
        );
        assert_eq!(
            option_radius_token(true, true, true, true, false),
            "--shape-corner-medium"
        );
        assert_eq!(
            option_radius_token(false, false, false, true, true),
            "--shape-corner-extra-small"
        );
    }

    #[test]
    fn option_background_and_cursor() {
        assert_eq!(option_background_mix(false, false, false), 0.05);
        assert_eq!(option_background_mix(true, false, false), 0.16);
        assert_eq!(option_background_mix(true, true, false), 0.26);
        assert_eq!(option_background_mix(false, true, true), 0.05);
        assert_eq!(option_cursor(true), "not-allowed");
        assert_eq!(option_cursor(false), "pointer");
        assert!(!animation_shown(true));
        assert_eq!(pointer_events(true), "none");
        assert_eq!(pointer_events(false), "auto");
        assert_eq!(search_content_inline_px(600.0), 540.0);
    }
}
