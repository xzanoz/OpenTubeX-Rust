//! The stylesheet geometry of `FtQuickSettingsMenu.css`
//! (`src/renderer/components/FtQuickSettingsMenu/FtQuickSettingsMenu.css`),
//! the quick-settings profile trigger: a circular avatar button
//! with a music-mode badge, plus the interface-customizer preview.
//!
//! Caller boundary: Vue rendering, the profile data, menu state,
//! tab-bar heights (`--top-tab-bar-height`,
//! `--bottom-tab-bar-height`), and theme colors
//! (`--card-bg-color`, `--primary-text-color`,
//! `--side-nav-hover-color`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the hover ring only applies
//! under `@media (hover: hover)` because touch input keeps
//! `:hover` on the last touched element, which would leave the
//! trigger outlined after its menu closes; the focus-visible ring
//! is unconditional; and the badge hangs 4px past the trigger's
//! inline-end and block-end edges, ignoring pointer events.

/// Profile trigger box size, square, borderless, zero padding,
/// `border-radius: 50%`, content centered.
pub const TRIGGER_PX: f64 = 40.0;
/// Trigger font size, for the profile initial fallback.
pub const TRIGGER_FONT_SIZE_PX: f64 = 20.0;
/// Profile initial line height; it fills the trigger box and is
/// not selectable.
pub const INITIAL_LINE_HEIGHT: f64 = 1.0;

/// Music-mode badge content size, square, `border-radius: 50%`.
pub const BADGE_PX: f64 = 16.0;
/// Badge padding on every side.
pub const BADGE_PADDING_PX: f64 = 3.0;
/// Badge offset past the trigger's inline-end and block-end edges
/// (`inset-inline-end: -4px; inset-block-end: -4px`).
pub const BADGE_OVERHANG_PX: f64 = 4.0;

/// Focus-visible and hover ring spread:
/// `box-shadow: 0 0 0 2px var(--side-nav-hover-color)`.
pub const RING_SPREAD_PX: f64 = 2.0;

/// Which tab bar the app layout uses, deciding the
/// `--quick-settings-viewport-offset` custom property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabLayout {
    /// `.app.topTabs`: offset is `--top-tab-bar-height`.
    TopTabs,
    /// `.app.bottomTabs`: offset is `--bottom-tab-bar-height`.
    BottomTabs,
    /// Neither class: the property is unset.
    None,
}

/// The trigger's corner radius: `border-radius: 50%` of its box.
pub fn trigger_radius_px() -> f64 {
    TRIGGER_PX / 2.0
}

/// The badge's padded size: its 16px content box plus 3px padding
/// on both sides.
pub fn badge_padded_px() -> f64 {
    BADGE_PX + 2.0 * BADGE_PADDING_PX
}

/// The badge's corner radius: `border-radius: 50%` of its padded
/// box.
pub fn badge_radius_px() -> f64 {
    badge_padded_px() / 2.0
}

/// How far the badge's inline-end (and block-end) edge sits from
/// the trigger's inline-start (and block-start) edge: the trigger
/// size plus the 4px overhang.
pub fn badge_end_offset_px() -> f64 {
    TRIGGER_PX + BADGE_OVERHANG_PX
}

/// The quick-settings viewport offset for a tab layout, from the
/// matching tab-bar height token; unset without a tab layout.
pub fn viewport_offset_px(
    layout: TabLayout,
    top_tab_bar_height_px: f64,
    bottom_tab_bar_height_px: f64,
) -> Option<f64> {
    match layout {
        TabLayout::TopTabs => Some(top_tab_bar_height_px),
        TabLayout::BottomTabs => Some(bottom_tab_bar_height_px),
        TabLayout::None => None,
    }
}

/// Whether the hover ring applies: only on devices that can hover
/// (`@media (hover: hover)`), never for touch-kept `:hover`.
pub fn hover_ring_applies(hover_capable: bool, hovering: bool) -> bool {
    hover_capable && hovering
}

/// Whether the focus-visible ring applies; unlike hover it is not
/// gated on hover capability.
pub fn focus_ring_applies(focus_visible: bool) -> bool {
    focus_visible
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_and_badge_are_circles() {
        assert_eq!(trigger_radius_px(), 20.0);
        assert_eq!(badge_padded_px(), 22.0);
        assert_eq!(badge_radius_px(), 11.0);
    }

    #[test]
    fn badge_hangs_past_the_trigger_corner() {
        assert_eq!(badge_end_offset_px(), 44.0);
    }

    #[test]
    fn viewport_offset_follows_the_tab_layout() {
        assert_eq!(
            viewport_offset_px(TabLayout::TopTabs, 56.0, 64.0),
            Some(56.0)
        );
        assert_eq!(
            viewport_offset_px(TabLayout::BottomTabs, 56.0, 64.0),
            Some(64.0)
        );
        assert_eq!(viewport_offset_px(TabLayout::None, 56.0, 64.0), None);
    }

    #[test]
    fn hover_ring_is_gated_on_hover_capability() {
        assert!(hover_ring_applies(true, true));
        assert!(!hover_ring_applies(false, true));
        assert!(!hover_ring_applies(true, false));
        assert!(focus_ring_applies(true));
        assert!(!focus_ring_applies(false));
    }
}
