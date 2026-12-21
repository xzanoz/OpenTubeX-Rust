//! Background job routing, ported from
//! `src/renderer/helpers/background-job-platform.js`.
//! The unit tests below mirror `tests/unit/background-job-platform.test.mjs`.
//!
//! There is no Worker here: each lane starts its worker lazily on its
//! first job, and the caller runs the job on the lane this module picks.

/// The worker script every lane runs.
pub const WORKER_URL: &str = "./background-job-worker.js";
/// The worker name every lane uses.
pub const WORKER_NAME: &str = "sync-processing";

/// A worker lane. Starting playback can wait for a cold player script, so
/// it runs in its own worker instead of queueing behind library-sized
/// sync and import jobs. Subscription refreshes parse channel feeds
/// continuously; keep them off the sync and playback workers so neither
/// queues behind a large refresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerLane {
    General,
    Playback,
    Feed,
}

pub fn lane_for_operation(operation: &str) -> WorkerLane {
    match operation {
        "extractPlayer" => WorkerLane::Playback,
        "processSubscriptionFeed" => WorkerLane::Feed,
        _ => WorkerLane::General,
    }
}

/// The three lanes, each with the operations sent to its worker.
#[derive(Debug, Default)]
pub struct BackgroundJobPlatform {
    general: Vec<String>,
    playback: Vec<String>,
    feed: Vec<String>,
}

impl BackgroundJobPlatform {
    pub fn new() -> Self {
        Self::default()
    }

    /// Route a job to its lane, starting that lane's worker on first use.
    /// Returns the lane the caller should run the job on.
    pub fn run_worker_job(&mut self, operation: &str) -> WorkerLane {
        let lane = lane_for_operation(operation);
        self.operations_mut(lane).push(operation.to_owned());
        lane
    }

    /// Workers started so far, in the order their lanes first ran a job
    /// is not kept; lanes that never ran have no worker.
    pub fn worker_count(&self) -> usize {
        [&self.general, &self.playback, &self.feed]
            .iter()
            .filter(|operations| !operations.is_empty())
            .count()
    }

    pub fn operations(&self, lane: WorkerLane) -> &[String] {
        match lane {
            WorkerLane::General => &self.general,
            WorkerLane::Playback => &self.playback,
            WorkerLane::Feed => &self.feed,
        }
    }

    fn operations_mut(&mut self, lane: WorkerLane) -> &mut Vec<String> {
        match lane {
            WorkerLane::General => &mut self.general,
            WorkerLane::Playback => &mut self.playback,
            WorkerLane::Feed => &mut self.feed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extraction_and_feed_processing_do_not_queue_behind_general_jobs() {
        let mut platform = BackgroundJobPlatform::new();
        platform.run_worker_job("mergeHistory");
        platform.run_worker_job("stringify");
        platform.run_worker_job("extractPlayer");
        platform.run_worker_job("processSubscriptionFeed");

        assert_eq!(platform.worker_count(), 3);
        assert!(WORKER_URL.ends_with("/background-job-worker.js"));
        let mut lanes: Vec<Vec<&str>> =
            [WorkerLane::General, WorkerLane::Playback, WorkerLane::Feed]
                .iter()
                .map(|lane| {
                    let mut operations: Vec<&str> = platform
                        .operations(*lane)
                        .iter()
                        .map(String::as_str)
                        .collect();
                    operations.sort_unstable();
                    operations
                })
                .collect();
        lanes.sort();
        assert_eq!(
            lanes,
            [
                vec!["extractPlayer"],
                vec!["mergeHistory", "stringify"],
                vec!["processSubscriptionFeed"],
            ]
        );
    }
}
