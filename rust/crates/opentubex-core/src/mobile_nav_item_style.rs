//! The stylesheet decisions of `MobileNavItem.css`
//! (`src/renderer/components/SideNav/MobileNavItem.css`), shared
//! across Vue scopes by the primary destinations and the More
//! button: the mobile bottom-bar item, its pill indicator, icon, and
//! label, all under the 680px media query.
//!
//! Caller boundary: Vue rendering, routing (which item carries
//! `router-link-active`), the theme and motion custom properties,
//! and `--mobile-nav-content-height` / `--ui-roundness` stay with
//! the caller, which supplies the viewport width and item state.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: hover only
//! reveals the indicator on hover-capable devices (touch keeps
//! hovering a held item), the pressed state is declared last so it
//! wins over hover and focus, and the indicator morphs from a 0.6
//! horizontal scale with a half-height radius so the press motion
//! starts at once.

/// The media query bound: the rules apply at `width <= 680px`.
pub const MOBILE_MAX_WIDTH_PX: f64 = 680.0;
/// Item block padding; the item's block size is the caller's
/// `--mobile-nav-content-height`.
pub const ITEM_PADDING_BLOCK_PX: f64 = 4.0;
/// Gap between the item's icon and label.
pub const ITEM_GAP_PX: f64 = 4.0;
/// Floating bar item inline size: destinations fit at 64px and
/// shrink only when the bar would not fit the window.
pub const FLOATING_ITEM_INLINE_PX: f64 = 64.0;

/// Indicator maximum inline size: `min(64px, 100%)` of the item.
pub const INDICATOR_MAX_INLINE_PX: f64 = 64.0;
/// Indicator block size.
pub const INDICATOR_BLOCK_PX: f64 = 32.0;
/// Indicator block-start inset in the labeled forms.
pub const INDICATOR_INSET_BLOCK_START_PX: f64 = 4.0;
/// Indicator radius factor: `calc(16px * var(--ui-roundness))`, half
/// the indicator height at full roundness.
pub const INDICATOR_RADIUS_FACTOR_PX: f64 = 16.0;
/// Indicator horizontal scale at rest, revealed, and pressed.
pub const INDICATOR_SCALE_REST: f64 = 0.6;
pub const INDICATOR_SCALE_REVEALED: f64 = 1.0;
pub const INDICATOR_SCALE_PRESSED: f64 = 0.88;
/// Active indicator background: the primary color mixed 20% into
/// transparent; at rest it is the side-nav hover color.
pub const INDICATOR_ACTIVE_COLOR_MIX_PERCENT: f64 = 20.0;

/// Thumbnail container block size inside the item.
pub const THUMBNAIL_CONTAINER_BLOCK_PX: f64 = 32.0;
/// Icon size, square, at this font size.
pub const ICON_PX: f64 = 24.0;
/// The More option's icon block margin.
pub const MORE_ICON_MARGIN_BLOCK_PX: f64 = 4.0;
/// Label block size, font size, and line height.
pub const LABEL_BLOCK_PX: f64 = 16.0;
pub const LABEL_FONT_PX: f64 = 12.0;
pub const LABEL_LINE_HEIGHT_PX: f64 = 16.0;
/// Label font weights, inactive and on the active route.
pub const LABEL_FONT_WEIGHT: u32 = 500;
pub const LABEL_FONT_WEIGHT_ACTIVE: u32 = 700;

/// Whether the mobile rules apply at a viewport width:
/// `@media only screen and (width <= 680px)`.
pub fn applies(viewport_width_px: f64) -> bool {
    viewport_width_px <= MOBILE_MAX_WIDTH_PX
}

/// The state the indicator rules read from an item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemState {
    /// The item is the current route (`router-link-active`).
    pub route_active: bool,
    /// The pointer hovers the item.
    pub hover: bool,
    /// The device can hover (`@media (hover: hover)`).
    pub hover_capable: bool,
    /// The item has visible keyboard focus.
    pub focus_visible: bool,
    /// The item is expanded (`aria-expanded='true'`, the More button).
    pub expanded: bool,
    /// The item is being pressed (`:active`).
    pub pressed: bool,
}

/// Which border radius the indicator renders with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndicatorRadius {
    /// `calc(16px * var(--ui-roundness))`.
    HalfHeight,
    /// `var(--shape-corner-medium)`, while pressed.
    ShapeMedium,
}

/// The indicator's rendered opacity, horizontal scale, and radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Indicator {
    pub opacity: f64,
    pub scale_x: f64,
    pub radius: IndicatorRadius,
}

/// The indicator for an item state, in stylesheet order: the active
/// route, hover (hover-capable devices only), focus, and expanded
/// reveal it at full scale, and the pressed rule, declared last,
/// overrides the scale and radius while keeping it visible.
pub fn indicator(state: ItemState) -> Indicator {
    let revealed = state.route_active
        || (state.hover && state.hover_capable)
        || state.focus_visible
        || state.expanded;
    if state.pressed {
        Indicator {
            opacity: 1.0,
            scale_x: INDICATOR_SCALE_PRESSED,
            radius: IndicatorRadius::ShapeMedium,
        }
    } else if revealed {
        Indicator {
            opacity: 1.0,
            scale_x: INDICATOR_SCALE_REVEALED,
            radius: IndicatorRadius::HalfHeight,
        }
    } else {
        Indicator {
            opacity: 0.0,
            scale_x: INDICATOR_SCALE_REST,
            radius: IndicatorRadius::HalfHeight,
        }
    }
}

