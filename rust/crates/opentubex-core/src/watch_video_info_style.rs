//! The stylesheet geometry of `WatchVideoInfo.css`
//! (`src/renderer/components/WatchVideoInfo/WatchVideoInfo.css`),
//! the video info card: title, badges, channel row, and likes.
//!
//! Caller boundary: Vue rendering, the channel and subscribe
//! data, dropdowns, and the theme custom properties stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! single-channel row reserves its height so late channel data
//! cannot shift the cards below, but collaborator rows keep their
//! compact height; the channel name uses physical margins because
//! its direction comes from its content; and the DeArrow toggle
//! overlaps the title's line box so the row keeps the title's
//! height.

/// Card padding and the gap between its rows.
pub const CARD_PADDING_PX: f64 = 16.0;
pub const CARD_GAP_PX: f64 = 16.0;
/// Header gap between the title block and the likes, and the gap
/// inside the title block.
pub const HEADER_GAP_PX: f64 = 16.0;
pub const HEADER_TEXT_GAP_PX: f64 = 10.0;
/// Likes skeleton: inline size, and block size `calc(1lh + 4px)`.
pub const LIKES_SKELETON_INLINE_PX: f64 = 96.0;
pub const LIKES_SKELETON_EXTRA_PX: f64 = 4.0;
/// Metadata line skeleton: `min(260px, 100%)` by 14px, centered
/// in its line box.
pub const METADATA_SKELETON_MAX_INLINE_PX: f64 = 260.0;
pub const SKELETON_LINE_BLOCK_PX: f64 = 14.0;
/// At or below this header container width, the stats row
/// reserves two lines (`calc(2lh + 4px)`).
pub const STATS_CONTAINER_MAX_PX: f64 = 520.0;
/// At or below this width the header stacks and likes lose their
/// auto inline-start margin.
pub const STACK_MAX_WIDTH_PX: f64 = 680.0;
/// Title row gap; title font size, weight, and line height.
pub const TITLE_ROW_GAP_PX: f64 = 4.0;
pub const TITLE_FONT_PX: f64 = 22.0;
pub const TITLE_FONT_WEIGHT: u32 = 600;
pub const TITLE_LINE_HEIGHT: f64 = 1.3;
/// Buttons row and badges gaps; badge padding and font.
pub const BUTTONS_GAP_PX: f64 = 10.0;
pub const BADGES_GAP_PX: f64 = 4.0;
pub const BADGE_GAP_PX: f64 = 3.0;
pub const BADGE_PADDING_INLINE_PX: f64 = 5.0;
pub const BADGE_PADDING_BLOCK_PX: f64 = 2.0;
pub const BADGE_FONT_PX: f64 = 13.0;
/// Uploader row: flex basis and reserved minimum block size.
pub const UPLOADER_BASIS_PX: f64 = 198.0;
pub const UPLOADER_MIN_BLOCK_PX: f64 = 56.0;
/// Subscribe row: flex basis, skeleton height, and the reserved
/// minimum `calc(1lh + height + 13px)`.
pub const SUBSCRIBE_BASIS_PX: f64 = 226.0;
pub const SUBSCRIBE_SKELETON_HEIGHT_PX: f64 = 40.0;
pub const SUBSCRIBE_SKELETON_TOUCH_HEIGHT_PX: f64 = 48.0;
pub const SUBSCRIBE_RESERVE_EXTRA_PX: f64 = 13.0;
/// Channel thumbnail and its skeleton; the margin after avatars.
pub const THUMBNAIL_SIZE_PX: f64 = 56.0;
pub const AVATAR_MARGIN_INLINE_END_PX: f64 = 10.0;
/// Channel name skeleton size and offsets.
pub const NAME_SKELETON_INLINE_PX: f64 = 132.0;
pub const NAME_SKELETON_MARGIN_INLINE_START_PX: f64 = 6.0;
pub const NAME_SKELETON_EXTRA_BLOCK_END_PX: f64 = 3.0;
/// Subscribe button skeleton inline size and margin; its radius
/// is half its height scaled by `--ui-roundness`.
pub const SUBSCRIBE_SKELETON_INLINE_PX: f64 = 150.0;
pub const SUBSCRIBE_SKELETON_MARGIN_PX: f64 = 5.0;
/// Collaborator thumbnails: size, border, and overlap.
pub const COLLABORATOR_THUMBNAIL_SIZE_PX: f64 = 36.0;
pub const COLLABORATOR_THUMBNAIL_BORDER_PX: f64 = 2.0;
pub const COLLABORATOR_OVERLAP_PX: f64 = -12.0;
/// LIVE badge: font, line height, padding, ring, and how far it
/// hangs below the avatar's lower edge.
pub const LIVE_BADGE_FONT_PX: f64 = 11.0;
pub const LIVE_BADGE_LINE_HEIGHT_PX: f64 = 16.0;
pub const LIVE_BADGE_PADDING_INLINE_PX: f64 = 5.0;
pub const LIVE_BADGE_RING_PX: f64 = 2.0;
pub const LIVE_BADGE_MARGIN_BLOCK_END_PX: f64 = -6.0;
/// Channel name offsets: physical margin beside the avatar, the
/// gap below, and the upward nudge (collaborator names get none).
pub const NAME_MARGIN_PX: f64 = 6.0;
pub const NAME_MARGIN_BLOCK_END_PX: f64 = 3.0;
pub const NAME_INSET_BLOCK_START_PX: f64 = -2.0;
/// Collaborator summary name line clamp.
pub const COLLABORATOR_NAME_LINES: u32 = 2;
/// Metadata font size.
pub const METADATA_FONT_PX: f64 = 14.0;
/// DeArrow toggle size, growing to touch size on coarse pointers
/// or narrow widths; its block margin centers it on the title's
/// first line: `calc((1.3 * 22px - size) / 2)`.
pub const DEARROW_SIZE_PX: f64 = 40.0;
pub const DEARROW_TOUCH_SIZE_PX: f64 = 48.0;
pub const DEARROW_FONT_PX: f64 = 20.0;

