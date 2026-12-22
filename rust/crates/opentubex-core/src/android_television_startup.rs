//! Port of `src/renderer/startup/android-television.js`:
//! `AndroidUiPlugin.java` runs it before the page's scripts on
//! TVs and TV boxes (see `Television.java`), so settings can
//! start with defaults for TVs.
//!
//! Caller boundary: deciding that the device is a television,
//! injecting and running the script before the page's own
//! scripts, and reading the flag back (the `=== true` check in
//! `helpers/television.js`, already ported as `television.rs`)
//! stay with the caller. This module only carries the one
//! assignment the script makes. There is no JavaScript unit
//! test for this script, so the tests below follow its line.

/// The global the script sets: `globalThis.opentubexTelevision`.
pub const TELEVISION_GLOBAL_NAME: &str = "opentubexTelevision";

/// The value it sets, the boolean `true` (readers compare with
/// `=== true`, so a truthy non-boolean would not count).
pub const TELEVISION_GLOBAL_VALUE: bool = true;

/// The global's value after the script runs. The assignment is
/// unconditional, so whatever was there before (nothing, or an
/// earlier value) is replaced with `true`.
pub fn opentubex_television_after_startup(_previous: Option<bool>) -> bool {
    TELEVISION_GLOBAL_VALUE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_sets_the_television_global_to_true() {
        assert_eq!(TELEVISION_GLOBAL_NAME, "opentubexTelevision");
        assert!(opentubex_television_after_startup(None));
    }

    #[test]
    fn the_assignment_overwrites_any_earlier_value() {
        assert!(opentubex_television_after_startup(Some(false)));
        assert!(opentubex_television_after_startup(Some(true)));
    }
}
