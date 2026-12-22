//! The stylesheet geometry of `FtAddToPlaylistDropdown.scss`
//! (`src/renderer/components/FtAddToPlaylistDropdown/FtAddToPlaylistDropdown.scss`),
//! the add-to-playlist dropdown and its phone picker variant.
//!
//! Caller boundary: Vue rendering, the playlist data and which
//! rows refuse media from other sites, the bottom sheet host, and
//! the theme custom properties (`--primary-color`,
//! `--card-bg-color`, `--border-color`, `--shape-corner-medium`,
//! `--shape-corner-extra-small`, `--motion-fast-effects`,
//! `--motion-fast-spatial`, `--phone-touch-target`,
//! `--phone-viewport-height`, `--content-filter`) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: a
//! refused row keeps a transparent background and the medium
//! radius even hovered or pressed, and the compact 36px search
//! field applies only with a fine pointer and no coarse pointer.

/// Dropdown minimum inline size.
pub const MIN_INLINE_PX: f64 = 260.0;
/// Header block-start and inline padding.
pub const HEADER_PADDING_BLOCK_START_PX: f64 = 12.0;
pub const HEADER_PADDING_INLINE_PX: f64 = 16.0;

/// Playlist list maximum block size, its block-end border width,
/// and the share of the border color mixed into that border.
pub const LIST_MAX_BLOCK_PX: f64 = 300.0;
pub const LIST_BORDER_BLOCK_END_PX: f64 = 1.0;
pub const LIST_BORDER_MIX: f64 = 0.45;
/// Inset padding of the list content, so rows sit rounded inside
/// the menu edge.
pub const LIST_CONTENT_PADDING_PX: f64 = 4.0;

/// Row gap, block padding, and inline padding.
pub const ROW_GAP_PX: f64 = 12.0;
pub const ROW_PADDING_BLOCK_PX: f64 = 8.0;
pub const ROW_PADDING_INLINE_PX: f64 = 12.0;
/// Share of the primary color mixed into a row background while
/// hovered or focus-visible, and while pressed.
pub const ROW_HOVER_PRIMARY_MIX: f64 = 0.16;
pub const ROW_ACTIVE_PRIMARY_MIX: f64 = 0.26;
/// Opacity of a refused row.
pub const REFUSED_OPACITY: f64 = 0.6;

/// Thumbnail size and the blur radius of a blurred thumbnail.
pub const THUMBNAIL_INLINE_PX: f64 = 48.0;
pub const THUMBNAIL_BLOCK_PX: f64 = 27.0;
pub const THUMBNAIL_BLUR_PX: f64 = 5.0;
/// Details column gap, playlist name maximum inline size, and
/// video count font size and opacity.
pub const DETAILS_GAP_PX: f64 = 2.0;
pub const NAME_MAX_INLINE_PX: f64 = 240.0;
pub const VIDEO_COUNT_FONT_PX: f64 = 11.0;
pub const VIDEO_COUNT_OPACITY: f64 = 0.7;

/// Create row gap, minimum block size, and margin; in the phone
/// picker its padding instead.
pub const CREATE_GAP_PX: f64 = 12.0;
pub const CREATE_MIN_BLOCK_PX: f64 = 40.0;
pub const CREATE_MARGIN_PX: f64 = 4.0;
pub const PHONE_CREATE_PADDING_PX: f64 = 16.0;

/// Search field block-start margin and inline padding, and the
/// compact control height under a fine pointer only.
pub const SEARCH_MARGIN_BLOCK_START_PX: f64 = 12.0;
pub const SEARCH_PADDING_INLINE_PX: f64 = 12.0;
pub const SEARCH_COMPACT_HEIGHT_PX: f64 = 36.0;

/// Phone picker search margins and padding, and the fallback
/// phone touch target when `--phone-touch-target` is unset.
pub const PHONE_SEARCH_MARGIN_BLOCK_START_PX: f64 = 7.0;
pub const PHONE_SEARCH_PADDING_BLOCK_START_PX: f64 = 10.0;
pub const PHONE_SEARCH_PADDING_INLINE_PX: f64 = 10.0;
pub const PHONE_TOUCH_TARGET_FALLBACK_PX: f64 = 48.0;
/// Share of the phone viewport height the portrait bottom sheet
/// may take, leaving the page in view above it.
pub const PORTRAIT_SHEET_MAX_VIEWPORT_SHARE: f64 = 0.75;

/// The primary-color share of a row's background, when it is a
/// `color-mix` of the primary color into the card background:
/// pressed rows strongest, hovered or focus-visible rows weaker,
/// and refused or idle rows transparent instead.
pub fn row_background_primary_mix(
    refused: bool,
    active: bool,
    hover_or_focus_visible: bool,
) -> Option<f64> {
    if refused {
        None
    } else if active {
        Some(ROW_ACTIVE_PRIMARY_MIX)
    } else if hover_or_focus_visible {
        Some(ROW_HOVER_PRIMARY_MIX)
    } else {
        None
    }
}

