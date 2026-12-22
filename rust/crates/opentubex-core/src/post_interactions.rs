//! Post interactions, ported from
//! `src/renderer/helpers/postInteractions.js`.
//!
//! Caller boundary: the caller owns the account ratings datastore and
//! its change machinery (`accountRatings.js`), the YouTube account
//! requests, and the reactive poll-results cache. It passes the
//! current rating or vote in and sends what this module decides;
//! `toggleRating` and `ratingAction` from `accountRatings.js` are
//! reproduced here so the module stands alone. Shown counts come from
//! `getShownAccountCount` there and stay the caller's.

/// The account's rating of a post, as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostRating {
    Like,
    Dislike,
}

impl PostRating {
    pub fn as_str(self) -> &'static str {
        match self {
            PostRating::Like => "LIKE",
            PostRating::Dislike => "DISLIKE",
        }
    }
}

/// The datastore kinds these interactions read and write.
pub const POLL_RATING_KIND: &str = "poll";
pub const POST_RATING_KIND: &str = "post";

/// `togglePollVote`'s next vote: voting for another choice moves the
/// vote, and voting for the chosen one takes it back.
pub fn toggle_poll_vote(previous: Option<i64>, choice_index: i64) -> Option<i64> {
    if previous == Some(choice_index) {
        None
    } else {
        Some(choice_index)
    }
}

/// `answerQuiz`'s next answer: like on YouTube, the answer is final,
/// so an answered quiz is left unchanged (`None` here is the
/// JavaScript's `undefined`).
pub fn answer_quiz(previous: Option<i64>, choice_index: i64) -> Option<Option<i64>> {
    match previous {
        None => Some(Some(choice_index)),
        Some(_) => None,
    }
}

/// The `voteInYouTubePoll` call a poll change sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollVoteCall {
    /// Taking a vote back names the choice it had.
    Remove { choice_index: i64 },
    /// Casting or moving a vote names the new choice. A quiz answer
    /// also carries whether it is correct.
    Cast {
        choice_index: i64,
        is_correct: Option<bool>,
    },
}

/// The send callback of `togglePollVote`: `confirmed` is the vote
/// YouTube last confirmed, `next` the one being made.
pub fn poll_vote_call(confirmed: Option<i64>, next: Option<i64>) -> PollVoteCall {
    match next {
        None => PollVoteCall::Remove {
            // The JavaScript casts `confirmed` unchecked; a removal
            // only happens from a confirmed vote.
            choice_index: confirmed.unwrap_or_default(),
        },
        Some(choice_index) => PollVoteCall::Cast {
            choice_index,
            is_correct: None,
        },
    }
}

/// The send callback of `answerQuiz`, which always casts.
pub fn quiz_answer_call(choice_index: i64, is_correct: bool) -> PollVoteCall {
    PollVoteCall::Cast {
        choice_index,
        is_correct: Some(is_correct),
    }
}

/// `togglePollVote`'s `onSent`: poll results load once a vote stands,
/// not when it is taken back.
pub fn load_poll_results_after_vote(next: Option<i64>) -> bool {
    next.is_some()
}

/// Whether `loadPollResults` starts a load: only the local API can
/// load them, and one load serves later votes too, as the results
/// include both states of each choice.
pub fn should_load_poll_results(
    supports_local_api: bool,
    already_loaded: bool,
    already_loading: bool,
) -> bool {
    supports_local_api && !already_loaded && !already_loading
}

/// `toggleRating` from `accountRatings.js`, as `ratePost` uses it:
/// rating again with the same type takes the rating back.
pub fn toggle_post_rating(previous: Option<PostRating>, rating: PostRating) -> Option<PostRating> {
    if previous == Some(rating) {
        None
    } else {
        Some(rating)
    }
}

/// The `rateYouTubePost` action that changes a rating
/// (`ratingAction` in `accountRatings.js`). With neither a next nor a
/// confirmed rating it falls through to `undislike`, as in the source.
pub fn rating_action(next: Option<PostRating>, confirmed: Option<PostRating>) -> &'static str {
    match (next, confirmed) {
        (Some(PostRating::Like), _) => "like",
        (Some(PostRating::Dislike), _) => "dislike",
        (None, Some(PostRating::Like)) => "unlike",
        (None, _) => "undislike",
    }
}

