//! Port of `src/renderer/composables/useKeepAliveEffectScope.js`.
//!
//! Caller boundary: Vue's `getCurrentScope`, `onActivated` and
//! `onDeactivated` stay with the caller, which calls `resume`/`pause` on
//! the real effect scope when this reports an action. KeepAlive keeps
//! the component's state, but its reactive effects would keep running
//! while its DOM is detached; pausing on deactivation stops that until
//! the component is visible again.

/// What the caller should do to the effect scope, if anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeAction {
    Resume,
    Pause,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeepAliveEffectScope {
    /// Whether `getCurrentScope()` returned a scope (`scope?.` in JS).
    has_scope: bool,
    paused: bool,
}

impl KeepAliveEffectScope {
    pub fn new(has_scope: bool) -> Self {
        Self {
            has_scope,
            paused: false,
        }
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    /// `onActivated(() => scope?.resume())`.
    pub fn on_activated(&mut self) -> Option<ScopeAction> {
        if !self.has_scope {
            return None;
        }
        self.paused = false;
        Some(ScopeAction::Resume)
    }

    /// `onDeactivated(() => scope?.pause())`.
    pub fn on_deactivated(&mut self) -> Option<ScopeAction> {
        if !self.has_scope {
            return None;
        }
        self.paused = true;
        Some(ScopeAction::Pause)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deactivation_pauses_and_activation_resumes() {
        let mut scope = KeepAliveEffectScope::new(true);
        assert!(!scope.paused());
        assert_eq!(scope.on_deactivated(), Some(ScopeAction::Pause));
        assert!(scope.paused());
        assert_eq!(scope.on_activated(), Some(ScopeAction::Resume));
        assert!(!scope.paused());
    }

    #[test]
    fn repeated_lifecycle_events_repeat_the_action() {
        // The JS hooks call resume/pause unconditionally each time.
        let mut scope = KeepAliveEffectScope::new(true);
        assert_eq!(scope.on_activated(), Some(ScopeAction::Resume));
        assert_eq!(scope.on_activated(), Some(ScopeAction::Resume));
        assert_eq!(scope.on_deactivated(), Some(ScopeAction::Pause));
        assert_eq!(scope.on_deactivated(), Some(ScopeAction::Pause));
        assert!(scope.paused());
    }

    #[test]
    fn missing_scope_is_a_no_op() {
        let mut scope = KeepAliveEffectScope::default();
        assert_eq!(scope.on_deactivated(), None);
        assert_eq!(scope.on_activated(), None);
        assert!(!scope.paused());
    }
}
