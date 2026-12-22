//! Port of `src/tvos/platform/background-job-platform.js`, the tvOS
//! replacement for `src/renderer/helpers/background-job-platform.js`
//! (the renderer half is `background_job_platform.rs`).
//!
//! Caller boundary: the job operations themselves
//! (`background-job-operations.js`) and the tvOS thread they run on stay
//! with the caller. The decision here is only where a job runs: the tvOS
//! core runs apart from the app's interface and JavaScriptCore has no
//! workers, so jobs run inline instead of in a worker. No JS unit test
//! covers the tvOS variant; the tests follow the source.

/// Renderer module this platform file replaces.
pub const REPLACES: &str = "src/renderer/helpers/background-job-platform.js";

/// Where a background job executes on this platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Execution {
    /// Directly on the tvOS core's own thread; there is no worker.
    Inline,
}

/// Execution mode for every job on tvOS, whatever the operation.
pub fn execution() -> Execution {
    Execution::Inline
}

/// `runWorkerJob`: hand the operation and input straight to the caller's
/// `executeBackgroundJob` and return its result untouched. Nothing is
/// queued, cloned for transfer, or moved to another thread.
pub fn run_worker_job<I, O>(operation: &str, input: I, execute: impl FnOnce(&str, I) -> O) -> O {
    execute(operation, input)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_run_inline() {
        assert_eq!(execution(), Execution::Inline);
        assert_eq!(REPLACES, "src/renderer/helpers/background-job-platform.js");
    }

    #[test]
    fn job_delegates_operation_and_input_untouched() {
        let seen = run_worker_job("compress", vec![1, 2, 3], |operation, input| {
            (operation.to_string(), input)
        });
        assert_eq!(seen, ("compress".to_string(), vec![1, 2, 3]));
    }
}