/// Whether a channel ID can browse to the channel's page, the guard
/// in `loadAccountPostRatings`: `UC` followed by 22 word characters
/// or hyphens.
pub fn is_channel_id(channel_id: &str) -> bool {
    let Some(rest) = channel_id.strip_prefix("UC") else {
        return false;
    };
    rest.len() == 22
        && rest
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// The in-flight key of `loadAccountPostRatings`: one read per
/// account and channel at a time.
pub fn post_ratings_loading_key(sync_key: &str, channel_id: &str) -> String {
    format!("{sync_key}\n{channel_id}")
}

/// Whether `loadAccountPostRatings` starts a read: the setting must
/// allow it (a read could start), the ID must be a channel's, and no
/// read for the same account and channel may be in flight.
pub fn should_load_account_post_ratings(
    read_started: bool,
    channel_id: &str,
    already_loading: bool,
) -> bool {
    read_started && is_channel_id(channel_id) && !already_loading
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poll_vote_toggles_and_moves() {
        assert_eq!(toggle_poll_vote(None, 2), Some(2));
        assert_eq!(toggle_poll_vote(Some(1), 2), Some(2));
        assert_eq!(toggle_poll_vote(Some(2), 2), None);
        assert_eq!(toggle_poll_vote(Some(0), 0), None);
    }

    #[test]
    fn quiz_answer_is_final() {
        assert_eq!(answer_quiz(None, 1), Some(Some(1)));
        assert_eq!(answer_quiz(Some(1), 1), None);
        assert_eq!(answer_quiz(Some(0), 3), None);
    }

    #[test]
    fn poll_vote_calls() {
        assert_eq!(
            poll_vote_call(Some(1), None),
            PollVoteCall::Remove { choice_index: 1 }
        );
        assert_eq!(
            poll_vote_call(Some(1), Some(2)),
            PollVoteCall::Cast {
                choice_index: 2,
                is_correct: None
            }
        );
        assert_eq!(
            poll_vote_call(None, Some(0)),
            PollVoteCall::Cast {
                choice_index: 0,
                is_correct: None
            }
        );
        assert_eq!(
            quiz_answer_call(3, true),
            PollVoteCall::Cast {
                choice_index: 3,
                is_correct: Some(true)
            }
        );
        assert!(load_poll_results_after_vote(Some(0)));
        assert!(!load_poll_results_after_vote(None));
    }

    #[test]
    fn poll_results_load_once() {
        assert!(should_load_poll_results(true, false, false));
        assert!(!should_load_poll_results(false, false, false));
        assert!(!should_load_poll_results(true, true, false));
        assert!(!should_load_poll_results(true, false, true));
    }

    #[test]
    fn post_rating_toggles() {
        assert_eq!(
            toggle_post_rating(None, PostRating::Like),
            Some(PostRating::Like)
        );
        assert_eq!(
            toggle_post_rating(Some(PostRating::Dislike), PostRating::Like),
            Some(PostRating::Like)
        );
        assert_eq!(
            toggle_post_rating(Some(PostRating::Like), PostRating::Like),
            None
        );
        assert_eq!(PostRating::Like.as_str(), "LIKE");
        assert_eq!(PostRating::Dislike.as_str(), "DISLIKE");
    }

    #[test]
    fn rating_actions() {
        assert_eq!(rating_action(Some(PostRating::Like), None), "like");
        assert_eq!(
            rating_action(Some(PostRating::Dislike), Some(PostRating::Like)),
            "dislike"
        );
        assert_eq!(rating_action(None, Some(PostRating::Like)), "unlike");
        assert_eq!(rating_action(None, Some(PostRating::Dislike)), "undislike");
        // The source's fallthrough when nothing is confirmed.
        assert_eq!(rating_action(None, None), "undislike");
    }

    #[test]
    fn channel_id_shape() {
        assert!(is_channel_id("UCaaaaaaaaaaaaaaaaaaaaaa"));
        assert!(is_channel_id("UCa-b_c0123456789ABCDEFG"));
        assert!(!is_channel_id("UCaaaaaaaaaaaaaaaaaaaaa"));
        assert!(!is_channel_id("UCaaaaaaaaaaaaaaaaaaaaaaa"));
        assert!(!is_channel_id("Ucaaaaaaaaaaaaaaaaaaaaaa"));
        assert!(!is_channel_id("UCaaaaaaaaaaaaaaaaaaaaa!"));
        assert!(!is_channel_id(""));
        assert!(!is_channel_id("UC"));
    }

    #[test]
    fn post_ratings_load_guard() {
        let channel = "UCaaaaaaaaaaaaaaaaaaaaaa";
        assert!(should_load_account_post_ratings(true, channel, false));
        assert!(!should_load_account_post_ratings(false, channel, false));
        assert!(!should_load_account_post_ratings(
            true,
            "not-a-channel",
            false
        ));
        assert!(!should_load_account_post_ratings(true, channel, true));
        assert_eq!(
            post_ratings_loading_key("account", channel),
            format!("account\n{channel}")
        );
    }
}
