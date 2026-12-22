//! Port of `src/renderer/tabs/TabRuntimeRegistry.js`. There is no
//! JavaScript unit test for this module; the tests below cover its
//! branches.
//!
//! Registry for non-serializable logical-tab renderer state. The
//! caller owns the root elements and the mount promises: registering
//! a root returns a token whose [`TabRuntimeRegistry::unregister_root`]
//! clears the root only while it is still the registered one (the JS
//! closure compares identity), and waiting for a mount returns either
//! the settled outcome or a waiter token that a later mark or dispose
//! reports as resolved, for the caller to resolve its promise with.

/// The outcome of waiting for a tab to mount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MountWait {
    /// The revision already settled; whether it mounted.
    Ready(bool),
    /// Still pending; the waiter token a mark or dispose resolves.
    Pending(u64),
}

/// A waiter a mark or dispose resolved, for the caller to settle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedWaiter {
    pub token: u64,
    pub mounted: bool,
}

#[derive(Debug)]
struct Runtime<R> {
    root: Option<(u64, R)>,
    mounted_revision: i64,
    mount_succeeded: bool,
    mount_waiters: Vec<(u64, i64)>,
}

impl<R> Default for Runtime<R> {
    fn default() -> Self {
        Self {
            root: None,
            mounted_revision: 0,
            mount_succeeded: false,
            mount_waiters: Vec::new(),
        }
    }
}

/// Per-tab runtime state, created on first use of a tab.
#[derive(Debug, Default)]
pub struct TabRuntimeRegistry<R> {
    runtimes: Vec<(String, Runtime<R>)>,
    next_token: u64,
}

impl<R> TabRuntimeRegistry<R> {
    pub fn new() -> Self {
        Self {
            runtimes: Vec::new(),
            next_token: 0,
        }
    }

    fn runtime(&mut self, tab_id: &str) -> &mut Runtime<R> {
        if let Some(index) = self.runtimes.iter().position(|(id, _)| id == tab_id) {
            return &mut self.runtimes[index].1;
        }
        self.runtimes.push((tab_id.to_string(), Runtime::default()));
        &mut self.runtimes.last_mut().expect("just pushed").1
    }

    fn token(&mut self) -> u64 {
        let token = self.next_token;
        self.next_token += 1;
        token
    }

    /// Registers a tab's root element, replacing any previous one, and
    /// returns the token that unregisters it.
    pub fn register_root(&mut self, tab_id: &str, root: R) -> u64 {
        let token = self.token();
        self.runtime(tab_id).root = Some((token, root));
        token
    }

    /// Clears the root a registration token installed, unless another
    /// root replaced it meanwhile.
    pub fn unregister_root(&mut self, tab_id: &str, token: u64) {
        if let Some((_, runtime)) = self.runtimes.iter_mut().find(|(id, _)| id == tab_id) {
            if runtime
                .root
                .as_ref()
                .is_some_and(|(registered, _)| *registered == token)
            {
                runtime.root = None;
            }
        }
    }

    pub fn get_root(&self, tab_id: &str) -> Option<&R> {
        self.runtimes
            .iter()
            .find(|(id, _)| id == tab_id)
            .and_then(|(_, runtime)| runtime.root.as_ref().map(|(_, root)| root))
    }

    /// Records a successful mount and resolves the waiters it covers.
    /// A stale revision does not move the recorded state backwards,
    /// but waiters the recorded revision already covers still resolve.
    pub fn mark_mounted(&mut self, tab_id: &str, mount_revision: i64) -> Vec<ResolvedWaiter> {
        let runtime = self.runtime(tab_id);
        if mount_revision >= runtime.mounted_revision {
            runtime.mounted_revision = mount_revision;
            runtime.mount_succeeded = true;
        }
        let succeeded = runtime.mount_succeeded;
        resolve_covered(runtime, succeeded)
    }

    /// Records a failed mount. Waiters it covers resolve as not
    /// mounted, even when an earlier revision had mounted.
    pub fn mark_mount_failed(&mut self, tab_id: &str, mount_revision: i64) -> Vec<ResolvedWaiter> {
        let runtime = self.runtime(tab_id);
        if mount_revision >= runtime.mounted_revision {
            runtime.mounted_revision = mount_revision;
            runtime.mount_succeeded = false;
        }
        resolve_covered(runtime, false)
    }

