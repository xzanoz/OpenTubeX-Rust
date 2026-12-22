//! Port of `src/main/dbusNodeTransport.js`.
//!
//! Caller boundary: dbus-native, Node sockets, and the Bun transport this
//! stub mirrors stay with the caller. The whole module is one decision:
//! connecting through this transport is unavailable, so dbus-native
//! falls back to Node sockets. No JS unit test covers it; the test
//! follows the source.

/// `exports.connect`: always the unavailable result (`null` in JS),
/// whatever the caller would have connected to.
pub fn connect() -> Option<()> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connect_is_always_unavailable() {
        assert!(connect().is_none());
        assert!(connect().is_none());
    }
}