/// The indicator's inline size within an item: `min(64px, 100%)`.
pub fn indicator_inline_size_px(item_inline_px: f64) -> f64 {
    INDICATOR_MAX_INLINE_PX.min(item_inline_px)
}

/// The half-height indicator radius at a `--ui-roundness` value:
/// `calc(16px * var(--ui-roundness))`.
pub fn indicator_radius_px(ui_roundness: f64) -> f64 {
    INDICATOR_RADIUS_FACTOR_PX * ui_roundness
}

/// The indicator's block-start inset. With compact labels, or with
/// active-only labels on an inactive item, the label row is gone or
/// shrunk, so the indicator centers in the content height:
/// `calc((var(--mobile-nav-content-height) - 32px) / 2)`. Otherwise
/// it sits 4px from the top.
pub fn indicator_inset_block_start_px(
    content_height_px: f64,
    compact_labels: bool,
    active_label_only: bool,
    route_active: bool,
) -> f64 {
    if compact_labels || (active_label_only && !route_active) {
        (content_height_px - INDICATOR_BLOCK_PX) / 2.0
    } else {
        INDICATOR_INSET_BLOCK_START_PX
    }
}

/// Whether the label renders: active-only labels hide every inactive
/// item's label (the active one fades in from a starting style).
pub fn label_shown(active_label_only: bool, route_active: bool) -> bool {
    !active_label_only || route_active
}

/// The label's font weight: bolder on the active route, where its
/// color also returns to the primary text color.
pub fn label_font_weight(route_active: bool) -> u32 {
    if route_active {
        LABEL_FONT_WEIGHT_ACTIVE
    } else {
        LABEL_FONT_WEIGHT
    }
}

/// Whether the item is laid out as a centered column: every item
/// except a `mobileHidden` one.
pub fn item_is_flex_column(mobile_hidden: bool) -> bool {
    !mobile_hidden
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_apply_up_to_680px() {
        assert!(applies(390.0));
        assert!(applies(680.0));
        assert!(!applies(681.0));
    }

    #[test]
    fn indicator_rests_hidden_and_shrunk() {
        let rest = indicator(ItemState::default());
        assert_eq!(rest.opacity, 0.0);
        assert_eq!(rest.scale_x, 0.6);
        assert_eq!(rest.radius, IndicatorRadius::HalfHeight);
    }

    #[test]
    fn route_focus_and_expanded_reveal_the_indicator() {
        for state in [
            ItemState {
                route_active: true,
                ..Default::default()
            },
            ItemState {
                focus_visible: true,
                ..Default::default()
            },
            ItemState {
                expanded: true,
                ..Default::default()
            },
        ] {
            let shown = indicator(state);
            assert_eq!(shown.opacity, 1.0);
            assert_eq!(shown.scale_x, 1.0);
        }
    }

    #[test]
    fn hover_reveals_only_on_hover_capable_devices() {
        let touch = indicator(ItemState {
            hover: true,
            hover_capable: false,
            ..Default::default()
        });
        assert_eq!(touch.opacity, 0.0);
        let mouse = indicator(ItemState {
            hover: true,
            hover_capable: true,
            ..Default::default()
        });
        assert_eq!(mouse.opacity, 1.0);
    }

    #[test]
    fn pressed_wins_over_revealed() {
        let pressed = indicator(ItemState {
            route_active: true,
            hover: true,
            hover_capable: true,
            pressed: true,
            ..Default::default()
        });
        assert_eq!(pressed.opacity, 1.0);
        assert_eq!(pressed.scale_x, 0.88);
        assert_eq!(pressed.radius, IndicatorRadius::ShapeMedium);
    }

    #[test]
    fn indicator_size_and_radius() {
        assert_eq!(indicator_inline_size_px(96.0), 64.0);
        assert_eq!(indicator_inline_size_px(48.0), 48.0);
        assert_eq!(indicator_radius_px(1.0), 16.0);
        assert_eq!(indicator_radius_px(0.5), 8.0);
    }

    #[test]
    fn indicator_centers_without_a_label_row() {
        assert_eq!(
            indicator_inset_block_start_px(64.0, false, false, false),
            4.0
        );
        assert_eq!(
            indicator_inset_block_start_px(64.0, true, false, false),
            16.0
        );
        assert_eq!(
            indicator_inset_block_start_px(64.0, false, true, false),
            16.0
        );
        // The active item keeps its label, so no centering.
        assert_eq!(indicator_inset_block_start_px(64.0, false, true, true), 4.0);
    }

    #[test]
    fn labels_hide_for_inactive_items_only() {
        assert!(label_shown(false, false));
        assert!(!label_shown(true, false));
        assert!(label_shown(true, true));
        assert_eq!(label_font_weight(false), 500);
        assert_eq!(label_font_weight(true), 700);
        assert!(item_is_flex_column(false));
        assert!(!item_is_flex_column(true));
    }
}
