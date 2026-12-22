//! Port of `src/renderer/components/TabBar/TabTooltipOverlay.vue`
//! (pure logic only).
//!
//! Caller boundary: Vue/Teleport rendering, DOM measurement
//! (`getBoundingClientRect`, `offsetWidth/Height`, scrollbar lookup),
//! `ResizeObserver`, listeners, i18n, and `getTabAccentColor` stay with the
//! caller. It supplies measured rects/viewport sizes and applies the
//! returned translate/size values as the tooltip style.

pub const TOOLTIP_MAX_WIDTH_PX: f64 = 340.0;
pub const TOOLTIP_GROUP_MAX_WIDTH_PX: f64 = 420.0;
pub const TOOLTIP_MARGIN_PX: f64 = 8.0;
pub const TOOLTIP_OFFSET_PX: f64 = 6.0;
pub const TOOLTIP_MIN_WIDTH_PX: f64 = 120.0;
pub const TOOLTIP_FALLBACK_HEIGHT_PX: f64 = 240.0;
/// Group previews shown in the grid (`tabs.slice(0, 6)`).
pub const TOOLTIP_PREVIEW_LIMIT: usize = 6;
pub const DEFAULT_GROUP_ICON: &str = "layer-group";
pub const FALLBACK_GROUP_COLOR: &str = "var(--secondary-text-color)";

/// Where the tab bar sits (`content.tabBarPosition`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabBarPosition {
    Top,
    Bottom,
    Left,
    Right,
}

impl TabBarPosition {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "top" => Some(Self::Top),
            "bottom" => Some(Self::Bottom),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }

    pub fn is_side(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// Number of group tabs rendered as previews.
pub fn preview_tab_count(tab_count: usize) -> usize {
    tab_count.min(TOOLTIP_PREVIEW_LIMIT)
}

/// `+N` remainder under the preview grid, when any tab is hidden.
pub fn remaining_preview_count(tab_count: usize) -> Option<usize> {
    let shown = preview_tab_count(tab_count);
    (tab_count > shown).then_some(tab_count - shown)
}

/// `content.group.icon || 'layer-group'` (empty string also falls back).
pub fn group_icon_name(icon: Option<&str>) -> &str {
    match icon {
        Some(icon) if !icon.is_empty() => icon,
        _ => DEFAULT_GROUP_ICON,
    }
}

/// `--tab-group-color` value from the caller's resolved accent color.
pub fn group_color_value(accent_color: Option<&str>) -> &str {
    match accent_color {
        Some(color) if !color.is_empty() => color,
        _ => FALLBACK_GROUP_COLOR,
    }
}

/// Escape dismisses the tooltip; every other key is ignored here.
pub fn keydown_dismisses(key: &str) -> bool {
    key == "Escape"
}

/// `maxTooltipWidth` for the group/single caps and the viewport.
pub fn max_tooltip_width(is_group: bool, viewport_width: f64) -> f64 {
    let cap = if is_group {
        TOOLTIP_GROUP_MAX_WIDTH_PX
    } else {
        TOOLTIP_MAX_WIDTH_PX
    };
    cap.min((viewport_width - TOOLTIP_MARGIN_PX * 2.0).max(TOOLTIP_MIN_WIDTH_PX))
}

/// `tooltipWidth`: the rendered width only counts without a preview.
pub fn tooltip_width(show_preview: bool, rendered_width: Option<f64>, max_width: f64) -> f64 {
    match rendered_width {
        Some(width) if !show_preview && width > 0.0 => width.min(max_width),
        _ => max_width,
    }
}

/// JS `Math.round` (halves round toward positive infinity).
fn js_round(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

/// Placement beside a vertical (left/right) tab bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SidePlacement {
    /// Rounded `translate` x in px.
    pub translate_x: i64,
    /// Rounded `translate` y in px.
    pub translate_y: i64,
    /// Rounded `maxInlineSize` in px.
    pub max_inline_size: i64,
    /// Right rail: style also sets `left: auto; right: 0`.
    pub anchor_right: bool,
}

/// Side placement from `updateTooltipPosition`. `adjacent_edge` is the rail
/// edge nearest the page (already scrollbar-adjusted by the caller on the
/// right); `tab_top` is the hovered tab's rect top.
#[allow(clippy::too_many_arguments)]
pub fn side_placement(
    position: TabBarPosition,
    viewport_width: f64,
    viewport_height: f64,
    tooltip_height: f64,
    max_width: f64,
    adjacent_edge: f64,
    tab_top: f64,
) -> SidePlacement {
    let top =
        TOOLTIP_MARGIN_PX.max((viewport_height - tooltip_height - TOOLTIP_MARGIN_PX).min(tab_top));
    let available_width = if position == TabBarPosition::Right {
        adjacent_edge - TOOLTIP_OFFSET_PX - TOOLTIP_MARGIN_PX
    } else {
        viewport_width - adjacent_edge - TOOLTIP_OFFSET_PX - TOOLTIP_MARGIN_PX
    };
    let constrained_width = max_width.min(available_width.max(TOOLTIP_MIN_WIDTH_PX));
    let translate_x = if position == TabBarPosition::Right {
        -js_round(viewport_width - adjacent_edge + TOOLTIP_OFFSET_PX)
    } else {
        js_round(adjacent_edge + TOOLTIP_OFFSET_PX)
    };
    SidePlacement {
        translate_x,
        translate_y: js_round(top),
        max_inline_size: js_round(constrained_width),
        anchor_right: position == TabBarPosition::Right,
    }
}

/// Placement above/below a horizontal (top/bottom) tab bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerticalPlacement {
    pub translate_x: i64,
    pub translate_y: i64,
    /// `maxBlockSize`, only set for group tooltips.
    pub max_block_size: Option<f64>,
}

