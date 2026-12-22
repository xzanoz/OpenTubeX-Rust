//! The stylesheet geometry of `CapacitorPhoneTabSwitcherButton.css`
//! (`src/renderer/components/TabBar/CapacitorPhoneTabSwitcherButton.css`),
//! shared by the full tab switcher and the TopNav placeholder that
//! shows before its chunk loads: the round switcher button, its
//! tab-count badge, and when the switcher renders at all.
//!
//! Caller boundary: Vue rendering, the tab count, the layout
//! classes (`capacitorPhoneLayout` / `capacitorTabletLayout`), and
//! the theme custom properties stay with the caller, which
//! supplies the viewport width, layout, and button state. There is
//! no JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: hover highlighting is
//! gated behind `@media (hover: hover)` because touch input keeps
//! `:hover` on the last tapped element, and the phone-layout rule
//! is declared after the 768px media query with higher
//! specificity, so a phone layout shows the switcher even at
//! tablet widths.

/// Button box size, square and border-box, fully round
/// (`border-radius: 50%`), no padding or border.
pub const BUTTON_PX: f64 = 48.0;
/// Button font size; the icon inside is `1em` square, so it
/// renders at this size.
pub const BUTTON_FONT_PX: f64 = 20.0;
/// Focus outline: `2px solid var(--primary-color)` pulled inside
/// the button by the negative offset.
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -3.0;

/// Badge insets from the button's block-start and inline-end.
pub const COUNT_INSET_BLOCK_START_PX: f64 = 3.0;
pub const COUNT_INSET_INLINE_END_PX: f64 = 1.0;
/// Badge minimum inline size and block size, border-box.
pub const COUNT_MIN_INLINE_PX: f64 = 19.0;
pub const COUNT_BLOCK_PX: f64 = 19.0;
/// Badge inline padding and border width (the border is the card
/// background color, cutting the badge out of the button).
pub const COUNT_PADDING_INLINE_PX: f64 = 4.0;
pub const COUNT_BORDER_PX: f64 = 2.0;
/// Badge font size and weight, line height 1.
pub const COUNT_FONT_PX: f64 = 10.0;
pub const COUNT_FONT_WEIGHT: u32 = 700;

/// The width at which the switcher hides by default:
/// `@media only screen and (width >= 768px)`.
pub const HIDE_MIN_WIDTH_PX: f64 = 768.0;

/// Which Capacitor layout class the root carries, if any.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    #[default]
    None,
    /// `capacitorPhoneLayout`.
    Phone,
    /// `capacitorTabletLayout`.
    Tablet,
}

/// Whether the switcher renders (`display: flex`) at a viewport
/// width and layout, in stylesheet order: flex by default, none
/// from 768px up, then the global layout rules win over the media
/// query, phone forcing flex and tablet forcing none.
pub fn switcher_shown(viewport_width_px: f64, layout: Layout) -> bool {
    match layout {
        Layout::Phone => true,
        Layout::Tablet => false,
        Layout::None => viewport_width_px < HIDE_MIN_WIDTH_PX,
    }
}

/// Whether the button takes the header hover colors
/// (`--header-button-hover-text-color` on
/// `--header-button-hover-color`): while pressed always, while
/// hovered only on hover-capable devices.
pub fn button_highlighted(pressed: bool, hover: bool, hover_capable: bool) -> bool {
    pressed || (hover && hover_capable)
}

/// The badge's inline size for a rendered count text width:
/// border-box with 4px padding and a 2px border on each side,
/// never below the 19px minimum that keeps one digit round.
pub fn count_inline_px(text_width_px: f64) -> f64 {
    COUNT_MIN_INLINE_PX.max(text_width_px + 2.0 * COUNT_PADDING_INLINE_PX + 2.0 * COUNT_BORDER_PX)
}

/// The badge's corner radius: `var(--shape-corner-full)`, half its
/// block size at the minimum width, so it stays a pill as the
/// count grows.
pub fn count_radius_px() -> f64 {
    COUNT_BLOCK_PX / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switcher_hides_from_768px_by_default() {
        assert!(switcher_shown(390.0, Layout::None));
        assert!(switcher_shown(767.0, Layout::None));
        assert!(!switcher_shown(768.0, Layout::None));
        assert!(!switcher_shown(1024.0, Layout::None));
    }

    #[test]
    fn layout_classes_override_the_media_query() {
        // Phone layout shows it even at tablet widths; tablet
        // layout hides it even at phone widths.
        assert!(switcher_shown(1024.0, Layout::Phone));
        assert!(switcher_shown(390.0, Layout::Phone));
        assert!(!switcher_shown(390.0, Layout::Tablet));
        assert!(!switcher_shown(1024.0, Layout::Tablet));
    }

    #[test]
    fn hover_highlight_needs_a_hover_capable_device() {
        assert!(button_highlighted(true, false, false));
        assert!(button_highlighted(false, true, true));
        // Touch keeps :hover after the tap; no highlight.
        assert!(!button_highlighted(false, true, false));
        assert!(!button_highlighted(false, false, true));
    }

    #[test]
    fn badge_stays_round_for_one_digit_and_grows_after() {
        assert_eq!(count_inline_px(6.0), 19.0);
        assert_eq!(count_inline_px(7.0), 19.0);
        assert_eq!(count_inline_px(12.0), 24.0);
        assert_eq!(count_radius_px(), 9.5);
    }
}
