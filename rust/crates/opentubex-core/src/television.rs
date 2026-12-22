//! Port of `src/renderer/helpers/television.js`. There is no JavaScript
//! unit test for this module; the tests below cover the branches of the
//! source expression.
//!
//! The caller supplies the two inputs the source reads from its
//! environment: the build-time `process.env.IS_ANDROID` boolean and the
//! `globalThis.opentubexTelevision` value the Android UI plugin sets
//! before the page's scripts run (`None` when it set nothing, or set a
//! non-boolean, which the source's `=== true` check also rejects).

/// Whether the app starts on a TV or TV box, so settings can start with
/// defaults for TVs.
pub fn starts_on_television(is_android: bool, television_flag: Option<bool>) -> bool {
    is_android && television_flag == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_television_starts_on_television() {
        assert!(starts_on_television(true, Some(true)));
    }

    #[test]
    fn android_without_the_flag_is_not_a_television() {
        assert!(!starts_on_television(true, Some(false)));
        assert!(!starts_on_television(true, None));
    }

    #[test]
    fn the_flag_alone_is_not_enough_off_android() {
        assert!(!starts_on_television(false, Some(true)));
        assert!(!starts_on_television(false, None));
    }
}
