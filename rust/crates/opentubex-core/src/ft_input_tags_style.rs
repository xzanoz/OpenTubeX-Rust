//! The stylesheet geometry of `FtInputTags.css`
//! (`src/renderer/components/FtInputTags/FtInputTags.css`), the tag
//! input box: heading, description, the floated tag chips, and the
//! embedded text field with its indicators.
//!
//! Caller boundary: Vue rendering, the tags and disabled state,
//! the embedded `FtInput` and its indicators, and the theme custom
//! properties (`--bg-color`, `--card-bg-color`, `--card-bg-blur`,
//! `--primary-text-color`, `--secondary-text-color`,
//! `--shape-corner-large`, `--shape-corner-small`) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the box
//! is 60% wide until a narrow screen or a narrow settings
//! container makes it full width; tag chips float inline-start;
//! the field's indicators sit in its own grid, so their reserved
//! space token is zeroed; and the changed-setting placeholder is
//! hidden inside this component.

/// Box padding on all sides.
pub const BOX_PADDING_PX: f64 = 20.0;
/// Box width share at rest, and full width when narrow.
pub const BOX_INLINE_FRACTION: f64 = 0.6;
pub const BOX_INLINE_FRACTION_NARROW: f64 = 1.0;
/// Narrow breakpoints: screen width and settings container width.
pub const NARROW_SCREEN_MAX_PX: f64 = 576.0;
pub const NARROW_CONTAINER_MAX_PX: f64 = 680.0;
/// Heading size, weight, and line height.
pub const HEADING_FONT_SIZE_PX: f64 = 16.0;
pub const HEADING_FONT_WEIGHT: u32 = 500;
pub const HEADING_LINE_HEIGHT: f64 = 1.5;
/// Description margins and size.
pub const DESCRIPTION_MARGIN_BLOCK_START_PX: f64 = 4.0;
pub const DESCRIPTION_MARGIN_BLOCK_END_PX: f64 = 8.0;
pub const DESCRIPTION_FONT_SIZE_PX: f64 = 14.0;
/// Disabled message color `rgb(233 255 108)` and bottom padding.
pub const DISABLED_MSG_RGB: (u8, u8, u8) = (233, 255, 108);
pub const DISABLED_MSG_PADDING_BLOCK_END_PX: f64 = 10.0;
/// Tag chip margin, and its name padding.
pub const TAG_MARGIN_PX: f64 = 5.0;
pub const TAG_NAME_PADDING_PX: f64 = 10.0;
/// Tag icon size; fully round.
pub const TAG_ICON_PX: f64 = 24.0;
pub const TAG_ICON_RADIUS_PERCENT: f64 = 50.0;
/// Gap before the tag icon link.
pub const TAG_ICON_LINK_MARGIN_INLINE_START_PX: f64 = 10.0;
/// Remove button: half opacity, 10px padding with none at the
/// inline start, where the name's padding already sits.
pub const REMOVE_OPACITY: f64 = 0.5;
pub const REMOVE_PADDING_PX: f64 = 10.0;
pub const REMOVE_PADDING_INLINE_START_PX: f64 = 0.0;
/// Field wrapper top margin: the floating label rises about 7px
/// above the field, leaving the box padding above it.
pub const INPUT_WRAPPER_MARGIN_BLOCK_START_PX: f64 = 27.0;
/// Gap between the field and its indicators in the shared grid.
pub const INDICATOR_COLUMN_GAP_PX: f64 = 8.0;
/// Reserved indicator space when indicators sit in the grid.
pub const INDICATOR_SPACE_PX: f64 = 0.0;

/// Whether the box goes full width: screen at most 576px, or the
/// settings container at most 680px. Either query alone suffices.
pub fn full_width(screen_width_px: Option<f64>, container_inline_px: Option<f64>) -> bool {
    screen_width_px.is_some_and(|w| w <= NARROW_SCREEN_MAX_PX)
        || container_inline_px.is_some_and(|w| w <= NARROW_CONTAINER_MAX_PX)
}

/// Box inline size: 60% of its container, or all of it when narrow.
pub fn box_inline_px(
    container_inline_px: f64,
    screen_width_px: Option<f64>,
    settings_container_inline_px: Option<f64>,
) -> f64 {
    let fraction = if full_width(screen_width_px, settings_container_inline_px) {
        BOX_INLINE_FRACTION_NARROW
    } else {
        BOX_INLINE_FRACTION
    };
    container_inline_px * fraction
}

/// Box content inline size: both paddings come off its width.
pub fn content_inline_px(box_inline_px: f64) -> f64 {
    box_inline_px - 2.0 * BOX_PADDING_PX
}

/// Tag chip outer size along one axis: its content plus the 5px
/// margin on both sides.
pub fn tag_outer_px(content_px: f64) -> f64 {
    content_px + 2.0 * TAG_MARGIN_PX
}

/// Remove button cursor: pointer on hover, inherited otherwise.
pub fn remove_cursor(hover: bool) -> Option<&'static str> {
    if hover {
        Some("pointer")
    } else {
        None
    }
}

/// The changed-setting placeholder never shows in this component.
pub fn changed_setting_placeholder_visible() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_is_sixty_percent_until_narrow() {
        assert_eq!(box_inline_px(1000.0, Some(1024.0), Some(900.0)), 600.0);
        assert_eq!(box_inline_px(1000.0, None, None), 600.0);
        assert_eq!(box_inline_px(500.0, Some(576.0), None), 500.0);
        assert_eq!(box_inline_px(500.0, Some(577.0), None), 300.0);
    }

    #[test]
    fn narrow_container_alone_makes_full_width() {
        assert!(full_width(None, Some(680.0)));
        assert!(!full_width(None, Some(681.0)));
        assert!(full_width(Some(400.0), Some(900.0)));
        assert!(!full_width(Some(1024.0), Some(900.0)));
        assert_eq!(box_inline_px(680.0, Some(1024.0), Some(680.0)), 680.0);
    }

    #[test]
    fn content_loses_box_padding() {
        assert_eq!(content_inline_px(600.0), 560.0);
        assert_eq!(tag_outer_px(100.0), 110.0);
    }

    #[test]
    fn remove_button_half_opaque_pointer_on_hover() {
        assert_eq!(REMOVE_OPACITY, 0.5);
        assert_eq!(remove_cursor(true), Some("pointer"));
        assert_eq!(remove_cursor(false), None);
        assert_eq!(REMOVE_PADDING_INLINE_START_PX, 0.0);
    }

    #[test]
    fn indicators_share_the_field_grid() {
        assert_eq!(INDICATOR_SPACE_PX, 0.0);
        assert_eq!(INDICATOR_COLUMN_GAP_PX, 8.0);
        assert_eq!(INPUT_WRAPPER_MARGIN_BLOCK_START_PX, 27.0);
        assert!(!changed_setting_placeholder_visible());
    }

    #[test]
    fn disabled_message_color_and_tag_icon() {
        assert_eq!(DISABLED_MSG_RGB, (233, 255, 108));
        assert_eq!(TAG_ICON_PX, 24.0);
        assert_eq!(TAG_ICON_RADIUS_PERCENT, 50.0);
    }
}