    /// Waits for a mount revision: ready at once when it already
    /// settled (revision 0 settles as not mounted, as in the JS),
    /// pending otherwise.
    pub fn wait_for_mount(&mut self, tab_id: &str, mount_revision: i64) -> MountWait {
        let token = self.token();
        let runtime = self.runtime(tab_id);
        if runtime.mounted_revision >= mount_revision {
            return MountWait::Ready(runtime.mount_succeeded);
        }
        runtime.mount_waiters.push((token, mount_revision));
        MountWait::Pending(token)
    }

    /// Drops a tab's runtime, resolving its waiters as not mounted.
    pub fn dispose(&mut self, tab_id: &str) -> Vec<ResolvedWaiter> {
        let Some(index) = self.runtimes.iter().position(|(id, _)| id == tab_id) else {
            return Vec::new();
        };
        let (_, runtime) = self.runtimes.remove(index);
        runtime
            .mount_waiters
            .into_iter()
            .map(|(token, _)| ResolvedWaiter {
                token,
                mounted: false,
            })
            .collect()
    }
}

fn resolve_covered<R>(runtime: &mut Runtime<R>, mounted: bool) -> Vec<ResolvedWaiter> {
    let mut resolved = Vec::new();
    runtime.mount_waiters.retain(|(token, revision)| {
        if *revision <= runtime.mounted_revision {
            resolved.push(ResolvedWaiter {
                token: *token,
                mounted,
            });
            false
        } else {
            true
        }
    });
    resolved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roots_register_replace_and_unregister_by_identity() {
        let mut registry = TabRuntimeRegistry::new();
        assert_eq!(registry.get_root("a"), None);

        let first = registry.register_root("a", "first");
        assert_eq!(registry.get_root("a"), Some(&"first"));
        let second = registry.register_root("a", "second");

        // The stale registration no longer owns the root.
        registry.unregister_root("a", first);
        assert_eq!(registry.get_root("a"), Some(&"second"));
        registry.unregister_root("a", second);
        assert_eq!(registry.get_root("a"), None);
        registry.unregister_root("missing", second);
    }

    #[test]
    fn waiters_resolve_when_their_revision_settles() {
        let mut registry = TabRuntimeRegistry::<()>::new();
        // Revision 0 is settled from the start, as not mounted.
        assert_eq!(registry.wait_for_mount("a", 0), MountWait::Ready(false));

        let MountWait::Pending(early) = registry.wait_for_mount("a", 1) else {
            panic!("revision 1 is pending");
        };
        let MountWait::Pending(late) = registry.wait_for_mount("a", 3) else {
            panic!("revision 3 is pending");
        };

        assert_eq!(
            registry.mark_mounted("a", 2),
            [ResolvedWaiter {
                token: early,
                mounted: true
            }]
        );
        assert_eq!(registry.wait_for_mount("a", 2), MountWait::Ready(true));
        assert_eq!(
            registry.mark_mount_failed("a", 3),
            [ResolvedWaiter {
                token: late,
                mounted: false
            }]
        );
        assert_eq!(registry.wait_for_mount("a", 3), MountWait::Ready(false));
    }

    #[test]
    fn stale_marks_do_not_move_the_state_backwards() {
        let mut registry = TabRuntimeRegistry::<()>::new();
        registry.mark_mounted("a", 5);
        // A stale failure neither unmounts nor resolves with failure
        // beyond the waiters the recorded revision covers: there are
        // none pending here, and the state stays mounted.
        assert!(registry.mark_mount_failed("a", 3).is_empty());
        assert_eq!(registry.wait_for_mount("a", 5), MountWait::Ready(true));

        // A stale success after a failure keeps the failure.
        registry.mark_mount_failed("a", 6);
        assert!(registry.mark_mounted("a", 4).is_empty());
        assert_eq!(registry.wait_for_mount("a", 6), MountWait::Ready(false));
    }

    #[test]
    fn dispose_resolves_waiters_and_forgets_the_tab() {
        let mut registry = TabRuntimeRegistry::new();
        registry.register_root("a", "root");
        let MountWait::Pending(waiter) = registry.wait_for_mount("a", 1) else {
            panic!("revision 1 is pending");
        };

        assert_eq!(
            registry.dispose("a"),
            [ResolvedWaiter {
                token: waiter,
                mounted: false
            }]
        );
        assert_eq!(registry.get_root("a"), None);
        assert_eq!(registry.wait_for_mount("a", 0), MountWait::Ready(false));
        assert!(registry.dispose("a").is_empty());
    }
}
