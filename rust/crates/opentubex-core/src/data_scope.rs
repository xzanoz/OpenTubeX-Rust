//! Port of `src/datastores/handlers/dataScope.js`.
//!
//! Caller boundary: the JavaScript keeps the scope in a module-level
//! variable shared by every datastore handler. Here the caller owns one
//! [`DataScope`] and reads [`DataScope::get`] wherever a request
//! captures its scope; there is no global state. As in the original, an
//! operation run under another scope must make each request
//! synchronously or capture the scope itself. No JavaScript unit test
//! covers this module directly, so the tests below are derived from the
//! source branches.

use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

/// The data scope that history, watch stats, recommendations, playlists
/// and search history requests use: a separate profile's ID, or `None`
/// for the data the other profiles share.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataScope {
    current: Option<String>,
}

impl DataScope {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self) -> Option<&str> {
        self.current.as_deref()
    }

    pub fn set(&mut self, scope: Option<&str>) {
        self.current = scope.map(str::to_string);
    }

    /// Runs `operation` with the handlers of another data scope, for
    /// work on data the app doesn't show, such as restoring a backup.
    /// The previous scope is restored afterwards, even if `operation`
    /// panics, mirroring the JavaScript `try`/`finally`.
    pub fn with_scope<T>(
        &mut self,
        scope: Option<&str>,
        operation: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let previous = std::mem::replace(&mut self.current, scope.map(str::to_string));
        let result = catch_unwind(AssertUnwindSafe(|| operation(self)));
        self.current = previous;
        match result {
            Ok(value) => value,
            Err(payload) => resume_unwind(payload),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_shared_and_round_trips() {
        let mut scope = DataScope::new();
        assert_eq!(scope.get(), None);
        scope.set(Some("profile-1"));
        assert_eq!(scope.get(), Some("profile-1"));
        scope.set(None);
        assert_eq!(scope.get(), None);
    }

    #[test]
    fn with_scope_restores_previous_and_nests() {
        let mut scope = DataScope::new();
        scope.set(Some("outer"));
        let seen = scope.with_scope(Some("inner"), |scope| {
            let inner = scope.get().map(str::to_string);
            let nested = scope.with_scope(None, |scope| scope.get().map(str::to_string));
            assert_eq!(nested, None);
            assert_eq!(scope.get(), Some("inner"), "nested call restores inner");
            inner
        });
        assert_eq!(seen.as_deref(), Some("inner"));
        assert_eq!(scope.get(), Some("outer"));
    }

    #[test]
    fn with_scope_restores_after_panic() {
        let mut scope = DataScope::new();
        scope.set(Some("outer"));
        let result = catch_unwind(AssertUnwindSafe(|| {
            scope.with_scope(Some("inner"), |_| panic!("boom"))
        }));
        assert!(result.is_err());
        assert_eq!(scope.get(), Some("outer"));
    }
}