/// The likes skeleton's block size: one line plus 4px.
pub fn likes_skeleton_block_px(line_height_px: f64) -> f64 {
    line_height_px + LIKES_SKELETON_EXTRA_PX
}

/// The metadata skeleton's inline size: 260px or the full width.
pub fn metadata_skeleton_inline_px(container_inline_px: f64) -> f64 {
    METADATA_SKELETON_MAX_INLINE_PX.min(container_inline_px)
}

/// A 14px skeleton line's block margin centering it in its line
/// box: `calc((1lh - 14px) / 2)`, negative when the line box is
/// shorter than the skeleton.
pub fn skeleton_line_margin_block_px(line_height_px: f64) -> f64 {
    (line_height_px - SKELETON_LINE_BLOCK_PX) / 2.0
}

/// The stats row's reserved minimum block size: two lines plus
/// 4px when the header container is at most 520px, else none.
pub fn stats_min_block_px(container_inline_px: f64, line_height_px: f64) -> Option<f64> {
    (container_inline_px <= STATS_CONTAINER_MAX_PX)
        .then_some(2.0 * line_height_px + LIKES_SKELETON_EXTRA_PX)
}

/// Whether the header stacks (column, stretched) at this width.
pub fn header_stacked(width_px: f64) -> bool {
    width_px <= STACK_MAX_WIDTH_PX
}

/// The uploader row's reserved minimum block size: 56px for a
/// single channel, none for collaborator rows.
pub fn uploader_min_block_px(has_collaborator_summary: bool) -> f64 {
    if has_collaborator_summary {
        0.0
    } else {
        UPLOADER_MIN_BLOCK_PX
    }
}

/// The subscribe skeleton height: 48px on any coarse pointer or
/// narrow width, matching FtButton's touch height, else 40px.
pub fn subscribe_skeleton_height_px(any_coarse_pointer: bool, width_px: f64) -> f64 {
    if any_coarse_pointer || width_px <= STACK_MAX_WIDTH_PX {
        SUBSCRIBE_SKELETON_TOUCH_HEIGHT_PX
    } else {
        SUBSCRIBE_SKELETON_HEIGHT_PX
    }
}

/// The subscribe row's reserved minimum block size:
/// `calc(1lh + skeleton height + 13px)`.
pub fn subscribe_row_min_block_px(line_height_px: f64, skeleton_height_px: f64) -> f64 {
    line_height_px + skeleton_height_px + SUBSCRIBE_RESERVE_EXTRA_PX
}

/// The subscribe skeleton's corner radius: half its height,
/// scaled by the UI roundness factor.
pub fn subscribe_skeleton_radius_px(skeleton_height_px: f64, ui_roundness: f64) -> f64 {
    skeleton_height_px / 2.0 * ui_roundness
}

/// The stacked collaborator thumbnails' total inline size: the
/// first at full size, each next overlapping by 12px. Zero
/// thumbnails take no room.
pub fn collaborator_stack_inline_px(count: u32) -> f64 {
    if count == 0 {
        0.0
    } else {
        COLLABORATOR_THUMBNAIL_SIZE_PX
            + (count - 1) as f64 * (COLLABORATOR_THUMBNAIL_SIZE_PX + COLLABORATOR_OVERLAP_PX)
    }
}

