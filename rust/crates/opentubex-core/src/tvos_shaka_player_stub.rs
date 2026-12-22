//! The property-access rules of the tvOS Shaka Player stand-in
//! (`src/tvos/stubs/shaka-player.js`), which shared player helpers
//! import and some extend while they load; the tvOS app itself
//! plays through AVPlayer.
//!
//! Caller boundary: the proxy, the stub class modules can extend,
//! and caching created stubs on the target stay with the caller.
//! There is no JavaScript unit test for this stub, so the tests
//! below follow its rules. Preserved quirks: `then` reads as
//! `undefined` so the stub is never mistaken for a promise, and
//! calling a stub returns `undefined` rather than another stub.

/// What reading a property from a stub yields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyAccess {
    /// `prototype` is the class prototype, so modules can extend
    /// the stub and reach what they put there.
    Prototype,
    /// Symbols and `then` read as `undefined`.
    Undefined,
    /// Any other property is itself a stub, created on first read
    /// and cached on the target after that.
    Stub { create: bool },
}

/// Classify a property read: `is_symbol` marks a symbol key, and
/// `already_present` whether the target already holds the name.
pub fn property_access(property: &str, is_symbol: bool, already_present: bool) -> PropertyAccess {
    if property == "prototype" {
        PropertyAccess::Prototype
    } else if is_symbol || property == "then" {
        PropertyAccess::Undefined
    } else {
        PropertyAccess::Stub {
            create: !already_present,
        }
    }
}

/// Calling a stub yields `undefined`, never another stub.
pub fn call_result() -> Option<()> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prototype_passes_through_even_when_cached() {
        assert_eq!(
            property_access("prototype", false, false),
            PropertyAccess::Prototype
        );
        assert_eq!(
            property_access("prototype", false, true),
            PropertyAccess::Prototype
        );
    }

    #[test]
    fn symbols_and_then_read_as_undefined() {
        assert_eq!(
            property_access("then", false, false),
            PropertyAccess::Undefined
        );
        assert_eq!(
            property_access("Symbol.iterator", true, false),
            PropertyAccess::Undefined
        );
        // A cached `then` still reads as undefined.
        assert_eq!(
            property_access("then", false, true),
            PropertyAccess::Undefined
        );
    }

    #[test]
    fn other_properties_are_stubs_created_once() {
        assert_eq!(
            property_access("Player", false, false),
            PropertyAccess::Stub { create: true }
        );
        assert_eq!(
            property_access("Player", false, true),
            PropertyAccess::Stub { create: false }
        );
    }

    #[test]
    fn calling_a_stub_returns_undefined() {
        assert_eq!(call_result(), None);
    }
}
