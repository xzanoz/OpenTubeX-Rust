//! The browser-extension marker, ported from `browser-extension/marker.js`.
//!
//! The extension defines a frozen `opentubexExtension` object on the
//! global so the web app can tell that the extension's request rules are
//! active. The protocol number is bumped when the app needs different
//! rules.
//!
//! There is no direct JavaScript unit test for this module, so the tests
//! below cover each branch of the source instead.
//!
//! Caller boundary: the caller defines the property on its global object
//! (or reads it back); this module carries the property name, the
//! protocol value, and the descriptor flags the source's
//! `Object.defineProperty` call produces.

/// The global property the extension defines.
pub const MARKER_PROPERTY_NAME: &str = "opentubexExtension";

/// The current marker protocol. Bump it when the app needs different
/// request rules from the extension.
pub const MARKER_PROTOCOL: u32 = 1;

/// The property descriptor flags of the marker. `Object.defineProperty`
/// defaults every flag to `false` when only a `value` is given, and the
/// value object itself is frozen, so the marker can neither be
/// reassigned, enumerated, reconfigured, nor mutated in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkerDescriptor {
    pub writable: bool,
    pub enumerable: bool,
    pub configurable: bool,
    pub value_frozen: bool,
}

pub const MARKER_DESCRIPTOR: MarkerDescriptor = MarkerDescriptor {
    writable: false,
    enumerable: false,
    configurable: false,
    value_frozen: true,
};

/// The marker value: `{ protocol: 1 }`, frozen. The field is private
/// and there is no setter, mirroring the frozen JavaScript object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtensionMarker {
    protocol: u32,
}

impl ExtensionMarker {
    /// The marker this extension defines.
    pub fn current() -> Self {
        Self {
            protocol: MARKER_PROTOCOL,
        }
    }

    /// A marker read back from a page, where another extension version
    /// may have defined a different protocol.
    pub fn from_protocol(protocol: u32) -> Self {
        Self { protocol }
    }

    pub fn protocol(&self) -> u32 {
        self.protocol
    }

    /// Whether this marker speaks exactly the protocol the app expects.
    /// A different protocol means the app needs different rules, so it
    /// does not count as this extension being active for those rules.
    pub fn matches_protocol(&self, expected: u32) -> bool {
        self.protocol == expected
    }
}

/// Whether the extension's request rules are active for `expected`
/// protocol: a marker must be present and speak that protocol.
pub fn extension_rules_active(marker: Option<&ExtensionMarker>, expected: u32) -> bool {
    marker.is_some_and(|marker| marker.matches_protocol(expected))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_marker_is_protocol_one_under_the_expected_name() {
        assert_eq!(MARKER_PROPERTY_NAME, "opentubexExtension");
        assert_eq!(ExtensionMarker::current().protocol(), 1);
        assert_eq!(MARKER_PROTOCOL, 1);
    }

    #[test]
    fn descriptor_matches_define_property_defaults_and_freeze() {
        assert!(!std::hint::black_box(MARKER_DESCRIPTOR.writable));
        assert!(!std::hint::black_box(MARKER_DESCRIPTOR.enumerable));
        assert!(!std::hint::black_box(MARKER_DESCRIPTOR.configurable));
        assert!(std::hint::black_box(MARKER_DESCRIPTOR.value_frozen));
    }

    #[test]
    fn rules_are_active_only_for_a_present_matching_marker() {
        let current = ExtensionMarker::current();
        assert!(extension_rules_active(Some(&current), MARKER_PROTOCOL));
        assert!(!extension_rules_active(Some(&current), MARKER_PROTOCOL + 1));
        assert!(!extension_rules_active(None, MARKER_PROTOCOL));

        let older = ExtensionMarker::from_protocol(0);
        assert!(!extension_rules_active(Some(&older), MARKER_PROTOCOL));
        assert!(older.matches_protocol(0));
    }
}
