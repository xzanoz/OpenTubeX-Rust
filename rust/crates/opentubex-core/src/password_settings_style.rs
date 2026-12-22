//! The stylesheet geometry of `PasswordSettings.css`
//! (`src/renderer/components/Settings/Privacy/PasswordSettings.css`),
//! the password form in the privacy settings: a centered column of
//! fields, its button, and the confirmation field's invalid state.
//!
//! Caller boundary: Vue rendering, the password values and their
//! validation, and the theme custom properties (`--red-500`,
//! `--primary-color`, `--secondary-text-color`) stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the tests
//! below follow its rules. Preserved quirk: the fields' 340px
//! minimum includes the marker gutter on narrow cards, so the fields
//! are border-box capped at the card's full inline size and shrink
//! with the card instead of running past its end edge.

/// The fields' minimum inline size, marker gutter included. The
/// stylesheet only caps them at the card; the minimum itself comes
/// from the input component.
pub const FIELD_MIN_INLINE_PX: f64 = 340.0;
/// The fields' maximum inline size as a share of the form:
/// `max-inline-size: 100%`.
pub const FIELD_MAX_INLINE_PERCENT: f64 = 100.0;

/// Block margin above the centered button: `margin-block-start: 8px`.
pub const CENTER_BUTTON_MARGIN_BLOCK_START_PX: f64 = 8.0;

/// The color token the invalid confirmation paints with.
pub const INVALID_COLOR_TOKEN: &str = "--red-500";

/// A field's inline size inside the form: its preferred size, capped
/// at the form's full inline size. Border-box, so the marker gutter
/// is inside that cap rather than added past it.
pub fn field_inline_px(preferred_inline_px: f64, form_inline_px: f64) -> f64 {
    preferred_inline_px.min(form_inline_px * FIELD_MAX_INLINE_PERCENT / 100.0)
}

/// Whether a field at its minimum still fits the form without
/// shrinking: the narrow-card case the cap exists for.
pub fn field_minimum_fits(form_inline_px: f64) -> bool {
    FIELD_MIN_INLINE_PX <= form_inline_px
}

/// The button's block offset below the fields: the fields' block
/// size plus its 8px start margin.
pub fn center_button_block_offset_px(fields_block_px: f64) -> f64 {
    fields_block_px + CENTER_BUTTON_MARGIN_BLOCK_START_PX
}

/// The `--primary-color` override on the confirmation field: red
/// while the confirmation is invalid, unset (the theme's value)
/// otherwise.
pub fn confirmation_primary_color_token(invalid: bool) -> Option<&'static str> {
    invalid.then_some(INVALID_COLOR_TOKEN)
}

/// The `--secondary-text-color` override on the confirmation field:
/// red while invalid, unset otherwise.
pub fn confirmation_secondary_text_color_token(invalid: bool) -> Option<&'static str> {
    invalid.then_some(INVALID_COLOR_TOKEN)
}

/// The supporting text's color under the confirmation field: red
/// while invalid, inherited otherwise.
pub fn supporting_text_color_token(invalid: bool) -> Option<&'static str> {
    invalid.then_some(INVALID_COLOR_TOKEN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_cap_at_the_forms_inline_size() {
        assert_eq!(field_inline_px(340.0, 480.0), 340.0);
        assert_eq!(field_inline_px(340.0, 340.0), 340.0);
        // A narrow card shrinks the field instead of overflowing it.
        assert_eq!(field_inline_px(340.0, 300.0), 300.0);
        assert_eq!(field_inline_px(500.0, 480.0), 480.0);
    }

    #[test]
    fn minimum_fits_only_on_wide_enough_cards() {
        assert!(field_minimum_fits(340.0));
        assert!(field_minimum_fits(480.0));
        assert!(!field_minimum_fits(339.0));
    }

    #[test]
    fn button_sits_eight_pixels_below_the_fields() {
        assert_eq!(center_button_block_offset_px(200.0), 208.0);
        assert_eq!(center_button_block_offset_px(0.0), 8.0);
    }

    #[test]
    fn invalid_confirmation_paints_everything_red() {
        assert_eq!(confirmation_primary_color_token(true), Some("--red-500"));
        assert_eq!(
            confirmation_secondary_text_color_token(true),
            Some("--red-500")
        );
        assert_eq!(supporting_text_color_token(true), Some("--red-500"));
    }

    #[test]
    fn valid_confirmation_leaves_the_theme_alone() {
        assert_eq!(confirmation_primary_color_token(false), None);
        assert_eq!(confirmation_secondary_text_color_token(false), None);
        assert_eq!(supporting_text_color_token(false), None);
    }
}
