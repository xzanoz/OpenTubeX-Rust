//! The stylesheet decisions of `DesktopNavItem.css`
//! (`src/renderer/components/SideNav/DesktopNavItem.css`), the
//! desktop side-navigation items above 680px: the labeled column
//! form, the hidden-labels rail, the expanded row form, and the
//! pill indicator behind each item.
//!
//! Caller boundary: Vue rendering, routing (which item carries
//! `router-link-active`), and the theme, motion, density, and
//! roundness custom properties (`--ui-density`, `--ui-roundness`,
//! `--side-nav-tab-gap`, `--desktop-nav-expanded-width`) stay with
//! the caller, which supplies the viewport width, item kind, and
//! item state. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the media query is strictly `width > 680px`, the exact
//! complement of the mobile item's `<= 680px`; hover reveals the
//! indicator with no hover-capable gate, unlike the mobile item;
//! and the indicator radius is half the indicator height so the
//! press morph starts moving at once.

/// The media query bound: the rules apply at `width > 680px`.
pub const DESKTOP_MIN_WIDTH_PX: f64 = 680.0;
/// Gap between an item's icon and label in the column form.
pub const ITEM_GAP_PX: f64 = 4.0;
/// Item inline padding: start, and end before the tab gap.
pub const ITEM_PADDING_INLINE_START_PX: f64 = 4.0;
pub const ITEM_PADDING_INLINE_END_PX: f64 = 4.0;
/// Item block padding factor: `calc(6px * var(--ui-density))`,
/// which also places the indicator so it stays centered on the
/// icon at every UI density.
pub const ITEM_PADDING_BLOCK_FACTOR_PX: f64 = 6.0;

/// Indicator inline and block size in the labeled form.
pub const INDICATOR_INLINE_PX: f64 = 64.0;
pub const INDICATOR_BLOCK_PX: f64 = 32.0;
/// Channel indicator block size: 4px taller than the 35px avatar
/// on each side, starting 4px above the option's inset.
pub const CHANNEL_INDICATOR_BLOCK_PX: f64 = 43.0;
pub const CHANNEL_AVATAR_PX: f64 = 35.0;
/// Indicator radius factors, all times `--ui-roundness`: option,
/// channel, hidden-labels, and expanded forms.
pub const INDICATOR_RADIUS_FACTOR_PX: f64 = 16.0;
pub const CHANNEL_INDICATOR_RADIUS_FACTOR_PX: f64 = 21.5;
pub const HIDDEN_LABELS_INDICATOR_RADIUS_FACTOR_PX: f64 = 21.0;
pub const EXPANDED_INDICATOR_RADIUS_FACTOR_PX: f64 = 24.0;
/// Indicator horizontal scale at rest, revealed, and pressed.
pub const INDICATOR_SCALE_REST: f64 = 0.6;
pub const INDICATOR_SCALE_REVEALED: f64 = 1.0;
pub const INDICATOR_SCALE_PRESSED: f64 = 0.88;
/// Active indicator background: the primary color mixed 20% into
/// transparent; at rest it is the side-nav hover color.
pub const INDICATOR_ACTIVE_COLOR_MIX_PERCENT: f64 = 20.0;

/// Icon box and font size in the labeled form; the thumbnail
/// container matches it.
pub const ICON_PX: f64 = 24.0;
pub const THUMBNAIL_CONTAINER_PX: f64 = 32.0;
/// Label font size, line height, and weights (inactive, and on
/// the active route where its color returns to the primary text
/// color).
pub const LABEL_FONT_PX: f64 = 12.0;
pub const LABEL_LINE_HEIGHT_PX: f64 = 16.0;
pub const LABEL_FONT_WEIGHT: u32 = 500;
pub const LABEL_FONT_WEIGHT_ACTIVE: u32 = 700;

/// Hidden-labels item inline size; its block size is
/// `calc(42px + 8px * var(--ui-density))`.
pub const HIDDEN_LABELS_ITEM_INLINE_PX: f64 = 50.0;
pub const HIDDEN_LABELS_ITEM_BLOCK_BASE_PX: f64 = 42.0;
pub const HIDDEN_LABELS_ITEM_BLOCK_DENSITY_PX: f64 = 8.0;
/// Hidden-labels indicator size, square, inset
/// `calc(4px * var(--ui-density))` from the block start. The icon
/// inherits the font size at `1em` square.
pub const HIDDEN_LABELS_INDICATOR_PX: f64 = 42.0;
pub const HIDDEN_LABELS_INDICATOR_INSET_FACTOR_PX: f64 = 4.0;

