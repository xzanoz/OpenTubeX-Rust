//! The stylesheet geometry of `WatchVideoPlaylist.css`
//! (`src/renderer/components/WatchVideoPlaylist/WatchVideoPlaylist.css`):
//! the watch playlist card and its fullscreen and phone forms,
//! the seekable progress bar with its hover preview, and the
//! segmented item rows.
//!
//! Caller boundary: Vue rendering, the playlist data and current
//! index, which row carries the play icon, the preview position,
//! and the theme custom properties (`--panel-resize-size`,
//! `--playlist-preview-max-inline-size`, `--card-padding-inline`,
//! `--scrollbar-track-width`, `--phone-touch-target`,
//! `--accent-color`, `--shape-corner-*`, `--motion-*`) stay with
//! the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: a coarse or absent pointer hides the preview and
//! keeps the bar expanded; the current row is found by the play
//! icon in its index area, not a class; and the last row's
//! corners use `:nth-last-child(1 of .playlistItem)` so overlay
//! scrollbar elements after it do not steal the rounding.

/// Title row gap, bottom margin, and top padding.
pub const TITLE_ROW_GAP_PX: f64 = 10.0;
pub const TITLE_ROW_MARGIN_BLOCK_END_PX: f64 = 4.0;
pub const TITLE_ROW_PADDING_BLOCK_START_PX: f64 = 8.0;
/// Channel name size; the collapsed index pulls up by 6px.
pub const CHANNEL_NAME_FONT_PX: f64 = 15.0;
pub const COLLAPSED_INDEX_MARGIN_BLOCK_END_PX: f64 = -6.0;
/// Progress bar container start margin and block padding.
pub const PROGRESS_CONTAINER_MARGIN_INLINE_START_PX: f64 = 10.0;
pub const PROGRESS_CONTAINER_PADDING_BLOCK_PX: f64 = 8.0;
/// Progress bar block size at rest and expanded; expanding
/// pulls the margins in by half the growth so nothing shifts.
pub const PROGRESS_BAR_BLOCK_PX: f64 = 6.0;
pub const PROGRESS_BAR_EXPANDED_BLOCK_PX: f64 = 12.0;
pub const PROGRESS_BAR_EXPANDED_MARGIN_BLOCK_PX: f64 = -3.0;
/// Current tick width.
pub const CURRENT_TICK_INLINE_PX: f64 = 3.0;
/// Hover preview offset above the bar and its stacking order.
pub const PREVIEW_INSET_BLOCK_START_PX: f64 = -65.0;
pub const PREVIEW_Z_INDEX: i32 = 10;
/// Preview tooltip padding, gap, type, and title cap.
pub const PREVIEW_PADDING_BLOCK_PX: f64 = 8.0;
pub const PREVIEW_PADDING_INLINE_PX: f64 = 12.0;
pub const PREVIEW_GAP_PX: f64 = 8.0;
pub const PREVIEW_FONT_PX: f64 = 12.0;
pub const PREVIEW_TITLE_FONT_PX: f64 = 11.0;
pub const PREVIEW_TITLE_MAX_INLINE_PX: f64 = 240.0;
/// Preview thumbnail size, and its smaller size under 768px.
pub const PREVIEW_THUMB_INLINE_PX: f64 = 48.0;
pub const PREVIEW_THUMB_BLOCK_PX: f64 = 36.0;
pub const PREVIEW_THUMB_SMALL_INLINE_PX: f64 = 32.0;
pub const PREVIEW_THUMB_SMALL_BLOCK_PX: f64 = 24.0;
/// Preview title inline size at the two narrow breakpoints.
pub const PREVIEW_TITLE_NARROW_PX: f64 = 200.0;
pub const PREVIEW_TITLE_NARROWEST_PX: f64 = 150.0;
/// Playlist button padding, size, and the negative top margin
/// that overlaps it into the header area.
pub const BUTTON_PADDING_PX: f64 = 10.0;
pub const BUTTON_FONT_PX: f64 = 20.0;
pub const BUTTON_MARGIN_BLOCK_START_PX: f64 = -25.0;
/// Collapse button in the title row.
pub const COLLAPSE_BUTTON_PX: f64 = 32.0;
pub const COLLAPSE_BUTTON_FONT_PX: f64 = 16.0;
/// Items viewport: `var(--panel-resize-size, 360px)`, never
/// under 180px in the card.
pub const ITEMS_DEFAULT_BLOCK_PX: f64 = 360.0;
pub const ITEMS_MIN_BLOCK_PX: f64 = 180.0;
/// Fullscreen content padding; short landscape tightens it.
pub const FULLSCREEN_PADDING_BLOCK_START_PX: f64 = 8.0;
pub const FULLSCREEN_PADDING_BLOCK_END_PX: f64 = 16.0;
pub const FULLSCREEN_PADDING_INLINE_PX: f64 = 16.0;
pub const LANDSCAPE_PADDING_BLOCK_START_PX: f64 = 4.0;
pub const LANDSCAPE_PADDING_BLOCK_END_PX: f64 = 8.0;
pub const LANDSCAPE_PADDING_INLINE_PX: f64 = 8.0;
/// Dock header height, gap, padding, and its translucent black
/// background and white bottom border alphas.
pub const DOCK_HEADER_BLOCK_PX: f64 = 52.0;
pub const DOCK_HEADER_GAP_PX: f64 = 9.0;
pub const DOCK_HEADER_PADDING_INLINE_START_PX: f64 = 16.0;
pub const DOCK_HEADER_PADDING_INLINE_END_PX: f64 = 8.0;
pub const DOCK_HEADER_BG_ALPHA: f64 = 0.52;
pub const DOCK_HEADER_BORDER_ALPHA: f64 = 0.1;
/// Dock close button size and hover wash alpha.
pub const DOCK_CLOSE_PX: f64 = 36.0;
pub const DOCK_CLOSE_HOVER_ALPHA: f64 = 0.2;
/// Row index track cap and the gap under every row but the last.
pub const ROW_INDEX_TRACK_MAX_PX: f64 = 50.0;
pub const ROW_MARGIN_BLOCK_END_PX: f64 = 2.0;
/// Row background mixes: primary text for resting and hovered
/// rows, primary color for the current row and its hover.
pub const ROW_PRIMARY_TEXT_MIX: f64 = 0.06;
pub const ROW_HOVER_PRIMARY_TEXT_MIX: f64 = 0.14;
pub const CURRENT_ROW_PRIMARY_MIX: f64 = 0.24;
pub const CURRENT_ROW_HOVER_PRIMARY_MIX: f64 = 0.32;
/// Icon button hover mix inside a row.
pub const ICON_HOVER_PRIMARY_TEXT_MIX: f64 = 0.12;
/// Video info offset inside a row.
pub const VIDEO_INFO_MARGIN_INLINE_START_PX: f64 = 30.0;
pub const VIDEO_INFO_INSET_BLOCK_END_PX: f64 = 7.0;
/// Fullscreen title clamp, in lines.
pub const FULLSCREEN_TITLE_LINES: u32 = 2;
/// Short landscape row index track and thumbnail size.
pub const LANDSCAPE_INDEX_TRACK_PX: f64 = 32.0;
pub const LANDSCAPE_THUMBNAIL_INLINE_PX: f64 = 80.0;
pub const LANDSCAPE_THUMBNAIL_BLOCK_PX: f64 = 45.0;
/// Default phone touch target: `var(--phone-touch-target, 48px)`.
pub const PHONE_TOUCH_TARGET_PX: f64 = 48.0;