/// The channel name's physical margins (left, right) and text
/// alignment: beside the avatar even when the name's own
/// direction differs from the page's. Collaborator summary names
/// are excluded from this rule.
pub fn channel_name_physical_layout(rtl: bool) -> (f64, f64, &'static str) {
    if rtl {
        (0.0, NAME_MARGIN_PX, "right")
    } else {
        (NAME_MARGIN_PX, 0.0, "left")
    }
}

/// The card's stacking lift while a dropdown is open, so cards
/// below do not paint over it.
pub fn lifted_z_index(dropdown_open: bool) -> Option<i32> {
    dropdown_open.then_some(1)
}

/// The DeArrow toggle's size: touch size on any coarse pointer
/// or narrow width, else 40px.
pub fn dearrow_size_px(any_coarse_pointer: bool, width_px: f64) -> f64 {
    if any_coarse_pointer || width_px <= STACK_MAX_WIDTH_PX {
        DEARROW_TOUCH_SIZE_PX
    } else {
        DEARROW_SIZE_PX
    }
}

/// The DeArrow toggle's block margin, centering it on the title's
/// first line so the row keeps the title's height; negative,
/// because the button is taller than the line.
pub fn dearrow_margin_block_px(size_px: f64) -> f64 {
    (TITLE_LINE_HEIGHT * TITLE_FONT_PX - size_px) / 2.0
}

/// The DeArrow toggle's corner token: full at rest and on hover,
/// the medium corner while pressed.
pub fn dearrow_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-medium"
    } else {
        "--shape-corner-full"
    }
}

/// The DeArrow icon's grayscale filter while showing the original
/// title: full grayscale, else none.
pub fn dearrow_grayscale(showing_original: bool) -> Option<f64> {
    showing_original.then_some(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skeleton_sizes_follow_line_height() {
        assert_eq!(likes_skeleton_block_px(20.0), 24.0);
        assert_eq!(metadata_skeleton_inline_px(400.0), 260.0);
        assert_eq!(metadata_skeleton_inline_px(200.0), 200.0);
        assert_eq!(skeleton_line_margin_block_px(20.0), 3.0);
        assert_eq!(skeleton_line_margin_block_px(10.0), -2.0);
    }

    #[test]
    fn narrow_header_reserves_two_stats_lines_and_stacks() {
        assert_eq!(stats_min_block_px(520.0, 20.0), Some(44.0));
        assert_eq!(stats_min_block_px(521.0, 20.0), None);
        assert!(header_stacked(680.0));
        assert!(!header_stacked(681.0));
    }

    #[test]
    fn uploader_reserve_skips_collaborators() {
        assert_eq!(uploader_min_block_px(false), 56.0);
        assert_eq!(uploader_min_block_px(true), 0.0);
    }

    #[test]
    fn subscribe_skeleton_grows_for_touch() {
        assert_eq!(subscribe_skeleton_height_px(false, 1200.0), 40.0);
        assert_eq!(subscribe_skeleton_height_px(true, 1200.0), 48.0);
        assert_eq!(subscribe_skeleton_height_px(false, 680.0), 48.0);
        assert_eq!(subscribe_row_min_block_px(20.0, 40.0), 73.0);
        assert_eq!(subscribe_skeleton_radius_px(40.0, 1.0), 20.0);
        assert_eq!(subscribe_skeleton_radius_px(48.0, 0.5), 12.0);
    }

    #[test]
    fn collaborator_stack_overlaps_and_name_stays_physical() {
        assert_eq!(collaborator_stack_inline_px(0), 0.0);
        assert_eq!(collaborator_stack_inline_px(1), 36.0);
        assert_eq!(collaborator_stack_inline_px(3), 84.0);
        assert_eq!(channel_name_physical_layout(false), (6.0, 0.0, "left"));
        assert_eq!(channel_name_physical_layout(true), (0.0, 6.0, "right"));
        assert_eq!(lifted_z_index(true), Some(1));
        assert_eq!(lifted_z_index(false), None);
    }

    #[test]
    fn dearrow_toggle_overlaps_the_title_line() {
        assert_eq!(dearrow_size_px(false, 1200.0), 40.0);
        assert_eq!(dearrow_size_px(true, 1200.0), 48.0);
        assert_eq!(dearrow_size_px(false, 680.0), 48.0);
        assert!((dearrow_margin_block_px(40.0) - -5.7).abs() < 1e-9);
        assert!((dearrow_margin_block_px(48.0) - -9.7).abs() < 1e-9);
        assert_eq!(dearrow_radius_token(true), "--shape-corner-medium");
        assert_eq!(dearrow_radius_token(false), "--shape-corner-full");
        assert_eq!(dearrow_grayscale(true), Some(1.0));
        assert_eq!(dearrow_grayscale(false), None);
    }
}
