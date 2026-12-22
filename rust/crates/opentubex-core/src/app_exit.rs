//! Port of `src/renderer/helpers/appExit.js`.
//!
//! Caller boundary: closing the Android app destroys its page without
//! `beforeunload`, so work that must survive it runs first. The caller
//! owns the task callbacks and the tracked write futures, identified
//! here by caller-chosen ids, and runs them with the timeout fallback;
//! this keeps the two registries and the order they settle in.

/// Quitting must not hang on a write that never settles: the caller
/// abandons the exit tasks after this many milliseconds.
pub const EXIT_TASKS_TIMEOUT_MS: u64 = 2000;

/// The exit tasks and the writes quitting waits for, each a set in the
/// original, so registering the same id twice counts once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppExit<Id> {
    tasks: Vec<Id>,
    running_writes: Vec<Id>,
}

impl<Id: PartialEq> AppExit<Id> {
    pub fn new() -> Self {
        AppExit {
            tasks: Vec::new(),
            running_writes: Vec::new(),
        }
    }

    /// Registers a task quitting runs; it may start tracked writes.
    pub fn add_task(&mut self, task: Id) {
        if !self.tasks.contains(&task) {
            self.tasks.push(task);
        }
    }

    pub fn remove_task(&mut self, task: &Id) {
        self.tasks.retain(|registered| registered != task);
    }

    /// Lets quitting wait for a write, such as a history save, even after
    /// the page that started it has closed, and not only for the latest
    /// one. The caller reports each write through
    /// [`AppExit::settle_write`] when it settles, either way.
    pub fn track_write(&mut self, write: Id) {
        if !self.running_writes.contains(&write) {
            self.running_writes.push(write);
        }
    }

    pub fn settle_write(&mut self, write: &Id) {
        self.running_writes.retain(|tracked| tracked != write);
    }

    /// The tasks to run when quitting starts, in registration order; the
    /// caller settles all of them before waiting on the writes.
    pub fn tasks_to_run(&self) -> &[Id] {
        &self.tasks
    }

    /// The writes still running. The caller awaits these in rounds,
    /// re-reading after each round, so writes the tasks started, and
    /// ones playback starts during the wait, are waited for too, until
    /// none are left or the timeout passes.
    pub fn running_writes(&self) -> &[Id] {
        &self.running_writes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tasks_register_once_and_can_be_removed() {
        let mut exit = AppExit::new();
        exit.add_task("save-position");
        exit.add_task("save-history");
        exit.add_task("save-position");
        assert_eq!(exit.tasks_to_run(), ["save-position", "save-history"]);

        exit.remove_task(&"save-position");
        exit.remove_task(&"never-registered");
        assert_eq!(exit.tasks_to_run(), ["save-history"]);
    }

    #[test]
    fn every_tracked_write_is_waited_for_until_it_settles() {
        let mut exit = AppExit::new();
        exit.track_write(1);
        exit.track_write(2);
        exit.track_write(1);
        assert_eq!(exit.running_writes(), [1, 2]);

        exit.settle_write(&1);
        assert_eq!(exit.running_writes(), [2]);
        // A write started during the wait joins the next round.
        exit.track_write(3);
        assert_eq!(exit.running_writes(), [2, 3]);

        exit.settle_write(&2);
        exit.settle_write(&3);
        exit.settle_write(&3);
        assert!(exit.running_writes().is_empty());
    }

    #[test]
    fn quitting_waits_at_most_the_timeout() {
        assert_eq!(EXIT_TASKS_TIMEOUT_MS, 2000);
        let exit = AppExit::<u32>::new();
        assert!(exit.tasks_to_run().is_empty());
        assert!(exit.running_writes().is_empty());
    }
}