/// Whether the progress bar shows expanded: hover expansion, or
/// always when the primary pointer is coarse or absent, since
/// there is no hover to expand it.
pub fn progress_bar_expanded(expanded_class: bool, coarse_or_no_pointer: bool) -> bool {
    expanded_class || coarse_or_no_pointer
}

/// Progress bar block size and block margin for its state.
pub fn progress_bar_geometry(expanded: bool) -> (f64, f64) {
    if expanded {
        (
            PROGRESS_BAR_EXPANDED_BLOCK_PX,
            PROGRESS_BAR_EXPANDED_MARGIN_BLOCK_PX,
        )
    } else {
        (PROGRESS_BAR_BLOCK_PX, 0.0)
    }
}

/// A progress tick's opacity. The current tick is 0.8 at rest
/// and full when expanded; other ticks only get an opacity, 0.5,
/// while expanded, and are unset otherwise.
pub fn tick_opacity(expanded: bool, current: bool) -> Option<f64> {
    match (expanded, current) {
        (true, true) => Some(1.0),
        (true, false) => Some(0.5),
        (false, true) => Some(0.8),
        (false, false) => None,
    }
}

/// Whether the hover preview shows: never without a fine
/// pointer to hover with.
pub fn preview_shown(coarse_or_no_pointer: bool) -> bool {
    !coarse_or_no_pointer
}