/// Expanded item gap (option and channel), inline margin before
/// the tab gap, and the inline size subtrahend:
/// `calc(100% - 16px - var(--side-nav-tab-gap, 0px))`.
pub const EXPANDED_GAP_PX: f64 = 12.0;
pub const EXPANDED_CHANNEL_GAP_PX: f64 = 8.0;
pub const EXPANDED_MARGIN_INLINE_PX: f64 = 8.0;
pub const EXPANDED_INLINE_SUBTRAHEND_PX: f64 = 16.0;
/// Expanded option padding and minimum block size factors:
/// block `calc(8px * var(--ui-density))`, inline 12px, minimum
/// block `calc(32px + 16px * var(--ui-density))`, block-end margin
/// `calc(4px * var(--ui-density))`.
pub const EXPANDED_PADDING_BLOCK_FACTOR_PX: f64 = 8.0;
pub const EXPANDED_PADDING_INLINE_PX: f64 = 12.0;
pub const EXPANDED_MIN_BLOCK_BASE_PX: f64 = 32.0;
pub const EXPANDED_MIN_BLOCK_DENSITY_PX: f64 = 16.0;
pub const EXPANDED_MARGIN_BLOCK_END_FACTOR_PX: f64 = 4.0;
/// Expanded channel padding: block
/// `calc(6px * var(--ui-density))`, inline 8px.
pub const EXPANDED_CHANNEL_PADDING_BLOCK_FACTOR_PX: f64 = 6.0;
pub const EXPANDED_CHANNEL_PADDING_INLINE_PX: f64 = 8.0;
/// Expanded label font size and line heights (option, channel).
pub const EXPANDED_LABEL_FONT_PX: f64 = 14.0;
pub const EXPANDED_LABEL_LINE_HEIGHT_PX: f64 = 20.0;
pub const EXPANDED_CHANNEL_LABEL_LINE_HEIGHT_PX: f64 = 18.0;

/// Divider (`hr`) geometry: inline size
/// `calc(100% - 24px - var(--side-nav-tab-gap, 0px))`, block
/// margin, inline margin before the tab gap, and the primary text
/// color mixed into transparent for its background.
pub const DIVIDER_INLINE_SUBTRAHEND_PX: f64 = 24.0;
pub const DIVIDER_MARGIN_BLOCK_PX: f64 = 12.0;
pub const DIVIDER_MARGIN_INLINE_PX: f64 = 12.0;
pub const DIVIDER_COLOR_MIX_PERCENT: f64 = 16.0;

/// Whether the desktop rules apply at a viewport width:
/// `@media only screen and (width > 680px)`.
pub fn applies(viewport_width_px: f64) -> bool {
    viewport_width_px > DESKTOP_MIN_WIDTH_PX
}

/// Which form the side navigation is in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    /// Icon over label.
    #[default]
    Labeled,
    /// Icon only rail.
    HiddenLabels,
    /// Icon beside label, full width.
    Expanded,
}

/// The state the indicator rules read from an item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemState {
    /// The item is the current route (`router-link-active`).
    pub route_active: bool,
    /// The pointer hovers the item. Unlike the mobile item, no
    /// hover-capable gate applies here.
    pub hover: bool,
    /// The item has visible keyboard focus.
    pub focus_visible: bool,
    /// The item is being pressed (`:active`).
    pub pressed: bool,
}

/// Which border radius the indicator renders with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndicatorRadius {
    /// The form's factor times `--ui-roundness`.
    FormFactor,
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

/// The indicator for an item state, in stylesheet order: the
/// active route, hover, and focus reveal it at full scale, and
/// the pressed rule, declared after the reveal rule, overrides
/// the scale and radius while keeping it visible. Hover and
/// active also clear the item's own background and keep its text
/// at the primary color; only the active route recolors the item
/// itself to the primary color.
pub fn indicator(state: ItemState) -> Indicator {
    let revealed = state.route_active || state.hover || state.focus_visible;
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
            radius: IndicatorRadius::FormFactor,
        }
    } else {
        Indicator {
            opacity: 0.0,
            scale_x: INDICATOR_SCALE_REST,
            radius: IndicatorRadius::FormFactor,
        }
    }
}

/// The indicator radius factor for a form and item kind. The
/// channel factor applies only in the labeled form; hidden labels
/// and expanded set one factor for both kinds.
pub fn indicator_radius_factor_px(form: Form, channel: bool) -> f64 {
    match form {
        Form::Labeled if channel => CHANNEL_INDICATOR_RADIUS_FACTOR_PX,
        Form::Labeled => INDICATOR_RADIUS_FACTOR_PX,
        Form::HiddenLabels => HIDDEN_LABELS_INDICATOR_RADIUS_FACTOR_PX,
        Form::Expanded => EXPANDED_INDICATOR_RADIUS_FACTOR_PX,
    }
}

/// The indicator radius at a `--ui-roundness` value.
pub fn indicator_radius_px(form: Form, channel: bool, ui_roundness: f64) -> f64 {
    indicator_radius_factor_px(form, channel) * ui_roundness
}

/// The labeled item's block padding at a `--ui-density` value,
/// which is also the option indicator's block-start inset.
pub fn item_padding_block_px(ui_density: f64) -> f64 {
    ITEM_PADDING_BLOCK_FACTOR_PX * ui_density
}

