//! Port of `src/renderer/startup/android-bold-text.js`:
//! `AndroidUiPlugin.java` runs it before the page's scripts
//! when the system's Bold Text setting is on, which WebView
//! ignores, so that `boot.js` can make the page's text heavier
//! before its first paint.
//!
//! Caller boundary: reading the system Bold Text setting,
//! injecting and running the script before the page's own
//! scripts, and acting on the flag (`startup/boot.js` checks
//! `globalThis.opentubexBoldText === true` and sets
//! `--font-weight-adjustment` to `300`) stay with the caller.
//! This module only carries the one assignment the script
//! makes. There is no JavaScript unit test for this script, so
//! the tests below follow its line.

/// The global the script sets: `globalThis.opentubexBoldText`.
pub const BOLD_TEXT_GLOBAL_NAME: &str = "opentubexBoldText";

/// The value it sets, the boolean `true` (the reader compares
/// with `=== true`, so a truthy non-boolean would not count).
pub const BOLD_TEXT_GLOBAL_VALUE: bool = true;

/// The global's value after the script runs. The assignment is
/// unconditional, so whatever was there before (nothing, or an
/// earlier value) is replaced with `true`. When Bold Text is
/// off the script is not run at all and the global stays unset;
/// that choice is the caller's, not this module's.
pub fn opentubex_bold_text_after_startup(_previous: Option<bool>) -> bool {
    BOLD_TEXT_GLOBAL_VALUE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_sets_the_bold_text_global_to_true() {
        assert_eq!(BOLD_TEXT_GLOBAL_NAME, "opentubexBoldText");
        assert!(opentubex_bold_text_after_startup(None));
    }

    #[test]
    fn the_assignment_overwrites_any_earlier_value() {
        assert!(opentubex_bold_text_after_startup(Some(false)));
        assert!(opentubex_bold_text_after_startup(Some(true)));
    }
}
