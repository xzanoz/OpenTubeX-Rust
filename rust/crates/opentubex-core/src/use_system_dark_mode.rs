//! Port of `src/renderer/composables/useSystemDarkMode.js`.
//!
//! Caller boundary: `window.matchMedia`, its `change` listener and Vue's
//! `onScopeDispose` stay with the caller. This holds the dark flag: it
//! starts at the query's initial `matches`, follows change events while
//! the calling scope lives, and stops updating once disposed.

/// The media query the original subscribes to.
pub const PREFERS_DARK_QUERY: &str = "(prefers-color-scheme: dark)";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemDarkMode {
    dark: bool,
    subscribed: bool,
}

impl SystemDarkMode {
    /// `initial_matches` is `query.matches` when the composable runs.
    pub fn new(initial_matches: bool) -> Self {
        Self {
            dark: initial_matches,
            subscribed: true,
        }
    }

    pub fn dark(&self) -> bool {
        self.dark
    }

    /// A `change` event: `dark.value = event.matches`. After disposal
    /// the listener is removed, so late events change nothing.
    pub fn on_change(&mut self, matches: bool) {
        if self.subscribed {
            self.dark = matches;
        }
    }

    /// Scope disposal removes the listener. Returns whether this call
    /// removed it, so disposing twice removes it only once.
    pub fn dispose(&mut self) -> bool {
        let was_subscribed = self.subscribed;
        self.subscribed = false;
        was_subscribed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_at_initial_matches() {
        assert!(SystemDarkMode::new(true).dark());
        assert!(!SystemDarkMode::new(false).dark());
        assert_eq!(PREFERS_DARK_QUERY, "(prefers-color-scheme: dark)");
    }

    #[test]
    fn follows_change_events_while_scope_lives() {
        let mut mode = SystemDarkMode::new(false);
        mode.on_change(true);
        assert!(mode.dark());
        mode.on_change(true);
        assert!(mode.dark());
        mode.on_change(false);
        assert!(!mode.dark());
    }

    #[test]
    fn stops_updating_after_dispose() {
        let mut mode = SystemDarkMode::new(true);
        assert!(mode.dispose());
        mode.on_change(false);
        assert!(mode.dark());
        // A second disposal removes nothing.
        assert!(!mode.dispose());
    }
}
