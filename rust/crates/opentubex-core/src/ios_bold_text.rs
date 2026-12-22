//! Port of `src/renderer/helpers/iosBoldText.js`. There is no JS unit
//! test for this module; the tests below cover the branches of the
//! source.
//!
//! Caller boundary: the caller (the thin JS side) checks the build's
//! iOS flag, subscribes to the native Bold Text setting through
//! `observeIosBoldText`, applies the returned decision to the document
//! element's style, and logs `observe_error_message` if subscribing
//! fails. WebKit ignores iOS's Bold Text setting, so the page adds to
//! its font weights itself (see `postcssFontWeight.js`), as Android's
//! boot script does.

/// The CSS custom property the page adjusts its font weights with.
pub const FONT_WEIGHT_ADJUSTMENT_PROPERTY: &str = "--font-weight-adjustment";

/// The adjustment added while Bold Text is on.
pub const BOLD_TEXT_ADJUSTMENT: &str = "300";

/// What the caller does to the document element's style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoldTextStyleAction {
    /// `style.setProperty('--font-weight-adjustment', '300')`
    SetAdjustment,
    /// `style.removeProperty('--font-weight-adjustment')`
    RemoveAdjustment,
}

/// Whether the module subscribes at all: only iOS builds do, other
/// platforms never observe the setting.
pub fn should_observe_bold_text(is_ios: bool) -> bool {
    is_ios
}

/// The style change for one observed Bold Text value.
pub fn bold_text_style_action(enabled: bool) -> BoldTextStyleAction {
    if enabled {
        BoldTextStyleAction::SetAdjustment
    } else {
        BoldTextStyleAction::RemoveAdjustment
    }
}

/// The console error when observing the setting fails; the caller
/// appends the error itself, as `console.error(message, error)` does.
pub fn observe_error_message() -> &'static str {
    "Failed to observe Bold Text:"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ios_builds_observe_bold_text() {
        assert!(should_observe_bold_text(true));
        assert!(!should_observe_bold_text(false));
    }

    #[test]
    fn bold_text_sets_the_adjustment_and_its_absence_removes_it() {
        assert_eq!(
            bold_text_style_action(true),
            BoldTextStyleAction::SetAdjustment
        );
        assert_eq!(
            bold_text_style_action(false),
            BoldTextStyleAction::RemoveAdjustment
        );
        assert_eq!(FONT_WEIGHT_ADJUSTMENT_PROPERTY, "--font-weight-adjustment");
        assert_eq!(BOLD_TEXT_ADJUSTMENT, "300");
    }

    #[test]
    fn observe_failure_keeps_the_source_message() {
        assert_eq!(observe_error_message(), "Failed to observe Bold Text:");
    }
}
