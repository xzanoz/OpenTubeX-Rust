//! Stylesheet geometry of `src/renderer/components/Settings/Data/StorageItem.css`.
//!
//! Caller boundary: Vue rendering, storage data/controls, theme custom
//! properties, and the `settings-content` container stay with the caller.
//! No JS unit test exists; tests follow the stylesheet. Quirks: wide layout
//! is strictly above 760px and only for items without a setting; phone layout
//! is at or below 480px; controls row hides only when there is no setting
//! control AND actions are empty.

pub const COLUMN_GAP_PX: f64 = 16.0;
pub const ICON_COLUMN_PX: f64 = 40.0;
pub const MARGIN_INLINE_PX: f64 = 20.0;
pub const PADDING_BLOCK_PX: f64 = 16.0;
pub const FIRST_CHILD_PADDING_BLOCK_START_PX: f64 = 8.0;
pub const DIVIDER_PX: f64 = 1.0;
pub const ICON_SIZE_PX: f64 = 40.0;
pub const ICON_FONT_PX: f64 = 18.0;
pub const ICON_TINT_MIX: f64 = 0.18;
pub const TITLE_FONT_REM: f64 = 1.0;
pub const TITLE_LINE_HEIGHT_REM: f64 = 1.5;
pub const DESCRIPTION_FONT_REM: f64 = 0.875;
pub const DESCRIPTION_LINE_HEIGHT_REM: f64 = 1.25;
pub const DESCRIPTION_MARGIN_BLOCK_START_PX: f64 = 2.0;
pub const LOCATION_FONT_REM: f64 = 0.8;
pub const LOCATION_GAP_PX: f64 = 6.0;
pub const LOCATION_MARGIN_BLOCK_START_PX: f64 = 6.0;
pub const SIZE_BACKGROUND_MIX: f64 = 0.08;
pub const SIZE_PADDING_BLOCK_PX: f64 = 4.0;
pub const SIZE_PADDING_INLINE_PX: f64 = 10.0;
pub const CONTROLS_GAP_BLOCK_PX: f64 = 12.0;
pub const CONTROLS_GAP_INLINE_PX: f64 = 16.0;
pub const CONTROLS_MARGIN_BLOCK_START_PX: f64 = 12.0;
pub const SETTING_FLEX_BASIS_PX: f64 = 240.0;
pub const SETTING_MAX_INLINE_PX: f64 = 420.0;
pub const ACTIONS_GAP_PX: f64 = 8.0;
pub const WIDE_BREAKPOINT_PX: f64 = 760.0;
pub const WIDE_CONTROLS_MIN_PX: f64 = 240.0;
pub const WIDE_CONTROLS_MAX_PX: f64 = 340.0;
pub const PHONE_BREAKPOINT_PX: f64 = 480.0;
pub const PHONE_DESCRIPTION_MARGIN_BLOCK_START_PX: f64 = 8.0;
pub const PHONE_SIZE_MAX_INLINE_REM: f64 = 9.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Phone,
    Default,
    WideTrailingControls,
    WideWithSetting,
}
pub fn layout(container_px: f64, has_setting: bool) -> Layout {
    if container_px <= PHONE_BREAKPOINT_PX {
        Layout::Phone
    } else if container_px > WIDE_BREAKPOINT_PX {
        if has_setting {
            Layout::WideWithSetting
        } else {
            Layout::WideTrailingControls
        }
    } else {
        Layout::Default
    }
}
pub fn padding_block_start_px(first_child: bool) -> f64 {
    if first_child {
        FIRST_CHILD_PADDING_BLOCK_START_PX
    } else {
        PADDING_BLOCK_PX
    }
}
pub fn has_divider(has_previous_item: bool) -> bool {
    has_previous_item
}
pub fn controls_visible(has_setting_control: bool, actions_empty: bool) -> bool {
    has_setting_control || !actions_empty
}
/// Text column width in default grid: item minus margins, icon, gaps.
pub fn text_column_px(container_px: f64, size_column_px: f64) -> f64 {
    container_px - 2.0 * MARGIN_INLINE_PX - ICON_COLUMN_PX - size_column_px - 2.0 * COLUMN_GAP_PX
}
/// Wide trailing controls column: minmax(240px, 340px) clamped by available.
pub fn wide_controls_column_px(available_px: f64) -> f64 {
    available_px.clamp(WIDE_CONTROLS_MIN_PX, WIDE_CONTROLS_MAX_PX)
}
/// Setting control basis: full width on phone, else 240px capped at 420px max.
pub fn setting_basis_px(container_px: f64) -> f64 {
    if container_px <= PHONE_BREAKPOINT_PX {
        container_px
    } else {
        SETTING_FLEX_BASIS_PX
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn breakpoints_are_inclusive_as_written() {
        assert_eq!(layout(480.0, false), Layout::Phone);
        assert_eq!(layout(480.1, false), Layout::Default);
        assert_eq!(layout(760.0, false), Layout::Default);
        assert_eq!(layout(760.1, false), Layout::WideTrailingControls);
        assert_eq!(layout(800.0, true), Layout::WideWithSetting);
        assert_eq!(layout(400.0, true), Layout::Phone);
    }
    #[test]
    fn first_child_and_divider() {
        assert_eq!(padding_block_start_px(true), 8.0);
        assert_eq!(padding_block_start_px(false), 16.0);
        assert!(!has_divider(false));
        assert!(has_divider(true));
    }
    #[test]
    fn controls_hide_only_when_nothing_to_show() {
        assert!(!controls_visible(false, true));
        assert!(controls_visible(true, true));
        assert!(controls_visible(false, false));
        assert!(controls_visible(true, false));
    }
    #[test]
    fn column_math() {
        assert_eq!(text_column_px(800.0, 100.0), 588.0);
        assert_eq!(wide_controls_column_px(200.0), 240.0);
        assert_eq!(wide_controls_column_px(300.0), 300.0);
        assert_eq!(wide_controls_column_px(500.0), 340.0);
        assert_eq!(setting_basis_px(400.0), 400.0);
        assert_eq!(setting_basis_px(800.0), 240.0);
    }
}
