//! Port of `src/renderer/helpers/comment-replies.js`.
//! The unit tests mirror `tests/unit/comment-replies.test.mjs`, plus
//! derived cases for the exports that file does not cover.

/// A comment as far as this module reads one: the advertised reply
/// count and the replies loaded so far, nested.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Comment<'a> {
    pub num_replies: usize,
    pub replies: &'a [Comment<'a>],
    pub has_owner_replied: bool,
    pub show_replies: bool,
}

fn count_loaded_replies(comment: &Comment) -> usize {
    comment
        .replies
        .iter()
        .map(|reply| 1 + count_loaded_replies(reply))
        .sum()
}

/// The reply count to show: the advertised count, refreshed once more
/// replies than that have loaded.
pub fn get_comment_reply_count(comment: &Comment) -> usize {
    comment.num_replies.max(count_loaded_replies(comment))
}

/// The accessible label of the reply toggle. `translate` stands in
/// for the original's `(key, values, count)`: it receives the key,
/// the `replyCount` and `channelName` values (`None` when the
/// original leaves them out of the values object), and the count.
pub fn get_comment_reply_accessible_label(
    comment: &Comment,
    translate: impl Fn(&str, Option<usize>, Option<&str>, usize) -> String,
    channel_name: &str,
) -> String {
    let reply_count = get_comment_reply_count(comment);

    if comment.show_replies {
        return translate(
            "Comments.Hide {replyCount} replies",
            Some(reply_count),
            None,
            reply_count,
        );
    }

    if comment.has_owner_replied {
        if reply_count > 1 {
            return translate(
                "Comments.View {replyCount} replies from {channelName} and others",
                Some(reply_count),
                Some(channel_name),
                reply_count,
            );
        }

        return translate(
            "Comments.View 1 reply from {channelName}",
            None,
            Some(channel_name),
            1,
        );
    }

    translate("Comments.Reply Count", Some(reply_count), None, reply_count)
}

/// What a finished or continuing reply load leaves behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplyLoadState {
    pub has_more: bool,
    pub has_missing_replies: bool,
    pub show_replies: bool,
}

pub fn get_reply_load_state(
    loaded_reply_count: usize,
    expected_reply_count: usize,
    has_next_continuation: bool,
) -> ReplyLoadState {
    ReplyLoadState {
        has_more: has_next_continuation,
        has_missing_replies: loaded_reply_count < expected_reply_count && !has_next_continuation,
        show_replies: loaded_reply_count > 0,
    }
}

pub fn should_load_initial_replies(
    has_loaded_batch: bool,
    has_usable_replies: bool,
    has_continuation: bool,
) -> bool {
    !has_loaded_batch || (!has_usable_replies && !has_continuation)
}

pub fn is_empty_reply_continuation(loaded_batch_count: usize, has_next_continuation: bool) -> bool {
    loaded_batch_count == 0 && !has_next_continuation
}

/// Matches the error thrown by youtubei.js `CommentThread.getReplies()`
/// when the reply endpoint structure is missing. `is_error` stands in
/// for `error instanceof Error` and `has_info` for `'info' in error`,
/// so a thrown string with the same message stays rejected.
pub fn is_missing_reply_response_error(is_error: bool, message: &str, has_info: bool) -> bool {
    is_error && message == "Unexpected response" && has_info
}

/// One entry of a comment thread's `sub_threads`, reduced to its type
/// and the continuation tokens its button and endpoint may carry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReplySubThread<'a> {
    pub item_type: &'a str,
    pub button_token: Option<&'a str>,
    pub endpoint_token: Option<&'a str>,
}