/// Preview thumbnail size by viewport width: smaller at and
/// below 768px.
pub fn preview_thumbnail_px(width_px: f64) -> (f64, f64) {
    if width_px <= 768.0 {
        (PREVIEW_THUMB_SMALL_INLINE_PX, PREVIEW_THUMB_SMALL_BLOCK_PX)
    } else {
        (PREVIEW_THUMB_INLINE_PX, PREVIEW_THUMB_BLOCK_PX)
    }
}

/// Preview title inline size by viewport width: capped at
/// 240px in the grid, fixed 200px at and below 768px, 150px at
/// and below 500px.
pub fn preview_title_inline_px(width_px: f64) -> f64 {
    if width_px <= 500.0 {
        PREVIEW_TITLE_NARROWEST_PX
    } else if width_px <= 768.0 {
        PREVIEW_TITLE_NARROW_PX
    } else {
        PREVIEW_TITLE_MAX_INLINE_PX
    }
}

/// The items viewport block size in the card: the resize size
/// or 360px, floored at 180px. Fullscreen and phone forms flex
/// with a zero basis instead, so they return `None` here.
pub fn items_block_px(fullscreen_or_phone: bool, panel_resize_px: Option<f64>) -> Option<f64> {
    if fullscreen_or_phone {
        None
    } else {
        Some(
            panel_resize_px
                .unwrap_or(ITEMS_DEFAULT_BLOCK_PX)
                .max(ITEMS_MIN_BLOCK_PX),
        )
    }
}

/// A row's background: which color is mixed in, and how much.
/// The current row, found by its play icon, mixes the primary
/// color; other rows mix the primary text color. Hover deepens
/// either mix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowBackground {
    PrimaryText(f64),
    Primary(f64),
}

pub fn row_background(current: bool, hover: bool) -> RowBackground {
    match (current, hover) {
        (true, true) => RowBackground::Primary(CURRENT_ROW_HOVER_PRIMARY_MIX),
        (true, false) => RowBackground::Primary(CURRENT_ROW_PRIMARY_MIX),
        (false, true) => RowBackground::PrimaryText(ROW_HOVER_PRIMARY_TEXT_MIX),
        (false, false) => RowBackground::PrimaryText(ROW_PRIMARY_TEXT_MIX),
    }
}

/// Row corner radius tokens, start pair then end pair: only the
/// group's outer corners are large.
pub fn row_radius_tokens(first: bool, last: bool) -> (&'static str, &'static str) {
    let large = "--shape-corner-large-increased";
    let tight = "--shape-corner-extra-small";
    (
        if first { large } else { tight },
        if last { large } else { tight },
    )
}

/// The gap under a row: every row but the last.
pub fn row_margin_block_end_px(last: bool) -> f64 {
    if last {
        0.0
    } else {
        ROW_MARGIN_BLOCK_END_PX
    }
}

/// Whether the channel separator and playlist index hide: in
/// the phone or fullscreen form when either dimension is at
/// most 600px.
pub fn channel_and_index_hidden(phone_or_fullscreen: bool, width_px: f64, height_px: f64) -> bool {
    phone_or_fullscreen && (width_px <= 600.0 || height_px <= 600.0)
}

/// Whether the short-landscape fullscreen rules apply:
/// landscape, at most 600px tall.
pub fn short_landscape(landscape: bool, height_px: f64) -> bool {
    landscape && height_px <= 600.0
}

/// Fullscreen content padding, block start, block end, inline:
/// tightened in short landscape.
pub fn fullscreen_content_padding(landscape: bool, height_px: f64) -> (f64, f64, f64) {
    if short_landscape(landscape, height_px) {
        (
            LANDSCAPE_PADDING_BLOCK_START_PX,
            LANDSCAPE_PADDING_BLOCK_END_PX,
            LANDSCAPE_PADDING_INLINE_PX,
        )
    } else {
        (
            FULLSCREEN_PADDING_BLOCK_START_PX,
            FULLSCREEN_PADDING_BLOCK_END_PX,
            FULLSCREEN_PADDING_INLINE_PX,
        )
    }
}

/// A playlist button's size in short landscape fullscreen: the
/// phone touch target, with its overlap margin removed. `None`
/// outside that state, where padding alone sizes it.
pub fn landscape_button_px(
    fullscreen: bool,
    landscape: bool,
    height_px: f64,
    touch_target_px: Option<f64>,
) -> Option<f64> {
    (fullscreen && short_landscape(landscape, height_px))
        .then_some(touch_target_px.unwrap_or(PHONE_TOUCH_TARGET_PX))
}

