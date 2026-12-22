//! The stylesheet geometry of `FtAgeRestricted.css`
//! (`src/renderer/components/FtAgeRestricted/FtAgeRestricted.css`):
//! the age-restricted status message card.
//!
//! Caller boundary: Vue rendering, the age-restriction state and
//! message, and the status message card that consumes
//! `--status-message-card-fill` stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its single rule. Preserved quirks: the card fills its
//! container completely instead of taking the card's usual fill,
//! and its margin is zeroed on every side, overriding any margin
//! the card would otherwise bring.

/// Fill the card requests from its container:
/// `--status-message-card-fill: 100%`.
pub const AGE_RESTRICTED_CARD_FILL_PERCENT: f64 = 100.0;
/// The card's margin on every side: `margin: 0`.
pub const AGE_RESTRICTED_CARD_MARGIN_PX: f64 = 0.0;

/// The card's inline size inside a container: the fill percentage
/// of the container's inline size.
pub fn age_restricted_card_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px * AGE_RESTRICTED_CARD_FILL_PERCENT / 100.0
}

/// The inline space the card occupies including its margins,
/// which add nothing.
pub fn age_restricted_card_outer_inline_px(container_inline_px: f64) -> f64 {
    age_restricted_card_inline_px(container_inline_px) + 2.0 * AGE_RESTRICTED_CARD_MARGIN_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_fills_the_whole_container() {
        assert_eq!(age_restricted_card_inline_px(640.0), 640.0);
        assert_eq!(age_restricted_card_inline_px(320.0), 320.0);
        assert_eq!(age_restricted_card_inline_px(0.0), 0.0);
    }

    #[test]
    fn zero_margin_adds_no_outer_space() {
        assert_eq!(age_restricted_card_outer_inline_px(640.0), 640.0);
        assert_eq!(age_restricted_card_outer_inline_px(0.0), 0.0);
    }
}
