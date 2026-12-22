//! The stylesheet geometry of `CommentReply.css`
//! (`src/renderer/components/CommentSection/CommentReply.css`),
//! the thread connector lines between a comment and its replies.
//!
//! Caller boundary: Vue rendering, which replies are highlighted
//! or capped, hover and focus state, and the custom properties
//! (`--comment-avatar-size`, `--comment-inline-padding`,
//! `--comment-thread-line-color`,
//! `--comment-parent-thread-line-color`,
//! `--highlighted-comment-offset`, `--shape-corner-medium`) stay
//! with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: narrow comment sections shrink avatars and padding
//! and stop indenting past the deepest level, and the toggle's
//! hit area extends 6px past its box on every side.

/// Fallback avatar size and inline padding when the comment
/// section does not set them.
pub const DEFAULT_AVATAR_PX: f64 = 60.0;
pub const DEFAULT_INLINE_PADDING_PX: f64 = 15.0;
/// Narrow-container avatar size and inline padding.
pub const NARROW_AVATAR_PX: f64 = 32.0;
pub const NARROW_INLINE_PADDING_PX: f64 = 10.0;
/// Container inline size at or below which the narrow layout
/// applies.
pub const NARROW_MAX_CONTAINER_PX: f64 = 520.0;
/// Connector elbow block size; also the stem's block offset
/// base above the avatar.
pub const CONNECTOR_BLOCK_PX: f64 = 15.0;
/// Thread line width.
pub const LINE_PX: f64 = 1.0;
/// How far the toggle hit area extends past its box.
pub const TOGGLE_HIT_INSET_PX: f64 = -6.0;
/// Line toggle: block-end inset and how far its inline start
/// sits before the stem.
pub const LINE_TOGGLE_BLOCK_END_PX: f64 = 30.0;
pub const LINE_TOGGLE_INLINE_SHIFT_PX: f64 = 10.0;
/// Extra block-end padding on highlighted reply content, keeping
/// total spacing unchanged after the badge is added.
pub const HIGHLIGHTED_CONTENT_PADDING_END_PX: f64 = 2.0;
/// Hidden-thumbnail font size in narrow containers.
pub const NARROW_THUMBNAIL_FONT_PX: f64 = 14.0;
/// Capped branch line toggle inline start in narrow containers.
pub const CAPPED_LINE_TOGGLE_INLINE_START_PX: f64 = -13.0;

/// Whether the narrow layout applies at a container inline size.
pub fn is_narrow(container_inline_px: f64) -> bool {
    container_inline_px <= NARROW_MAX_CONTAINER_PX
}

/// Avatar size: shrunk in narrow containers.
pub fn avatar_px(narrow: bool) -> f64 {
    if narrow {
        NARROW_AVATAR_PX
    } else {
        DEFAULT_AVATAR_PX
    }
}

/// Inline padding: shrunk in narrow containers.
pub fn inline_padding_px(narrow: bool) -> f64 {
    if narrow {
        NARROW_INLINE_PADDING_PX
    } else {
        DEFAULT_INLINE_PADDING_PX
    }
}

/// Where the connector meets the reply's avatar: half the avatar
/// size from the branch top, plus the highlighted offset when
/// the branch is highlighted.
pub fn connector_start_px(avatar_px: f64, highlighted_offset_px: f64) -> f64 {
    avatar_px / 2.0 + highlighted_offset_px
}

/// Where the child stem runs horizontally: inline padding plus
/// half the avatar.
pub fn stem_inline_start_px(inline_padding_px: f64, avatar_px: f64) -> f64 {
    inline_padding_px + avatar_px / 2.0
}

/// Where the child stem starts vertically: the connector block
/// plus the full avatar, plus the highlighted offset.
pub fn stem_block_start_px(avatar_px: f64, highlighted_offset_px: f64) -> f64 {
    CONNECTOR_BLOCK_PX + avatar_px + highlighted_offset_px
}

