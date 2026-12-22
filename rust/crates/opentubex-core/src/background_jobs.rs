//! Port of `src/renderer/helpers/background-jobs.js`.
//!
//! Caller boundary: running the job stays with the caller, which
//! passes the operation and input to whichever executor this module
//! selects and awaits its result. The caller also resolves the
//! build-time `process.env.IS_NATIVE` flag to the `is_native` boolean.
//! No JavaScript test covers this file, so the tests follow the
//! branches of the source.

/// Where a background job runs: app sync processing, including
/// collection transfer, stays off the UI thread on native builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundJobRoute {
    /// `executeBackgroundJob` from `background-job-operations.js`,
    /// run in-process on non-native builds.
    InlineOperations,
    /// `runWorkerJob` from `background-job-platform.js`, run in a
    /// worker on native builds.
    WorkerPlatform,
}

/// The module the source dynamically imports for each route, relative
/// to `src/renderer/helpers/`.
pub fn background_job_module(route: BackgroundJobRoute) -> &'static str {
    match route {
        BackgroundJobRoute::InlineOperations => "./background-job-operations.js",
        BackgroundJobRoute::WorkerPlatform => "./background-job-platform.js",
    }
}

/// The executor the source calls for each route.
pub fn background_job_executor(route: BackgroundJobRoute) -> &'static str {
    match route {
        BackgroundJobRoute::InlineOperations => "executeBackgroundJob",
        BackgroundJobRoute::WorkerPlatform => "runWorkerJob",
    }
}

/// The route for a build: native builds use the worker, others run
/// the operation inline.
pub fn background_job_route(is_native: bool) -> BackgroundJobRoute {
    if is_native {
        BackgroundJobRoute::WorkerPlatform
    } else {
        BackgroundJobRoute::InlineOperations
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_builds_run_jobs_in_the_worker() {
        let route = background_job_route(true);
        assert_eq!(route, BackgroundJobRoute::WorkerPlatform);
        assert_eq!(background_job_module(route), "./background-job-platform.js");
        assert_eq!(background_job_executor(route), "runWorkerJob");
    }

    #[test]
    fn other_builds_run_jobs_inline() {
        let route = background_job_route(false);
        assert_eq!(route, BackgroundJobRoute::InlineOperations);
        assert_eq!(
            background_job_module(route),
            "./background-job-operations.js"
        );
        assert_eq!(background_job_executor(route), "executeBackgroundJob");
    }
}
