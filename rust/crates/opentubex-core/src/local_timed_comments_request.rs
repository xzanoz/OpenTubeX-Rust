//! Loading timed comments, ported from `getLocalTimedComments` in
//! `src/renderer/helpers/api/local.js`. The continuation and the
//! payload extraction are already ported in
//! `local_comment_response`, and the refused-request retry in
//! `local_refused_comments_retry`.
//!
//! Caller boundary: creating the session, executing `/next`,
//! building each comment view, and parsing it stay with the caller,
//! which feeds the payloads in video order and supplies the count
//! parser (`parseLocalSubscriberCount`). There is no JavaScript unit
//! test for this helper, so the tests follow the source branches.

/// The endpoint timed comments are requested from.
pub const TIMED_COMMENTS_ENDPOINT: &str = "/next";
/// The client whose Timed sort shows comments at moments of the
/// video; they come on one page, without reply tokens.
pub const TIMED_COMMENTS_CLIENT: &str = "ANDROID";

/// How the timed-comments request is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimedCommentsRequestPlan {
    pub endpoint: &'static str,
    pub client: &'static str,
    /// The raw response is read unparsed, as `parse: false` asks.
    pub parse_response: bool,
    /// The session is generated remotely, not locally.
    pub generate_session_locally: bool,
    /// Refused comment requests are retried, as for the comments
    /// page.
    pub retry_refused_comments: bool,
}

pub fn timed_comments_request_plan() -> TimedCommentsRequestPlan {
    TimedCommentsRequestPlan {
        endpoint: TIMED_COMMENTS_ENDPOINT,
        client: TIMED_COMMENTS_CLIENT,
        parse_response: false,
        generate_session_locally: false,
        retry_refused_comments: true,
    }
}

/// One timed payload, reduced to what the assembly reads. The parsed
/// comment itself stays with the caller, identified by its index.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedCommentPayload<'a> {
    /// The moment of the video the comment is timed at, in seconds.
    pub seconds: f64,
    /// The view's reply count as text, as `String(view.reply_count)`
    /// renders it; `None` is a missing count, which the source
    /// reads as `'0'`.
    pub reply_count_text: Option<&'a str>,
}

/// The fields the assembly adds to a parsed comment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedCommentFields {
    pub num_replies: Option<u64>,
    pub timed_seconds: f64,
}

/// The reply-count text the parser sees: a missing count is `'0'`,
/// a present one passes through untouched, empty included.
pub fn reply_count_text<'a>(payload: &TimedCommentPayload<'a>) -> &'a str {
    payload.reply_count_text.unwrap_or("0")
}

/// Assemble the timed comments in payload order, which is video
/// order: nothing is sorted or dropped, and each comment keeps its
/// own moment and reply count.
pub fn assemble_timed_comments(
    payloads: &[TimedCommentPayload<'_>],
    parse_count: impl Fn(&str) -> Option<u64>,
) -> Vec<TimedCommentFields> {
    payloads
        .iter()
        .map(|payload| TimedCommentFields {
            num_replies: parse_count(reply_count_text(payload)),
            timed_seconds: payload.seconds,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_count(text: &str) -> Option<u64> {
        text.parse().ok()
    }

    #[test]
    fn the_request_is_the_android_next_page_unparsed() {
        let plan = timed_comments_request_plan();
        assert_eq!(plan.endpoint, "/next");
        assert_eq!(plan.client, "ANDROID");
        assert!(!plan.parse_response);
        assert!(!plan.generate_session_locally);
        assert!(plan.retry_refused_comments);
    }

    #[test]
    fn a_missing_reply_count_reads_as_zero() {
        let payload = TimedCommentPayload {
            seconds: 12.5,
            reply_count_text: None,
        };
        assert_eq!(reply_count_text(&payload), "0");
        let present = TimedCommentPayload {
            seconds: 12.5,
            reply_count_text: Some(""),
        };
        assert_eq!(reply_count_text(&present), "");
    }

    #[test]
    fn assembly_keeps_order_moments_and_counts() {
        let payloads = [
            TimedCommentPayload {
                seconds: 90.0,
                reply_count_text: Some("3"),
            },
            TimedCommentPayload {
                seconds: 5.25,
                reply_count_text: None,
            },
            TimedCommentPayload {
                seconds: 5.25,
                reply_count_text: Some("many"),
            },
        ];
        let assembled = assemble_timed_comments(&payloads, parse_count);
        assert_eq!(
            assembled,
            vec![
                TimedCommentFields {
                    num_replies: Some(3),
                    timed_seconds: 90.0,
                },
                TimedCommentFields {
                    num_replies: Some(0),
                    timed_seconds: 5.25,
                },
                TimedCommentFields {
                    num_replies: None,
                    timed_seconds: 5.25,
                },
            ]
        );
    }

    #[test]
    fn no_payloads_assemble_to_nothing() {
        assert!(assemble_timed_comments(&[], parse_count).is_empty());
    }
}