/// The labeled indicator's block-start inset: the item's block
/// padding, 4px less for a channel so its taller indicator stays
/// centered on the avatar.
pub fn indicator_inset_block_start_px(ui_density: f64, channel: bool) -> f64 {
    let padding = item_padding_block_px(ui_density);
    if channel {
        padding - (CHANNEL_INDICATOR_BLOCK_PX - CHANNEL_AVATAR_PX) / 2.0
    } else {
        padding
    }
}

/// The hidden-labels item's block size at a `--ui-density` value.
pub fn hidden_labels_item_block_px(ui_density: f64) -> f64 {
    HIDDEN_LABELS_ITEM_BLOCK_BASE_PX + HIDDEN_LABELS_ITEM_BLOCK_DENSITY_PX * ui_density
}

/// The hidden-labels indicator's block-start inset.
pub fn hidden_labels_indicator_inset_block_start_px(ui_density: f64) -> f64 {
    HIDDEN_LABELS_INDICATOR_INSET_FACTOR_PX * ui_density
}

/// The expanded item's inline size within the navigation:
/// `calc(100% - 16px - var(--side-nav-tab-gap, 0px))`. Its
/// indicator covers it whole (`inset: 0`, auto size).
pub fn expanded_item_inline_px(nav_inline_px: f64, side_nav_tab_gap_px: f64) -> f64 {
    nav_inline_px - EXPANDED_INLINE_SUBTRAHEND_PX - side_nav_tab_gap_px
}

/// The expanded option's minimum block size at a `--ui-density`
/// value.
pub fn expanded_min_block_px(ui_density: f64) -> f64 {
    EXPANDED_MIN_BLOCK_BASE_PX + EXPANDED_MIN_BLOCK_DENSITY_PX * ui_density
}

/// The divider's inline size within the navigation.
pub fn divider_inline_px(nav_inline_px: f64, side_nav_tab_gap_px: f64) -> f64 {
    nav_inline_px - DIVIDER_INLINE_SUBTRAHEND_PX - side_nav_tab_gap_px
}

/// The label's font weight: bolder on the active route.
pub fn label_font_weight(route_active: bool) -> u32 {
    if route_active {
        LABEL_FONT_WEIGHT_ACTIVE
    } else {
        LABEL_FONT_WEIGHT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_apply_strictly_above_680px() {
        assert!(!applies(390.0));
        assert!(!applies(680.0));
        assert!(applies(681.0));
    }

    #[test]
    fn indicator_rests_hidden_and_shrunk() {
        let rest = indicator(ItemState::default());
        assert_eq!(rest.opacity, 0.0);
        assert_eq!(rest.scale_x, 0.6);
        assert_eq!(rest.radius, IndicatorRadius::FormFactor);
    }

    #[test]
    fn route_hover_and_focus_reveal_without_a_hover_gate() {
        for state in [
            ItemState {
                route_active: true,
                ..Default::default()
            },
            ItemState {
                hover: true,
                ..Default::default()
            },
            ItemState {
                focus_visible: true,
                ..Default::default()
            },
        ] {
            let shown = indicator(state);
            assert_eq!(shown.opacity, 1.0);
            assert_eq!(shown.scale_x, 1.0);
        }
    }

    #[test]
    fn pressed_wins_over_revealed() {
        let pressed = indicator(ItemState {
            route_active: true,
            hover: true,
            pressed: true,
            ..Default::default()
        });
        assert_eq!(pressed.opacity, 1.0);
        assert_eq!(pressed.scale_x, 0.88);
        assert_eq!(pressed.radius, IndicatorRadius::ShapeMedium);
    }

    #[test]
    fn radius_factors_follow_form_and_kind() {
        assert_eq!(indicator_radius_px(Form::Labeled, false, 1.0), 16.0);
        assert_eq!(indicator_radius_px(Form::Labeled, true, 1.0), 21.5);
        assert_eq!(indicator_radius_px(Form::HiddenLabels, true, 1.0), 21.0);
        assert_eq!(indicator_radius_px(Form::Expanded, false, 0.5), 12.0);
    }

    #[test]
    fn indicator_inset_tracks_density_and_avatar() {
        assert_eq!(item_padding_block_px(1.0), 6.0);
        assert_eq!(indicator_inset_block_start_px(1.0, false), 6.0);
        assert_eq!(indicator_inset_block_start_px(1.0, true), 2.0);
        assert_eq!(indicator_inset_block_start_px(2.0, true), 8.0);
    }

    #[test]
    fn hidden_labels_and_expanded_geometry() {
        assert_eq!(hidden_labels_item_block_px(1.0), 50.0);
        assert_eq!(hidden_labels_indicator_inset_block_start_px(1.0), 4.0);
        assert_eq!(expanded_item_inline_px(240.0, 0.0), 224.0);
        assert_eq!(expanded_item_inline_px(240.0, 8.0), 216.0);
        assert_eq!(expanded_min_block_px(1.0), 48.0);
        assert_eq!(divider_inline_px(240.0, 0.0), 216.0);
        assert_eq!(label_font_weight(false), 500);
        assert_eq!(label_font_weight(true), 700);
    }
}