/// The items viewport's block overscroll in the card: contained,
/// except coarse pointers let edge swipes keep scrolling the
/// watch page. The fullscreen form is not covered by the rule.
pub fn items_overscroll_block(fullscreen: bool, coarse_pointer: bool) -> &'static str {
    if !fullscreen && coarse_pointer {
        "auto"
    } else {
        "contain"
    }
}

/// A round button's radius token: a circle at rest, the medium
/// token while pressed. Applies to the playlist buttons and
/// the dock close button alike.
pub fn round_button_radius_token(active: bool) -> Option<&'static str> {
    active.then_some("--shape-corner-medium")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coarse_pointer_keeps_the_bar_expanded_and_hides_the_preview() {
        assert!(progress_bar_expanded(false, true));
        assert!(progress_bar_expanded(true, false));
        assert!(!progress_bar_expanded(false, false));
        assert_eq!(progress_bar_geometry(true), (12.0, -3.0));
        assert_eq!(progress_bar_geometry(false), (6.0, 0.0));
        assert!(!preview_shown(true));
        assert!(preview_shown(false));
    }

    #[test]
    fn tick_opacity_depends_on_expansion_and_currency() {
        assert_eq!(tick_opacity(true, true), Some(1.0));
        assert_eq!(tick_opacity(true, false), Some(0.5));
        assert_eq!(tick_opacity(false, true), Some(0.8));
        assert_eq!(tick_opacity(false, false), None);
    }

    #[test]
    fn the_preview_shrinks_at_the_narrow_breakpoints() {
        assert_eq!(preview_thumbnail_px(769.0), (48.0, 36.0));
        assert_eq!(preview_thumbnail_px(768.0), (32.0, 24.0));
        assert_eq!(preview_title_inline_px(1024.0), 240.0);
        assert_eq!(preview_title_inline_px(768.0), 200.0);
        assert_eq!(preview_title_inline_px(501.0), 200.0);
        assert_eq!(preview_title_inline_px(500.0), 150.0);
    }

    #[test]
    fn the_items_viewport_floors_at_180_in_the_card_only() {
        assert_eq!(items_block_px(false, None), Some(360.0));
        assert_eq!(items_block_px(false, Some(120.0)), Some(180.0));
        assert_eq!(items_block_px(false, Some(500.0)), Some(500.0));
        assert_eq!(items_block_px(true, Some(500.0)), None);
    }

    #[test]
    fn the_current_row_mixes_the_primary_color() {
        assert_eq!(
            row_background(false, false),
            RowBackground::PrimaryText(0.06)
        );
        assert_eq!(
            row_background(false, true),
            RowBackground::PrimaryText(0.14)
        );
        assert_eq!(row_background(true, false), RowBackground::Primary(0.24));
        assert_eq!(row_background(true, true), RowBackground::Primary(0.32));
        let large = "--shape-corner-large-increased";
        let tight = "--shape-corner-extra-small";
        assert_eq!(row_radius_tokens(true, false), (large, tight));
        assert_eq!(row_radius_tokens(false, false), (tight, tight));
        assert_eq!(row_radius_tokens(true, true), (large, large));
        assert_eq!(row_margin_block_end_px(false), 2.0);
        assert_eq!(row_margin_block_end_px(true), 0.0);
    }

    #[test]
    fn small_dimensions_hide_the_channel_and_index() {
        assert!(channel_and_index_hidden(true, 600.0, 900.0));
        assert!(channel_and_index_hidden(true, 900.0, 600.0));
        assert!(!channel_and_index_hidden(true, 601.0, 601.0));
        assert!(!channel_and_index_hidden(false, 400.0, 400.0));
    }

    #[test]
    fn short_landscape_tightens_padding_and_sizes_buttons() {
        assert!(short_landscape(true, 600.0));
        assert!(!short_landscape(true, 601.0));
        assert!(!short_landscape(false, 500.0));
        assert_eq!(fullscreen_content_padding(true, 500.0), (4.0, 8.0, 8.0));
        assert_eq!(fullscreen_content_padding(false, 500.0), (8.0, 16.0, 16.0));
        assert_eq!(landscape_button_px(true, true, 500.0, None), Some(48.0));
        assert_eq!(
            landscape_button_px(true, true, 500.0, Some(52.0)),
            Some(52.0)
        );
        assert_eq!(landscape_button_px(false, true, 500.0, None), None);
        assert_eq!(items_overscroll_block(false, true), "auto");
        assert_eq!(items_overscroll_block(true, true), "contain");
        assert_eq!(
            round_button_radius_token(true),
            Some("--shape-corner-medium")
        );
        assert_eq!(round_button_radius_token(false), None);
    }
}
