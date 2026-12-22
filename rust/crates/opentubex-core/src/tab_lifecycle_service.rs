//! Port of `src/renderer/tabs/TabLifecycleService.js`. There is no
//! JavaScript unit test for this module itself (other tests register
//! hooks through it); the tests below cover its branches.
//!
//! Explicit lifecycle hooks for logical tab content. These replace
//! RouterView-only leave hooks for content that remains mounted while
//! its tab is hidden. The caller owns the hook objects and their async
//! execution: [`TabLifecycleService::run_with`] calls each hook in
//! registration order and collects failures instead of logging them,
//! so the caller can report `Tab lifecycle hook "<name>" failed for
//! tab <id>:` like the JS `console.error`. Two adaptations: each
//! registration is a distinct entry here, where the JS `Set` collapses
//! registering the same hooks object twice, and hooks cannot register
//! or unregister while a run is in progress (the JS snapshot semantics
//! are kept: hooks added during a run do not run in it, hooks removed
//! during it still do).

/// A failed hook of a run, for the caller to log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookFailure {
    pub tab_id: String,
    pub hook_name: String,
}

/// Lifecycle hooks by tab, in registration order.
#[derive(Debug, Default)]
pub struct TabLifecycleService<H> {
    tabs: Vec<(String, Vec<(u64, H)>)>,
    next_token: u64,
}

impl<H> TabLifecycleService<H> {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            next_token: 0,
        }
    }

    /// Registers `hooks` for a tab and returns the token that
    /// unregisters exactly this registration.
    pub fn register(&mut self, tab_id: &str, hooks: H) -> u64 {
        let token = self.next_token;
        self.next_token += 1;
        match self.tabs.iter_mut().find(|(id, _)| id == tab_id) {
            Some((_, tab_hooks)) => tab_hooks.push((token, hooks)),
            None => self.tabs.push((tab_id.to_string(), vec![(token, hooks)])),
        }
        token
    }

    /// Removes one registration; a tab left without hooks is dropped.
    pub fn unregister(&mut self, token: u64) {
        for (_, tab_hooks) in &mut self.tabs {
            tab_hooks.retain(|(registered, _)| *registered != token);
        }
        self.tabs.retain(|(_, tab_hooks)| !tab_hooks.is_empty());
    }

    /// Runs `hook_name` on every hooks object of the tab, in
    /// registration order. `run_hook` returns `None` when the object
    /// has no such hook (the JS checks `typeof hook === 'function'`)
    /// and `Some(Err(_))` when it failed; a failure never prevents
    /// the remaining hooks, such as player teardown or progress
    /// persistence, from running.
    pub fn run_with<C, E>(
        &self,
        tab_id: &str,
        hook_name: &str,
        context: &C,
        mut run_hook: impl FnMut(&H, &str, &C) -> Option<Result<(), E>>,
    ) -> Vec<HookFailure> {
        let mut failures = Vec::new();
        let Some((_, tab_hooks)) = self.tabs.iter().find(|(id, _)| id == tab_id) else {
            return failures;
        };
        // Snapshot first, like the JS `[...tabHooks]`.
        let snapshot: Vec<&H> = tab_hooks.iter().map(|(_, hooks)| hooks).collect();
        for hooks in snapshot {
            if let Some(Err(_)) = run_hook(hooks, hook_name, context) {
                failures.push(HookFailure {
                    tab_id: tab_id.to_string(),
                    hook_name: hook_name.to_string(),
                });
            }
        }
        failures
    }

    /// Drops every hook of a tab.
    pub fn clear(&mut self, tab_id: &str) {
        self.tabs.retain(|(id, _)| id != tab_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service() -> TabLifecycleService<Vec<&'static str>> {
        TabLifecycleService::new()
    }

    #[test]
    fn hooks_run_in_registration_order_per_tab() {
        let mut service = service();
        service.register("a", vec!["first"]);
        service.register("b", vec!["other tab"]);
        service.register("a", vec!["second"]);

        let mut ran = Vec::new();
        let failures = service.run_with("a", "activate", &(), |hooks, name, _| {
            assert_eq!(name, "activate");
            ran.extend(hooks.iter().copied());
            Some(Ok::<(), ()>(()))
        });
        assert!(failures.is_empty());
        assert_eq!(ran, ["first", "second"]);
    }

    #[test]
    fn a_failing_hook_does_not_prevent_the_remaining_hooks() {
        let mut service = service();
        service.register("a", vec!["teardown"]);
        service.register("a", vec!["persist"]);

        let mut ran = Vec::new();
        let failures = service.run_with("a", "beforeDispose", &(), |hooks, _, _| {
            ran.extend(hooks.iter().copied());
            if hooks[0] == "teardown" {
                Some(Err("boom"))
            } else {
                Some(Ok(()))
            }
        });
        assert_eq!(ran, ["teardown", "persist"]);
        assert_eq!(
            failures,
            [HookFailure {
                tab_id: "a".to_string(),
                hook_name: "beforeDispose".to_string(),
            }]
        );
    }

    #[test]
    fn missing_hooks_and_unknown_tabs_are_skipped() {
        let mut service = service();
        service.register("a", vec!["only activate"]);

        let failures = service.run_with("a", "deactivate", &(), |_, _, _| None::<Result<(), ()>>);
        assert!(failures.is_empty());
        let failures = service.run_with(
            "nope",
            "activate",
            &(),
            |_, _, _| -> Option<Result<(), ()>> { panic!("no hook of an unknown tab runs") },
        );
        assert!(failures.is_empty());
    }

    #[test]
    fn unregister_removes_only_its_registration_and_clear_drops_the_tab() {
        let mut service = service();
        let first = service.register("a", vec!["first"]);
        service.register("a", vec!["second"]);
        service.register("b", vec!["other"]);

        service.unregister(first);
        let mut ran = Vec::new();
        service.run_with("a", "activate", &(), |hooks, _, _| {
            ran.extend(hooks.iter().copied());
            Some(Ok::<(), ()>(()))
        });
        assert_eq!(ran, ["second"]);

        service.clear("a");
        service.run_with("a", "activate", &(), |_, _, _| -> Option<Result<(), ()>> {
            panic!("cleared hooks do not run")
        });
        // Other tabs keep their hooks, and clearing twice is harmless.
        service.clear("a");
        let mut ran = Vec::new();
        service.run_with("b", "activate", &(), |hooks, _, _| {
            ran.extend(hooks.iter().copied());
            Some(Ok::<(), ()>(()))
        });
        assert_eq!(ran, ["other"]);
    }
}
