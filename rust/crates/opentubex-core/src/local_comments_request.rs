//! Loading a comments page, ported from `getLocalComments` in
//! `src/renderer/helpers/api/local.js`. The empty-page check is
//! already ported in `local_comments_state` and the refused-request
//! retry in `local_refused_comments_retry`.
//!
//! Caller boundary: creating the shared comments client, fetching
//! the page, and tagging the result with the request language stay
//! with the caller, which reports whether the captured response was
//! an empty page. There is no JavaScript unit test for this helper,
//! so the tests follow the source branches.

/// The sort a comments page can be asked for; unspecified leaves
/// YouTube's own default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CommentSort {
    #[default]
    Unspecified,
    TopComments,
    NewestFirst,
}

impl CommentSort {
    /// The value handed to youtubei.js, `None` for unspecified.
    pub fn as_str(self) -> Option<&'static str> {
        match self {
            CommentSort::Unspecified => None,
            CommentSort::TopComments => Some("TOP_COMMENTS"),
            CommentSort::NewestFirst => Some("NEWEST_FIRST"),
        }
    }
}

/// One comments-page load. The video and linked-comment IDs pass
/// through untouched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommentsRequestPlan<'a> {
    pub video_id: &'a str,
    pub sort: CommentSort,
    pub comment_id: Option<&'a str>,
    /// The result is tagged with the session's language, not the
    /// app's, as `setRequestLanguage` is given `session.lang`.
    pub language_from_session: bool,
}

pub fn comments_request_plan<'a>(
    video_id: &'a str,
    sort: CommentSort,
    comment_id: Option<&'a str>,
) -> CommentsRequestPlan<'a> {
    CommentsRequestPlan {
        video_id,
        sort,
        comment_id,
        language_from_session: true,
    }
}

/// Which responses count when a load fails. The client captures
/// every JSON response it sees, but only the comments page counts,
/// not the session's own responses: the capture is reset after the
/// client is created and before the page is requested.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResponseCapture {
    captured: bool,
    page_requested: bool,
}

impl ResponseCapture {
    pub fn new() -> Self {
        Self::default()
    }

    /// A response arrived through the client's fetch.
    pub fn on_response(&mut self) {
        self.captured = true;
    }

    /// The reset between creating the client and requesting the
    /// page: anything the session itself fetched is forgotten.
    pub fn begin_page_request(&mut self) {
        self.captured = false;
        self.page_requested = true;
    }

    /// Whether a page response is on hand to judge a failure by.
    pub fn has_page_response(self) -> bool {
        self.page_requested && self.captured
    }
}

/// What a failed load throws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentsErrorOutcome {
    /// The captured page had no sections, which youtubei.js cannot
    /// parse: the empty-page error replaces the parse failure.
    EmptyCommentsPage,
    /// Anything else rethrows the original error untouched.
    RethrowOriginal,
}

/// The failure mapping: only a captured empty page swaps the error.
/// Without a captured page response there is nothing to judge, so
/// the original error stands whatever the caller reports.
pub fn comments_error_outcome(
    capture: ResponseCapture,
    captured_page_is_empty: bool,
) -> CommentsErrorOutcome {
    if capture.has_page_response() && captured_page_is_empty {
        CommentsErrorOutcome::EmptyCommentsPage
    } else {
        CommentsErrorOutcome::RethrowOriginal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_values_match_youtubei() {
        assert_eq!(CommentSort::Unspecified.as_str(), None);
        assert_eq!(CommentSort::TopComments.as_str(), Some("TOP_COMMENTS"));
        assert_eq!(CommentSort::NewestFirst.as_str(), Some("NEWEST_FIRST"));
        assert_eq!(CommentSort::default(), CommentSort::Unspecified);
    }

    #[test]
    fn the_plan_passes_ids_through() {
        let plan = comments_request_plan("abc", CommentSort::NewestFirst, Some("Ugxyz"));
        assert_eq!(plan.video_id, "abc");
        assert_eq!(plan.comment_id, Some("Ugxyz"));
        assert!(plan.language_from_session);
        assert_eq!(
            comments_request_plan("", CommentSort::Unspecified, None).comment_id,
            None
        );
    }

    #[test]
    fn session_responses_are_forgotten_before_the_page() {
        let mut capture = ResponseCapture::new();
        capture.on_response();
        assert!(!capture.has_page_response());
        capture.begin_page_request();
        assert!(!capture.has_page_response());
        capture.on_response();
        assert!(capture.has_page_response());
    }

    #[test]
    fn only_a_captured_empty_page_swaps_the_error() {
        let mut capture = ResponseCapture::new();
        capture.begin_page_request();
        capture.on_response();
        assert_eq!(
            comments_error_outcome(capture, true),
            CommentsErrorOutcome::EmptyCommentsPage
        );
        assert_eq!(
            comments_error_outcome(capture, false),
            CommentsErrorOutcome::RethrowOriginal
        );
        assert_eq!(
            comments_error_outcome(ResponseCapture::new(), true),
            CommentsErrorOutcome::RethrowOriginal
        );
    }
}