/// Children indentation: the stem position, except capped
/// branches in narrow containers line up with their parent.
pub fn children_margin_inline_start_px(
    inline_padding_px: f64,
    avatar_px: f64,
    narrow: bool,
    capped: bool,
) -> f64 {
    if narrow && capped {
        0.0
    } else {
        stem_inline_start_px(inline_padding_px, avatar_px)
    }
}

/// Branch side line block size for the last child: stops at the
/// connector (plus highlighted offset) instead of running the
/// full branch height. Non-last children run full height, which
/// the caller knows; this is the last-child size only.
pub fn last_child_line_block_px(avatar_px: f64, highlighted_offset_px: f64) -> f64 {
    connector_start_px(avatar_px, highlighted_offset_px)
}

/// Line toggle inline start: 10px before the stem, or the fixed
/// capped position in narrow containers.
pub fn line_toggle_inline_start_px(
    inline_padding_px: f64,
    avatar_px: f64,
    narrow: bool,
    capped: bool,
) -> f64 {
    if narrow && capped {
        CAPPED_LINE_TOGGLE_INLINE_START_PX
    } else {
        stem_inline_start_px(inline_padding_px, avatar_px) - LINE_TOGGLE_INLINE_SHIFT_PX
    }
}

/// Line toggle block start: the stem start normally; capped
/// branches in narrow containers start one connector block
/// below the connector point.
pub fn line_toggle_block_start_px(
    avatar_px: f64,
    highlighted_offset_px: f64,
    narrow: bool,
    capped: bool,
) -> f64 {
    if narrow && capped {
        connector_start_px(avatar_px, highlighted_offset_px) + CONNECTOR_BLOCK_PX
    } else {
        stem_block_start_px(avatar_px, highlighted_offset_px)
    }
}

/// Whether a thread line takes the current color: while its own
/// toggle, or a child connector toggle, is hovered or
/// focus-visible.
pub fn line_highlighted(own_toggle_active: bool, child_toggle_active: bool) -> bool {
    own_toggle_active || child_toggle_active
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_containers_shrink_avatar_and_padding() {
        assert!(is_narrow(520.0));
        assert!(!is_narrow(521.0));
        assert_eq!(avatar_px(false), 60.0);
        assert_eq!(avatar_px(true), 32.0);
        assert_eq!(inline_padding_px(false), 15.0);
        assert_eq!(inline_padding_px(true), 10.0);
    }

    #[test]
    fn connector_and_stem_derive_from_avatar() {
        assert_eq!(connector_start_px(60.0, 0.0), 30.0);
        assert_eq!(connector_start_px(60.0, 20.0), 50.0);
        assert_eq!(stem_inline_start_px(15.0, 60.0), 45.0);
        assert_eq!(stem_block_start_px(60.0, 0.0), 75.0);
        assert_eq!(stem_block_start_px(32.0, 20.0), 67.0);
        assert_eq!(last_child_line_block_px(60.0, 0.0), 30.0);
    }

    #[test]
    fn capped_branches_stop_indenting_when_narrow() {
        assert_eq!(children_margin_inline_start_px(10.0, 32.0, true, true), 0.0);
        assert_eq!(
            children_margin_inline_start_px(10.0, 32.0, true, false),
            26.0
        );
        assert_eq!(
            children_margin_inline_start_px(15.0, 60.0, false, true),
            45.0
        );
    }

    #[test]
    fn line_toggle_sits_before_the_stem_or_at_the_cap() {
        assert_eq!(line_toggle_inline_start_px(15.0, 60.0, false, false), 35.0);
        assert_eq!(line_toggle_inline_start_px(10.0, 32.0, true, true), -13.0);
        assert_eq!(line_toggle_block_start_px(60.0, 0.0, false, false), 75.0);
        assert_eq!(line_toggle_block_start_px(32.0, 0.0, true, true), 31.0);
        assert_eq!(line_toggle_block_start_px(32.0, 20.0, true, true), 51.0);
    }

    #[test]
    fn lines_highlight_from_either_toggle() {
        assert!(line_highlighted(true, false));
        assert!(line_highlighted(false, true));
        assert!(!line_highlighted(false, false));
    }
}
