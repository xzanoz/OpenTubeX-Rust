//! Retrying comment requests YouTube refused, ported from
//! `fetchRetryingRefusedComments` and `createLocalCommentsClient` in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: fetching and cancelling response bodies stay with
//! the caller, which reports each response's status, the request URL,
//! and its `content-type` header (`None` when absent), then acts on
//! the decision. YouTube refuses many comment requests from IPs it
//! throttles, such as Tor exits, with HTTP 403, but often answers one
//! of the next few attempts.

/// How many refused attempts follow the first before giving up.
pub const REFUSED_COMMENT_REQUEST_RETRIES: u32 = 4;

/// Only comment-page requests are retried; the check is a plain
/// prefix match, so a longer path under it counts too.
pub const COMMENTS_NEXT_URL_PREFIX: &str = "https://www.youtube.com/youtubei/v1/next";

/// The error thrown once every attempt was refused by the IP check.
pub const COMMENTS_REFUSED_ERROR_NAME: &str = "CommentsRefusedError";
pub const COMMENTS_REFUSED_ERROR_MESSAGE: &str =
    "YouTube refused to load the comments from this IP address (HTTP 403)";

/// What to do with one response in the retry loop. `retry` counts
/// from 0 for the first attempt, as in the source loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusedCommentsDecision {
    /// Hand the response to the caller as it is.
    Return,
    /// Cancel the body and fetch again.
    CancelAndRetry,
    /// Cancel the body and throw the refused error.
    CancelAndThrow,
}

/// Innertube errors are JSON, but the IP refusal is Google's HTML
/// "Sorry" page, so only an HTML 403 on the last attempt is the
/// refusal worth its own error; any other last 403 is returned.
pub fn refused_comments_decision(
    retry: u32,
    status: u16,
    url: &str,
    content_type: Option<&str>,
) -> RefusedCommentsDecision {
    if status != 403 || !url.starts_with(COMMENTS_NEXT_URL_PREFIX) {
        return RefusedCommentsDecision::Return;
    }
    let refused_ip_address = content_type.is_some_and(|value| value.starts_with("text/html"));
    if retry == REFUSED_COMMENT_REQUEST_RETRIES && !refused_ip_address {
        return RefusedCommentsDecision::Return;
    }
    if retry == REFUSED_COMMENT_REQUEST_RETRIES {
        RefusedCommentsDecision::CancelAndThrow
    } else {
        RefusedCommentsDecision::CancelAndRetry
    }
}

/// How a shared comments session is created: a remotely generated
/// session whose fetch retries refusals and normalizes each response
/// for what youtubei.js leaves out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommentsClientOptions {
    pub generate_session_locally: bool,
    pub retry_refused_comments: bool,
    pub normalize_responses: bool,
}

pub fn comments_client_options() -> CommentsClientOptions {
    CommentsClientOptions {
        generate_session_locally: false,
        retry_refused_comments: true,
        normalize_responses: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEXT: &str = "https://www.youtube.com/youtubei/v1/next?prettyPrint=false";

    #[test]
    fn only_403s_on_the_comments_endpoint_are_retried() {
        assert_eq!(
            refused_comments_decision(0, 200, NEXT, Some("text/html")),
            RefusedCommentsDecision::Return
        );
        assert_eq!(
            refused_comments_decision(
                0,
                403,
                "https://www.youtube.com/youtubei/v1/player",
                Some("text/html")
            ),
            RefusedCommentsDecision::Return
        );
        assert_eq!(
            refused_comments_decision(0, 403, NEXT, Some("application/json")),
            RefusedCommentsDecision::CancelAndRetry
        );
        // The prefix match is not a path-segment match.
        assert_eq!(
            refused_comments_decision(0, 403, "https://www.youtube.com/youtubei/v1/nextish", None),
            RefusedCommentsDecision::CancelAndRetry
        );
    }

    #[test]
    fn the_last_html_refusal_throws_and_other_403s_return() {
        let last = REFUSED_COMMENT_REQUEST_RETRIES;
        assert_eq!(
            refused_comments_decision(last, 403, NEXT, Some("text/html; charset=utf-8")),
            RefusedCommentsDecision::CancelAndThrow
        );
        assert_eq!(
            refused_comments_decision(last, 403, NEXT, Some("application/json")),
            RefusedCommentsDecision::Return
        );
        assert_eq!(
            refused_comments_decision(last, 403, NEXT, None),
            RefusedCommentsDecision::Return
        );
        // The content-type match is case-sensitive, as `startsWith` is.
        assert_eq!(
            refused_comments_decision(last, 403, NEXT, Some("Text/HTML")),
            RefusedCommentsDecision::Return
        );
    }

    #[test]
    fn attempts_before_the_last_always_retry() {
        for retry in 0..REFUSED_COMMENT_REQUEST_RETRIES {
            assert_eq!(
                refused_comments_decision(retry, 403, NEXT, Some("text/html")),
                RefusedCommentsDecision::CancelAndRetry
            );
        }
    }

    #[test]
    fn the_comments_client_uses_a_remote_session() {
        let options = comments_client_options();
        assert!(!options.generate_session_locally);
        assert!(options.retry_refused_comments);
        assert!(options.normalize_responses);
    }
}
