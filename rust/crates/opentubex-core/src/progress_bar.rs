//! Port of `src/renderer/helpers/progressBar.js`.
//! The unit tests below mirror `tests/unit/progress-bar.test.mjs`.
//! The store's `commit` is injected as a closure receiving each mutation.

use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    pub icon: Vec<String>,
    pub message: String,
    pub percentage: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProgressUpdate {
    pub icon: Option<Vec<String>>,
    pub message: Option<String>,
    pub percentage: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ProgressMutation {
    Add { id: u64, progress: Progress },
    Update { id: u64, progress: ProgressUpdate },
    Remove { id: u64 },
}

static NEXT_OPERATION_ID: AtomicU64 = AtomicU64::new(0);

/// Adds an operation to the progress shown in the progress bar or as
/// progress toasts. Every running operation stays listed until it finishes.
pub struct ProgressBarOperation<F: FnMut(ProgressMutation)> {
    id: u64,
    finished: bool,
    commit: F,
}

pub fn start_progress_bar_operation<F: FnMut(ProgressMutation)>(
    mut commit: F,
    initial_progress: Progress,
) -> ProgressBarOperation<F> {
    let id = NEXT_OPERATION_ID.fetch_add(1, Ordering::Relaxed) + 1;
    commit(ProgressMutation::Add {
        id,
        progress: initial_progress,
    });
    ProgressBarOperation {
        id,
        finished: false,
        commit,
    }
}

impl<F: FnMut(ProgressMutation)> ProgressBarOperation<F> {
    pub fn update(&mut self, progress: ProgressUpdate) {
        if self.finished {
            return;
        }
        (self.commit)(ProgressMutation::Update {
            id: self.id,
            progress,
        });
    }

    pub fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        (self.commit)(ProgressMutation::Remove { id: self.id });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Clone, PartialEq, Debug)]
    struct Operation {
        id: u64,
        icon: Vec<String>,
        message: String,
        percentage: f64,
    }

    /// Mirrors the test store's mutations.
    fn create_store() -> (
        Rc<RefCell<Vec<Operation>>>,
        impl FnMut(ProgressMutation) + Clone,
    ) {
        let state = Rc::new(RefCell::new(Vec::new()));
        let commit_state = Rc::clone(&state);
        let commit = move |mutation: ProgressMutation| match mutation {
            ProgressMutation::Add { id, progress } => {
                commit_state.borrow_mut().push(Operation {
                    id,
                    icon: progress.icon,
                    message: progress.message,
                    percentage: progress.percentage,
                });
            }
            ProgressMutation::Update { id, progress } => {
                let mut operations = commit_state.borrow_mut();
                let operation = operations.iter_mut().find(|op| op.id == id).unwrap();
                if let Some(icon) = progress.icon {
                    operation.icon = icon;
                }
                if let Some(message) = progress.message {
                    operation.message = message;
                }
                if let Some(percentage) = progress.percentage {
                    operation.percentage = percentage;
                }
            }
            ProgressMutation::Remove { id } => {
                commit_state.borrow_mut().retain(|op| op.id != id);
            }
        };
        (state, commit)
    }

    fn progress(icon: &str, message: &str) -> Progress {
        Progress {
            icon: vec!["fas".to_string(), icon.to_string()],
            message: message.to_string(),
            percentage: 0.0,
        }
    }

    fn visible_messages(state: &Rc<RefCell<Vec<Operation>>>) -> Vec<String> {
        state.borrow().iter().map(|op| op.message.clone()).collect()
    }

    #[test]
    fn lists_every_running_operation_in_the_order_they_started() {
        let (state, commit) = create_store();
        let mut first =
            start_progress_bar_operation(commit.clone(), progress("rss", "Refreshing RSS feeds"));
        let mut second =
            start_progress_bar_operation(commit, progress("download", "Tool download: 0%"));

        first.update(ProgressUpdate {
            percentage: Some(50.0),
            ..Default::default()
        });
        second.update(ProgressUpdate {
            message: Some("Tool download: 25%".to_string()),
            percentage: Some(25.0),
            ..Default::default()
        });
        let shown: Vec<(String, f64)> = state
            .borrow()
            .iter()
            .map(|op| (op.message.clone(), op.percentage))
            .collect();
        assert_eq!(
            shown,
            vec![
                ("Refreshing RSS feeds".to_string(), 50.0),
                ("Tool download: 25%".to_string(), 25.0),
            ]
        );

        first.finish();
        assert_eq!(visible_messages(&state), vec!["Tool download: 25%"]);

        second.finish();
        assert!(state.borrow().is_empty());
    }

    #[test]
    fn ignores_updates_and_repeated_finishes_after_an_operation_finishes() {
        let (state, commit) = create_store();
        let mut first =
            start_progress_bar_operation(commit.clone(), progress("arrows-rotate", "First"));
        let mut second = start_progress_bar_operation(commit, progress("arrows-rotate", "Second"));

        first.finish();
        first.update(ProgressUpdate {
            message: Some("Late update".to_string()),
            percentage: Some(100.0),
            ..Default::default()
        });
        first.finish();
        assert_eq!(visible_messages(&state), vec!["Second"]);

        second.finish();
    }
}
