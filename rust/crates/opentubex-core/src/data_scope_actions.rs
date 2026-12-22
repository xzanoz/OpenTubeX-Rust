//! Port of `src/renderer/helpers/dataScopeActions.js`.
//!
//! Caller boundary: the caller owns the promises. It registers each
//! wrapped action or held work with [`ScopedActions::begin`] or
//! [`ScopedActions::hold`], reports completion with
//! [`ScopedActions::finish`], and only commits while
//! [`ScopedActions::commit_allowed`] holds for the scope the action
//! started in. Settling mirrors `settleScopedActions`: run the flushes,
//! wait for everything running, repeat; [`ScopedActions::settle_step`]
//! is one pass of that loop, so the caller waits between passes. No
//! JavaScript unit test covers this file directly, so the tests follow
//! the branches of the source.

use std::collections::HashSet;

/// Identifies one running action or held piece of work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RunningToken(u64);

/// Identifies one registered flush.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FlushToken(u64);

type Flush = Box<dyn FnMut() -> Result<(), String>>;

/// The running set and flush registry the original keeps module-level.
#[derive(Default)]
pub struct ScopedActions {
    running: HashSet<RunningToken>,
    flushes: Vec<(FlushToken, Flush)>,
    next_token: u64,
}

impl ScopedActions {
    pub fn new() -> Self {
        Self::default()
    }

    fn token(&mut self) -> u64 {
        self.next_token += 1;
        self.next_token
    }

    /// Registers a wrapped action that started in `scope`, as
    /// `scopedActions` does before running it.
    pub fn begin(&mut self, scope: Option<&str>) -> (RunningToken, Option<String>) {
        let token = RunningToken(self.token());
        self.running.insert(token);
        (token, scope.map(str::to_string))
    }

    /// Registers work a profile switch must wait for, as `holdDataScope`.
    pub fn hold(&mut self) -> RunningToken {
        let token = RunningToken(self.token());
        self.running.insert(token);
        token
    }

    /// Drops finished work, whether it resolved or rejected.
    pub fn finish(&mut self, token: RunningToken) {
        self.running.remove(&token);
    }

    pub fn running_count(&self) -> usize {
        self.running.len()
    }

    /// A commit applies only while the scope the action started in is
    /// still the active one.
    pub fn commit_allowed(started_in: Option<&str>, active: Option<&str>) -> bool {
        started_in == active
    }

    /// Registers a flush to run before each profile switch, as
    /// `flushBeforeDataScopeSwitch`; the token unregisters it.
    pub fn flush_before_switch(&mut self, flush: Flush) -> FlushToken {
        let token = FlushToken(self.token());
        self.flushes.push((token, flush));
        token
    }

    pub fn unregister_flush(&mut self, token: FlushToken) {
        self.flushes.retain(|(id, _)| *id != token);
    }

    /// Runs every flush, collecting their errors for the caller to log;
    /// one failing flush does not stop the others.
    pub fn run_flushes(&mut self) -> Vec<String> {
        let mut errors = Vec::new();
        for (_, flush) in &mut self.flushes {
            if let Err(error) = flush() {
                errors.push(error);
            }
        }
        errors
    }

    /// One pass of `settleScopedActions`: flush, then report whether
    /// nothing runs. The caller waits for the running work and repeats
    /// while this returns `false`, so work the flushes start, including
    /// work started while earlier work finished, settles first. When it
    /// returns `true` the caller runs its `then` immediately, before
    /// another action can start.
    pub fn settle_step(&mut self) -> (bool, Vec<String>) {
        let errors = self.run_flushes();
        (self.running.is_empty(), errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn commits_only_apply_in_the_scope_the_action_started_in() {
        assert!(ScopedActions::commit_allowed(None, None));
        assert!(ScopedActions::commit_allowed(Some("p1"), Some("p1")));
        assert!(!ScopedActions::commit_allowed(Some("p1"), None));
        assert!(!ScopedActions::commit_allowed(None, Some("p1")));
        assert!(!ScopedActions::commit_allowed(Some("p1"), Some("p2")));
    }

    #[test]
    fn settling_waits_for_actions_and_held_work() {
        let mut actions = ScopedActions::new();
        let (action, scope) = actions.begin(Some("p1"));
        assert_eq!(scope.as_deref(), Some("p1"));
        let held = actions.hold();
        assert_eq!(actions.settle_step(), (false, Vec::new()));
        actions.finish(action);
        assert!(!actions.settle_step().0);
        actions.finish(held);
        assert_eq!(actions.settle_step(), (true, Vec::new()));
        // Finishing twice is harmless, as deleting from the set is.
        actions.finish(held);
        assert_eq!(actions.running_count(), 0);
    }

    #[test]
    fn flushes_run_before_settling_and_can_hold_the_switch() {
        let mut actions = ScopedActions::new();
        let started = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&started);
        let token = actions.flush_before_switch(Box::new(move || {
            seen.borrow_mut().push("flush");
            Ok(())
        }));
        actions.flush_before_switch(Box::new(|| Err("flush failed".to_string())));
        let (settled, errors) = actions.settle_step();
        assert!(settled);
        assert_eq!(errors, vec!["flush failed".to_string()]);
        assert_eq!(*started.borrow(), vec!["flush"]);

        actions.unregister_flush(token);
        let (_, errors) = actions.settle_step();
        assert_eq!(errors.len(), 1);
        assert_eq!(*started.borrow(), vec!["flush"]);
    }
}