/// The reply continuation token of a comment thread's `sub_threads`
/// (`None` mirrors a missing `comment_replies_data` or
/// `sub_threads`), preferring the continuation button's token.
pub fn get_reply_continuation_token<'a>(
    sub_threads: Option<&[ReplySubThread<'a>]>,
) -> Option<&'a str> {
    let continuation = sub_threads?
        .iter()
        .find(|item| item.item_type == "ContinuationItem")?;

    continuation.button_token.or(continuation.endpoint_token)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/comment-replies.test.mjs.
    #[test]
    fn refreshes_a_stale_advertised_count_after_newer_replies_load() {
        let reply = Comment::default();
        let comment = Comment {
            num_replies: 1,
            replies: &[reply, reply, reply],
            ..Default::default()
        };

        assert_eq!(get_comment_reply_count(&comment), 3);
    }

    #[test]
    fn exhausts_a_stale_advertised_reply_without_opening_the_reply_panel() {
        assert_eq!(
            get_reply_load_state(0, 1, false),
            ReplyLoadState {
                has_more: false,
                has_missing_replies: true,
                show_replies: false,
            }
        );
    }

    #[test]
    fn marks_a_completed_reply_load_as_exhausted() {
        assert_eq!(
            get_reply_load_state(1, 1, false),
            ReplyLoadState {
                has_more: false,
                has_missing_replies: false,
                show_replies: true,
            }
        );
    }

    #[test]
    fn keeps_a_loaded_reply_panel_open_while_its_continuation_is_available() {
        assert_eq!(
            get_reply_load_state(3, 4, true),
            ReplyLoadState {
                has_more: true,
                has_missing_replies: false,
                show_replies: true,
            }
        );
    }

    #[test]
    fn exhausts_a_zero_progress_continuation_after_earlier_replies_loaded() {
        assert_eq!(
            get_reply_load_state(3, 4, false),
            ReplyLoadState {
                has_more: false,
                has_missing_replies: true,
                show_replies: true,
            }
        );
    }

    #[test]
    fn reconciles_an_underfilled_final_reply_page() {
        assert_eq!(
            get_reply_load_state(2, 3, false),
            ReplyLoadState {
                has_more: false,
                has_missing_replies: true,
                show_replies: true,
            }
        );
    }

    #[test]
    fn recognizes_a_missing_reply_continuation_response() {
        assert!(is_missing_reply_response_error(
            true,
            "Unexpected response",
            true
        ));
        assert!(!is_missing_reply_response_error(
            true,
            "Unexpected response",
            false
        ));
        assert!(!is_missing_reply_response_error(
            true,
            "Network error",
            true
        ));
        // A thrown string is not an Error.
        assert!(!is_missing_reply_response_error(
            false,
            "Unexpected response",
            false
        ));
    }

    #[test]
    fn gets_a_reply_continuation_token_from_its_endpoint() {
        let sub_threads = [
            ReplySubThread {
                item_type: "CommentThread",
                ..Default::default()
            },
            ReplySubThread {
                item_type: "ContinuationItem",
                endpoint_token: Some("reply-token"),
                ..Default::default()
            },
        ];

        assert_eq!(
            get_reply_continuation_token(Some(&sub_threads)),
            Some("reply-token")
        );
    }

    #[test]
    fn prefers_a_reply_continuation_button_token() {
        let sub_threads = [ReplySubThread {
            item_type: "ContinuationItem",
            button_token: Some("button-token"),
            endpoint_token: Some("endpoint-token"),
        }];

        assert_eq!(
            get_reply_continuation_token(Some(&sub_threads)),
            Some("button-token")
        );
    }

    #[test]
    fn returns_none_when_a_reply_continuation_is_unavailable() {
        assert_eq!(get_reply_continuation_token(None), None);
        assert_eq!(get_reply_continuation_token(Some(&[])), None);
    }

    // Derived from the exports the JavaScript test does not cover.
    #[test]
    fn labels_the_reply_toggle_for_each_state() {
        let label = |comment: &Comment| {
            get_comment_reply_accessible_label(
                comment,
                |key, reply_count, channel_name, count| {
                    format!("{key}|{reply_count:?}|{channel_name:?}|{count}")
                },
                "Channel",
            )
        };
        let comment = |num_replies, has_owner_replied, show_replies| Comment {
            num_replies,
            has_owner_replied,
            show_replies,
            ..Default::default()
        };

        assert_eq!(
            label(&comment(2, true, true)),
            "Comments.Hide {replyCount} replies|Some(2)|None|2"
        );
        assert_eq!(
            label(&comment(2, true, false)),
            "Comments.View {replyCount} replies from {channelName} and others|Some(2)|Some(\"Channel\")|2"
        );
        assert_eq!(
            label(&comment(1, true, false)),
            "Comments.View 1 reply from {channelName}|None|Some(\"Channel\")|1"
        );
        assert_eq!(
            label(&comment(2, false, false)),
            "Comments.Reply Count|Some(2)|None|2"
        );
    }

    #[test]
    fn decides_whether_initial_replies_still_need_loading() {
        assert!(should_load_initial_replies(false, true, true));
        assert!(should_load_initial_replies(true, false, false));
        assert!(!should_load_initial_replies(true, true, false));
        assert!(!should_load_initial_replies(true, false, true));
        assert!(is_empty_reply_continuation(0, false));
        assert!(!is_empty_reply_continuation(0, true));
        assert!(!is_empty_reply_continuation(1, false));
    }
}
