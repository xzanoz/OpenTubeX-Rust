//! Where a video load's `/next` data comes from, ported from the
//! `Promise.all` and `getWatchNextPromise` inside
//! `loadLocalVideoInfo` in `src/renderer/helpers/api/local.js`.
//! Retrying a refused `/next` through the watch page is ported in
//! `local_watch_next_loading`; which source a load starts with,
//! and when a refused ID is checked against posts, was not.
//!
//! Caller boundary: the requests, the timers, and merging the late
//! data stay with the caller, which reports the facts these
//! decisions read. No JavaScript unit test covers this directly,
//! so the tests follow the source branches.

/// The `/next` half of the load, started beside the player
/// response. `/next` needs neither the playback token nor the
/// player script, so without the watch page playback starts
/// before it arrives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextResponseSource {
    /// The direct `/player` request already carries its own late
    /// `/next` request; the load itself waits for none.
    NoneDirect,
    /// The watch page embedded the `/next` response.
    WatchPageHtml,
    /// Ask `/next` now, beside the player response load.
    RequestNext,
}

pub fn next_response_source(direct: bool, has_html_next_response: bool) -> NextResponseSource {
    if direct {
        NextResponseSource::NoneDirect
    } else if has_html_next_response {
        NextResponseSource::WatchPageHtml
    } else {
        NextResponseSource::RequestNext
    }
}

/// What a failed `/next` request does to the load. A load that
/// may return before its metadata keeps playing and retries once
/// playback starts; any other load fails with the refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextFailurePlan {
    /// Rethrow: the load fails.
    FailLoad,
    /// Play without it and add the `/next` data if YouTube
    /// answers the retry after playback starts.
    DeferLateRetry,
}

pub fn next_failure_plan(late_watch_next: bool) -> NextFailurePlan {
    if late_watch_next {
        NextFailurePlan::DeferLateRetry
    } else {
        NextFailurePlan::FailLoad
    }
}

/// Which late `/next` request the result's `watchNextPromise`
/// merges when it lands (`direct?.nextRequest ?? lateNextRequest`).
/// A direct load without its own request still falls back to the
/// deferred retry, and with neither there is no promise at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LateNextSource {
    DirectRequest,
    DeferredRetry,
    None,
}

pub fn late_next_source(direct_has_next_request: bool, has_deferred_retry: bool) -> LateNextSource {
    if direct_has_next_request {
        LateNextSource::DirectRequest
    } else if has_deferred_retry {
        LateNextSource::DeferredRetry
    } else {
        LateNextSource::None
    }
}

/// Whether a refused video ID is checked against community posts.
/// Only the watch page redirects posts, so without it a post's ID
/// passes for a video's until `/player` refuses it; a load that
/// came through the watch page never checks.
pub fn checks_post_id(from_watch_page: bool) -> bool {
    !from_watch_page
}

/// When the check runs: on any failure of the combined load (the
/// refusal stays the error for anything but a post), and after a
/// load whose playability is not `OK`. A playable video is never
/// checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostCheckTrigger {
    LoadFailed,
    PlayabilityNotOk,
    Playable,
}

pub fn post_check_runs(trigger: PostCheckTrigger, from_watch_page: bool) -> bool {
    trigger != PostCheckTrigger::Playable && checks_post_id(from_watch_page)
}

/// Whether the load is rejected as a post: the check ran and the
/// ID resolved to one.
pub fn rejects_as_post(
    trigger: PostCheckTrigger,
    from_watch_page: bool,
    post_id_found: bool,
) -> bool {
    post_check_runs(trigger, from_watch_page) && post_id_found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_source_follows_the_load_path() {
        assert_eq!(
            next_response_source(true, true),
            NextResponseSource::NoneDirect
        );
        assert_eq!(
            next_response_source(true, false),
            NextResponseSource::NoneDirect
        );
        assert_eq!(
            next_response_source(false, true),
            NextResponseSource::WatchPageHtml
        );
        assert_eq!(
            next_response_source(false, false),
            NextResponseSource::RequestNext
        );
    }

    #[test]
    fn only_a_late_load_survives_a_refused_next() {
        assert_eq!(next_failure_plan(true), NextFailurePlan::DeferLateRetry);
        assert_eq!(next_failure_plan(false), NextFailurePlan::FailLoad);
    }

    #[test]
    fn the_direct_late_request_wins_over_the_deferred_retry() {
        assert_eq!(late_next_source(true, true), LateNextSource::DirectRequest);
        assert_eq!(late_next_source(true, false), LateNextSource::DirectRequest);
        assert_eq!(late_next_source(false, true), LateNextSource::DeferredRetry);
        assert_eq!(late_next_source(false, false), LateNextSource::None);
    }

    #[test]
    fn only_a_load_without_the_watch_page_checks_posts() {
        assert!(checks_post_id(false));
        assert!(!checks_post_id(true));
        assert!(post_check_runs(PostCheckTrigger::LoadFailed, false));
        assert!(post_check_runs(PostCheckTrigger::PlayabilityNotOk, false));
        assert!(!post_check_runs(PostCheckTrigger::Playable, false));
        assert!(!post_check_runs(PostCheckTrigger::LoadFailed, true));
        assert!(!post_check_runs(PostCheckTrigger::PlayabilityNotOk, true));
    }

    #[test]
    fn rejection_needs_the_check_and_a_post() {
        assert!(rejects_as_post(PostCheckTrigger::LoadFailed, false, true));
        assert!(rejects_as_post(
            PostCheckTrigger::PlayabilityNotOk,
            false,
            true
        ));
        assert!(!rejects_as_post(PostCheckTrigger::LoadFailed, false, false));
        assert!(!rejects_as_post(PostCheckTrigger::Playable, false, true));
        assert!(!rejects_as_post(PostCheckTrigger::LoadFailed, true, true));
    }
}