/// A row's corner radius token: the extra-small token while
/// pressed, except refused rows keep the medium token.
pub fn row_radius_token(refused: bool, active: bool) -> &'static str {
    if active && !refused {
        "--shape-corner-extra-small"
    } else {
        "--shape-corner-medium"
    }
}

/// A row's cursor and opacity: refused rows are dimmed and show
/// `not-allowed`.
pub fn row_cursor(refused: bool) -> &'static str {
    if refused {
        "not-allowed"
    } else {
        "pointer"
    }
}

pub fn row_opacity(refused: bool) -> f64 {
    if refused {
        REFUSED_OPACITY
    } else {
        1.0
    }
}

/// The playlist list's maximum block size: 300px, or unbounded
/// in the phone picker where the list flexes instead.
pub fn list_max_block_px(phone_picker: bool) -> Option<f64> {
    (!phone_picker).then_some(LIST_MAX_BLOCK_PX)
}

/// The playlist name's maximum inline size: 240px with ellipsis,
/// or unbounded and wrapping in the phone picker.
pub fn name_max_inline_px(phone_picker: bool) -> Option<f64> {
    (!phone_picker).then_some(NAME_MAX_INLINE_PX)
}

/// The search field's control height when this stylesheet sets
/// it: 36px only outside the phone picker, with a fine pointer
/// and no coarse pointer. `None` leaves the caller's height.
pub fn search_control_height_px(
    phone_picker: bool,
    any_pointer_fine: bool,
    any_pointer_coarse: bool,
) -> Option<f64> {
    (any_pointer_fine && !any_pointer_coarse && !phone_picker).then_some(SEARCH_COMPACT_HEIGHT_PX)
}

/// A phone picker row's minimum block size: the touch target
/// token, or its 48px fallback.
pub fn phone_row_min_block_px(touch_target_px: Option<f64>) -> f64 {
    touch_target_px.unwrap_or(PHONE_TOUCH_TARGET_FALLBACK_PX)
}

/// The portrait bottom sheet's maximum block size: 75% of the
/// phone viewport height token, or of the full dynamic viewport
/// block size when the token is unset. Landscape is unbounded
/// by this stylesheet.
pub fn portrait_sheet_max_block_px(
    portrait: bool,
    phone_viewport_height_px: Option<f64>,
    dynamic_viewport_block_px: f64,
) -> Option<f64> {
    portrait.then_some(
        phone_viewport_height_px.unwrap_or(dynamic_viewport_block_px)
            * PORTRAIT_SHEET_MAX_VIEWPORT_SHARE,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_background_mixes_by_state_but_never_when_refused() {
        assert_eq!(row_background_primary_mix(false, true, true), Some(0.26));
        assert_eq!(row_background_primary_mix(false, false, true), Some(0.16));
        assert_eq!(row_background_primary_mix(false, false, false), None);
        assert_eq!(row_background_primary_mix(true, true, true), None);
        assert_eq!(row_background_primary_mix(true, false, true), None);
    }

    #[test]
    fn refused_rows_keep_radius_cursor_and_dimming() {
        assert_eq!(row_radius_token(false, true), "--shape-corner-extra-small");
        assert_eq!(row_radius_token(true, true), "--shape-corner-medium");
        assert_eq!(row_radius_token(false, false), "--shape-corner-medium");
        assert_eq!(row_cursor(true), "not-allowed");
        assert_eq!(row_cursor(false), "pointer");
        assert_eq!(row_opacity(true), 0.6);
        assert_eq!(row_opacity(false), 1.0);
    }

    #[test]
    fn phone_picker_unbounds_list_and_name() {
        assert_eq!(list_max_block_px(false), Some(300.0));
        assert_eq!(list_max_block_px(true), None);
        assert_eq!(name_max_inline_px(false), Some(240.0));
        assert_eq!(name_max_inline_px(true), None);
    }

    #[test]
    fn compact_search_needs_fine_pointer_only_outside_phone() {
        assert_eq!(search_control_height_px(false, true, false), Some(36.0));
        assert_eq!(search_control_height_px(false, true, true), None);
        assert_eq!(search_control_height_px(false, false, false), None);
        assert_eq!(search_control_height_px(true, true, false), None);
    }

    #[test]
    fn phone_row_uses_touch_target_or_fallback() {
        assert_eq!(phone_row_min_block_px(Some(52.0)), 52.0);
        assert_eq!(phone_row_min_block_px(None), 48.0);
    }

    #[test]
    fn portrait_sheet_takes_three_quarters_of_the_viewport() {
        assert_eq!(
            portrait_sheet_max_block_px(true, Some(800.0), 900.0),
            Some(600.0)
        );
        assert_eq!(portrait_sheet_max_block_px(true, None, 800.0), Some(600.0));
        assert_eq!(portrait_sheet_max_block_px(false, Some(800.0), 800.0), None);
    }
}
