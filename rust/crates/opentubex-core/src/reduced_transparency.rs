//! Reduced transparency preference, ported from
//! `src/renderer/helpers/reducedTransparency.js`.
//!
//! Caller boundary: the caller owns the iOS native observer
//! (`observeIosReduceTransparency`), `window.matchMedia`, its `change`
//! listener, and `document.documentElement.toggleAttribute`. It asks
//! this module which source to use and what attribute state to apply,
//! and logs failures with the prefix below. No JavaScript unit test
//! covers this file, so the tests cover the source branches directly.

/// The attribute toggled on the root element.
pub const REDUCED_TRANSPARENCY_ATTRIBUTE: &str = "data-reduced-transparency";

/// The media query used outside iOS, where WebKit does not implement
/// `prefers-reduced-transparency` and iOS reports it natively instead.
pub const REDUCED_TRANSPARENCY_MEDIA_QUERY: &str = "(prefers-reduced-transparency: reduce)";

/// Prefix of the `console.error` when observing iOS fails.
pub const OBSERVE_ERROR_PREFIX: &str = "Failed to observe Reduce Transparency:";

/// Where the current value comes from, per `process.env.IS_IOS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransparencySource {
    /// iOS: subscribe to the native observer; its callback applies
    /// each reported value. There is no initial synchronous apply.
    IosNativeObserver,
    /// Elsewhere: read the media query, apply it immediately, and
    /// re-apply on every `change` event.
    MediaQuery,
}

/// The source branch taken at module load. JavaScript tests
/// `process.env.IS_IOS` for truthiness, so the caller passes that
/// already-reduced boolean.
pub fn transparency_source(is_ios: bool) -> TransparencySource {
    if is_ios {
        TransparencySource::IosNativeObserver
    } else {
        TransparencySource::MediaQuery
    }
}

/// Whether startup applies a value synchronously: only the media
/// query branch calls `applyReducedTransparency(matches)` at load.
pub fn applies_at_startup(source: TransparencySource) -> bool {
    source == TransparencySource::MediaQuery
}

/// `applyReducedTransparency(reduce)`: `toggleAttribute(name, reduce)`
/// sets the attribute to the empty string when `reduce` is true and
/// removes it when false. `Some("")` means set, `None` means remove.
pub fn attribute_value(reduce: bool) -> Option<&'static str> {
    if reduce {
        Some("")
    } else {
        None
    }
}

/// The media query `change` handler re-reads `matches` rather than
/// using an event payload, so it is the same apply as startup.
pub fn attribute_value_on_change(matches: bool) -> Option<&'static str> {
    attribute_value(matches)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ios_uses_native_observer_without_startup_apply() {
        let source = transparency_source(true);
        assert_eq!(source, TransparencySource::IosNativeObserver);
        assert!(!applies_at_startup(source));
    }

    #[test]
    fn non_ios_uses_media_query_with_startup_apply() {
        let source = transparency_source(false);
        assert_eq!(source, TransparencySource::MediaQuery);
        assert!(applies_at_startup(source));
        assert_eq!(
            REDUCED_TRANSPARENCY_MEDIA_QUERY,
            "(prefers-reduced-transparency: reduce)"
        );
    }

    #[test]
    fn reduce_sets_empty_attribute_and_clear_removes_it() {
        assert_eq!(attribute_value(true), Some(""));
        assert_eq!(attribute_value(false), None);
        assert_eq!(REDUCED_TRANSPARENCY_ATTRIBUTE, "data-reduced-transparency");
    }

    #[test]
    fn change_handler_applies_the_fresh_matches_value() {
        assert_eq!(attribute_value_on_change(true), Some(""));
        assert_eq!(attribute_value_on_change(false), None);
    }

    #[test]
    fn observe_error_prefix_matches_the_console_message() {
        assert_eq!(
            OBSERVE_ERROR_PREFIX,
            "Failed to observe Reduce Transparency:"
        );
    }
}
