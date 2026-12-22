//! Stylesheet geometry of `src/renderer/components/Settings/Subscriptions/SubscriptionChannelSettings.css`.
//!
//! Caller boundary: Vue rendering, channel/selection data, inputs, theme
//! custom properties, and container measurement stay with the caller. No JS
//! unit test exists; tests follow the stylesheet. Quirks: sync icon sits
//! outside the centered button at calc(100% + 0.4em); card grid column minimum
//! is min(100%, 420px); summary stacks at or below 560px container, header/
//! scroller padding drops to 12px at or below 360px.

pub const SYNC_ICON_OFFSET_EM: f64 = 0.4;
pub const SYNC_ICON_FONT_EM: f64 = 0.8;
pub const HEADER_GAP_PX: f64 = 12.0;
pub const HEADER_PADDING_BLOCK_START_PX: f64 = 16.0;
pub const HEADER_PADDING_BLOCK_END_PX: f64 = 12.0;
pub const HEADER_PADDING_INLINE_PX: f64 = 20.0;
pub const TOOLBAR_BORDER_PX: f64 = 1.0;
pub const TOOLBAR_PADDING_PX: f64 = 12.0;
pub const SUMMARY_GAP_PX: f64 = 12.0;
pub const ACTIONS_GAP_PX: f64 = 8.0;
pub const BULK_MARGIN_BLOCK_START_PX: f64 = 12.0;
pub const BULK_PADDING_BLOCK_START_PX: f64 = 12.0;
pub const BULK_MAX_INLINE_PX: f64 = 600.0;
pub const SCROLLER_PADDING_BLOCK_END_PX: f64 = 20.0;
pub const EMPTY_MARGIN_BLOCK_PX: f64 = 16.0;
pub const LIST_GAP_PX: f64 = 12.0;
pub const CARD_COLUMN_MIN_PX: f64 = 420.0;
pub const CARD_BORDER_PX: f64 = 1.0;
pub const CARD_GAP_PX: f64 = 12.0;
pub const CARD_PADDING_PX: f64 = 16.0;
pub const SELECTED_BORDER_PRIMARY_MIX: f64 = 0.55;
pub const IDENTITY_GAP_PX: f64 = 12.0;
pub const CHECKBOX_INLINE_PX: f64 = 44.0;
pub const CHECKBOX_LABEL_MIN_BLOCK_PX: f64 = 44.0;
pub const CHECKBOX_BOX_OFFSET_PX: f64 = 9.0;
pub const THUMBNAIL_PX: f64 = 40.0;
pub const PLACEHOLDER_FONT_PX: f64 = 20.0;
pub const NAME_FONT_WEIGHT: u32 = 500;
pub const STACK_BREAKPOINT_PX: f64 = 560.0;
pub const STACK_BUTTON_PADDING_INLINE_PX: f64 = 8.0;
pub const SMALL_BREAKPOINT_PX: f64 = 360.0;
pub const SMALL_PADDING_INLINE_PX: f64 = 12.0;

pub fn summary_stacks(container_px: f64) -> bool {
    container_px <= STACK_BREAKPOINT_PX
}
pub fn header_padding_inline_px(container_px: f64) -> f64 {
    if container_px <= SMALL_BREAKPOINT_PX {
        SMALL_PADDING_INLINE_PX
    } else {
        HEADER_PADDING_INLINE_PX
    }
}
/// Scroller padding-inline: calc(20px + subpage padding), but the small
/// container rule overrides it with a plain 12px.
pub fn scroller_padding_inline_px(container_px: f64, subpage_padding_px: f64) -> f64 {
    if container_px <= SMALL_BREAKPOINT_PX {
        SMALL_PADDING_INLINE_PX
    } else {
        HEADER_PADDING_INLINE_PX + subpage_padding_px
    }
}
pub fn column_min_px(container_px: f64) -> f64 {
    CARD_COLUMN_MIN_PX.min(container_px)
}
pub fn column_count(container_px: f64) -> u32 {
    let min = column_min_px(container_px);
    (((container_px + LIST_GAP_PX) / (min + LIST_GAP_PX)).floor() as u32).max(1)
}
pub fn column_inline_px(container_px: f64, columns: u32) -> f64 {
    (container_px - LIST_GAP_PX * (columns - 1) as f64) / columns as f64
}
/// Selected card border primary mix; unselected uses plain border color.
pub fn border_primary_mix(selected: bool) -> Option<f64> {
    selected.then_some(SELECTED_BORDER_PRIMARY_MIX)
}
/// Checkbox box inline-start: calc(50% - 9px) of the 44px target.
pub fn checkbox_box_start_px() -> f64 {
    CHECKBOX_INLINE_PX / 2.0 - CHECKBOX_BOX_OFFSET_PX
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn breakpoints_inclusive() {
        assert!(summary_stacks(560.0));
        assert!(!summary_stacks(560.1));
        assert_eq!(header_padding_inline_px(360.0), 12.0);
        assert_eq!(header_padding_inline_px(360.1), 20.0);
        assert_eq!(scroller_padding_inline_px(360.0, 16.0), 12.0);
        assert_eq!(scroller_padding_inline_px(800.0, 16.0), 36.0);
    }
    #[test]
    fn card_grid_auto_fit() {
        assert_eq!(column_min_px(300.0), 300.0);
        assert_eq!(column_count(300.0), 1);
        assert_eq!(column_count(420.0), 1);
        assert_eq!(column_count(852.0), 2);
        assert_eq!(column_inline_px(852.0, 2), 420.0);
    }
    #[test]
    fn selected_border_and_checkbox() {
        assert_eq!(border_primary_mix(true), Some(0.55));
        assert_eq!(border_primary_mix(false), None);
        assert_eq!(checkbox_box_start_px(), 13.0);
    }
}