/// Vertical placement from `updateTooltipPosition`. `anchor_edge` is the
/// tab bar edge facing the page; `tab_left`/`tab_width` center the tooltip.
#[allow(clippy::too_many_arguments)]
pub fn vertical_placement(
    position: TabBarPosition,
    is_group: bool,
    viewport_width: f64,
    viewport_height: f64,
    tooltip_width_px: f64,
    tooltip_height: f64,
    anchor_edge: f64,
    tab_left: f64,
    tab_width: f64,
) -> VerticalPlacement {
    let left = TOOLTIP_MARGIN_PX.max(
        (viewport_width - tooltip_width_px - TOOLTIP_MARGIN_PX)
            .min(tab_left + tab_width / 2.0 - tooltip_width_px / 2.0),
    );
    let available_height = ((if position == TabBarPosition::Bottom {
        anchor_edge
    } else {
        viewport_height - anchor_edge
    }) - TOOLTIP_OFFSET_PX
        - TOOLTIP_MARGIN_PX)
        .max(0.0);
    let height = if is_group {
        tooltip_height.min(available_height)
    } else {
        tooltip_height
    };
    let top = if position == TabBarPosition::Bottom {
        anchor_edge - height - TOOLTIP_OFFSET_PX
    } else {
        anchor_edge + TOOLTIP_OFFSET_PX
    };
    let y = TOOLTIP_MARGIN_PX.max(top.min(viewport_height - height - TOOLTIP_MARGIN_PX));
    VerticalPlacement {
        translate_x: js_round(left),
        translate_y: js_round(y),
        max_block_size: is_group.then_some(available_height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_grid_caps_at_six() {
        assert_eq!(preview_tab_count(3), 3);
        assert_eq!(preview_tab_count(9), 6);
        assert_eq!(remaining_preview_count(9), Some(3));
        assert_eq!(remaining_preview_count(6), None);
    }

    #[test]
    fn fallbacks_and_keys() {
        assert_eq!(group_icon_name(None), "layer-group");
        assert_eq!(group_icon_name(Some("")), "layer-group");
        assert_eq!(group_icon_name(Some("star")), "star");
        assert_eq!(group_color_value(None), FALLBACK_GROUP_COLOR);
        assert_eq!(group_color_value(Some("#f00")), "#f00");
        assert!(keydown_dismisses("Escape"));
        assert!(!keydown_dismisses("Enter"));
        assert_eq!(TabBarPosition::parse("left"), Some(TabBarPosition::Left));
        assert_eq!(TabBarPosition::parse("middle"), None);
    }

    #[test]
    fn widths_follow_caps_and_viewport() {
        assert_eq!(max_tooltip_width(false, 1000.0), 340.0);
        assert_eq!(max_tooltip_width(true, 1000.0), 420.0);
        assert_eq!(max_tooltip_width(false, 300.0), 284.0);
        assert_eq!(max_tooltip_width(false, 100.0), 120.0);
        assert_eq!(tooltip_width(false, Some(200.0), 340.0), 200.0);
        assert_eq!(tooltip_width(true, Some(200.0), 340.0), 340.0);
        assert_eq!(tooltip_width(false, Some(0.0), 340.0), 340.0);
        assert_eq!(tooltip_width(false, None, 340.0), 340.0);
    }

    #[test]
    fn side_placement_both_rails() {
        let left = side_placement(
            TabBarPosition::Left,
            1000.0,
            800.0,
            240.0,
            340.0,
            200.0,
            100.0,
        );
        assert_eq!(
            left,
            SidePlacement {
                translate_x: 206,
                translate_y: 100,
                max_inline_size: 340,
                anchor_right: false
            }
        );
        let right = side_placement(
            TabBarPosition::Right,
            1000.0,
            800.0,
            240.0,
            340.0,
            800.0,
            700.0,
        );
        assert_eq!(right.translate_x, -206);
        assert_eq!(right.translate_y, 552);
        assert!(right.anchor_right);
        // Narrow page: width is constrained but never below the minimum.
        let narrow = side_placement(TabBarPosition::Left, 400.0, 800.0, 240.0, 340.0, 300.0, 0.0);
        assert_eq!(narrow.max_inline_size, 120);
        assert_eq!(narrow.translate_y, 8);
    }

    #[test]
    fn vertical_placement_top_and_bottom() {
        let top = vertical_placement(
            TabBarPosition::Top,
            false,
            1000.0,
            800.0,
            340.0,
            200.0,
            40.0,
            400.0,
            100.0,
        );
        assert_eq!(top.translate_x, 280);
        assert_eq!(top.translate_y, 46);
        assert_eq!(top.max_block_size, None);

        let bottom = vertical_placement(
            TabBarPosition::Bottom,
            true,
            1000.0,
            800.0,
            420.0,
            900.0,
            760.0,
            0.0,
            100.0,
        );
        assert_eq!(bottom.translate_x, 8);
        assert_eq!(bottom.max_block_size, Some(746.0));
        assert_eq!(bottom.translate_y, 8);
    }
}
