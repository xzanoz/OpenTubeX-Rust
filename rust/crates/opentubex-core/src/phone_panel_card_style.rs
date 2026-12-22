//! The stylesheet rules of `phonePanelCard.css`
//! (`src/renderer/components/phonePanelCard.css`), the shared
//! surface of the phone watch page cards (comments, description,
//! AI summary, queue, and playlist).
//!
//! Caller boundary: Vue rendering, the card contents, the
//! long-press behavior, and the theme custom properties
//! (`--shape-corner-large`, `--shape-corner-medium`,
//! `--card-bg-color`, `--primary-text-color`,
//! `--secondary-text-color`, `--side-nav-hover-color`,
//! `--side-nav-hover-text-color`, `--motion-fast-effects`,
//! `--motion-fast-spatial`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: a long press opens the
//! card instead of selecting its preview text, so the card and
//! its summary suppress text selection while an expanded card's
//! body stays selectable; and the pressed state redefines the
//! text colors because some themes press to a surface their own
//! text colors would vanish on.

/// Share of the hover text color in the pressed state's secondary
/// text color: `color-mix(in srgb, var(--side-nav-hover-text-color)
/// 70%, var(--side-nav-hover-color))`.
pub const PRESSED_SECONDARY_TEXT_MIX: f64 = 0.7;

/// The properties the card transitions, in source order.
pub const TRANSITION_PROPERTIES: [&str; 3] = ["background-color", "color", "border-radius"];

/// Whether the card shows its pressed surface: pressed itself, or
/// its summary child pressed
/// (`.phonePanelCard:is(:active, :has(> summary:active))`).
pub fn is_pressed(card_active: bool, summary_active: bool) -> bool {
    card_active || summary_active
}

/// Whether text can be selected: a card without a summary and the
/// summary itself suppress selection (`user-select: none`, with
/// the `-webkit-` prefix Safari still requires); the body of a
/// card that has a summary stays selectable.
pub fn text_selectable(has_summary: bool, target_is_summary: bool) -> bool {
    has_summary && !target_is_summary
}

/// The card's corner radius token: large at rest, medium pressed.
pub fn radius_token(pressed: bool) -> &'static str {
    if pressed {
        "--shape-corner-medium"
    } else {
        "--shape-corner-large"
    }
}

/// The card's background token: the card surface at rest, the
/// side-nav hover surface pressed.
pub fn background_token(pressed: bool) -> &'static str {
    if pressed {
        "--side-nav-hover-color"
    } else {
        "--card-bg-color"
    }
}

/// The card's text color token: the primary text color at rest,
/// the side-nav hover text color pressed.
pub fn text_token(pressed: bool) -> &'static str {
    if pressed {
        "--side-nav-hover-text-color"
    } else {
        "--primary-text-color"
    }
}

/// One sRGB channel of the pressed secondary text color: the
/// `color-mix` blend of the hover text and hover surface channels.
pub fn pressed_secondary_channel(hover_text_channel: f64, hover_channel: f64) -> f64 {
    PRESSED_SECONDARY_TEXT_MIX * hover_text_channel
        + (1.0 - PRESSED_SECONDARY_TEXT_MIX) * hover_channel
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressing_card_or_summary_presses_the_card() {
        assert!(is_pressed(true, false));
        assert!(is_pressed(false, true));
        assert!(is_pressed(true, true));
        assert!(!is_pressed(false, false));
    }

    #[test]
    fn only_the_expanded_body_keeps_selectable_text() {
        assert!(!text_selectable(false, false));
        assert!(!text_selectable(true, true));
        assert!(text_selectable(true, false));
    }

    #[test]
    fn pressed_state_swaps_surface_and_text_tokens() {
        assert_eq!(radius_token(false), "--shape-corner-large");
        assert_eq!(radius_token(true), "--shape-corner-medium");
        assert_eq!(background_token(false), "--card-bg-color");
        assert_eq!(background_token(true), "--side-nav-hover-color");
        assert_eq!(text_token(false), "--primary-text-color");
        assert_eq!(text_token(true), "--side-nav-hover-text-color");
    }

    #[test]
    fn pressed_secondary_text_mixes_seventy_thirty() {
        assert!((pressed_secondary_channel(100.0, 0.0) - 70.0).abs() < 1e-9);
        assert!((pressed_secondary_channel(0.0, 100.0) - 30.0).abs() < 1e-9);
        assert_eq!(pressed_secondary_channel(50.0, 50.0), 50.0);
    }

    #[test]
    fn transition_covers_background_color_and_radius() {
        assert_eq!(
            TRANSITION_PROPERTIES,
            ["background-color", "color", "border-radius"]
        );
    }
}
