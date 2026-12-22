//! Port of the pure decisions in
//! `src/renderer/components/FtCommunityPoll/FtCommunityPoll.vue`.
//!
//! Caller boundary: rendering, the store, signing-in state, the poll
//! interaction helpers (`getPollVote`, `getShownVoteCount`,
//! `loadPollResults`, `getPollResults`, `answerQuiz`,
//! `togglePollVote`), number formatting, and translating labels stay
//! with the caller; it feeds their readings in and performs the
//! returned choice. There is no JavaScript unit test for this
//! component; the tests below follow the source branches.

/// A post is a quiz only for exactly the `quiz` type.
pub fn is_quiz(post_type: &str) -> bool {
    post_type == "quiz"
}

/// The signed-in YouTube account can vote when the post and its
/// channel are both known.
pub fn can_vote(post_id: &str, author_id: &str, signed_in: bool) -> bool {
    !post_id.is_empty() && !author_id.is_empty() && signed_in
}

/// The account's vote: the stored one only while it can vote,
/// otherwise `null` even if a vote is stored.
pub fn vote(can_vote: bool, stored_vote: Option<usize>) -> Option<usize> {
    if can_vote {
        stored_vote
    } else {
        None
    }
}

/// Choices are buttons while the account can vote and, for a quiz,
/// has not answered yet: votes can move, but answers are final.
pub fn is_choosable(can_vote: bool, is_quiz: bool, vote: Option<usize>) -> bool {
    can_vote && (!is_quiz || vote.is_none())
}

/// The shown vote count: the caller's adjusted count (which adds a
/// vote made here) while the account can vote, else the post's own
/// count, with a missing count read as zero.
pub fn total_votes(can_vote: bool, shown_count: f64, post_count: Option<f64>) -> f64 {
    if can_vote {
        shown_count
    } else {
        post_count.unwrap_or(0.0)
    }
}

/// How the vote count is formatted: compact notation when the post's
/// own count is a rounded number (the caller checks that), the
/// default formatting otherwise. Note the check reads the post's
/// count, not the adjusted shown count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoteCountFormat {
    Compact,
    Default,
}

pub fn vote_count_format(post_count_is_rounded: bool) -> VoteCountFormat {
    if post_count_is_rounded {
        VoteCountFormat::Compact
    } else {
        VoteCountFormat::Default
    }
}

/// Quiz answers show once revealed by hand or by answering.
pub fn show_answers(reveal_answer: bool, vote: Option<usize>) -> bool {
    reveal_answer || vote.is_some()
}

/// A poll vote made before, for example before a restart, loads the
/// result shares as soon as the component mounts. Quizzes never do.
pub fn should_load_results(is_quiz: bool, vote: Option<usize>) -> bool {
    !is_quiz && vote.is_some()
}

/// Loaded results count only for a voted poll whose loaded share
/// count matches the choice count exactly.
pub fn results_usable(
    is_quiz: bool,
    vote: Option<usize>,
    loaded_len: Option<usize>,
    choice_count: usize,
) -> bool {
    !is_quiz && vote.is_some() && loaded_len == Some(choice_count)
}

/// One loaded result's two ratios.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PollResult {
    pub selected_ratio: f64,
    pub unselected_ratio: f64,
}

/// The share shown for a choice: the selected ratio for the voted
/// choice, the unselected one for the rest, and `None` when there is
/// no result at that index.
pub fn share(results: &[PollResult], index: usize, vote: Option<usize>) -> Option<f64> {
    let result = results.get(index)?;
    if Some(index) == vote {
        Some(result.selected_ratio)
    } else {
        Some(result.unselected_ratio)
    }
}

/// What a choice renders as, and its button attributes: a plain div
/// carries neither `type` nor `aria-pressed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChoiceElement {
    pub component: &'static str,
    pub button_type: Option<&'static str>,
    pub aria_pressed: Option<bool>,
}

pub fn choice_element(is_choosable: bool, vote: Option<usize>, index: usize) -> ChoiceElement {
    if is_choosable {
        ChoiceElement {
            component: "button",
            button_type: Some("button"),
            aria_pressed: Some(vote == Some(index)),
        }
    } else {
        ChoiceElement {
            component: "div",
            button_type: None,
            aria_pressed: None,
        }
    }
}

/// A choice's state classes, in the template's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChoiceState {
    pub is_choosable: bool,
    pub is_quiz: bool,
    pub show_answers: bool,
    pub is_correct: bool,
    pub vote: Option<usize>,
    pub index: usize,
    pub has_share: bool,
}

pub fn choice_classes(state: ChoiceState) -> Vec<&'static str> {
    let mut classes = Vec::new();
    if state.is_choosable {
        classes.push("votableOption");
    }
    if state.is_quiz && state.show_answers && state.is_correct {
        classes.push("correct-option");
    }
    if state.is_quiz && state.vote == Some(state.index) && !state.is_correct {
        classes.push("wrong-option");
    }
    if state.has_share {
        classes.push("resultOption");
    }
    if !state.is_quiz && state.vote == Some(state.index) {
        classes.push("votedOption");
    }
    classes
}

/// The filled circle marks the voted choice, and a quiz's correct
/// choice once answers show.
pub fn shows_filled_circle(
    vote: Option<usize>,
    index: usize,
    is_quiz: bool,
    show_answers: bool,
    is_correct: bool,
) -> bool {
    vote == Some(index) || (is_quiz && show_answers && is_correct)
}

/// A choice image's inline size: scaled to a 125px block size by its
/// aspect ratio, where a zero or `NaN` ratio (the original's
/// `width / height || 1`) falls back to square.
pub fn poll_image_inline_size(width: f64, height: f64) -> f64 {
    let ratio = width / height;
    let ratio = if ratio == 0.0 || ratio.is_nan() {
        1.0
    } else {
        ratio
    };
    125.0 * ratio
}

/// The answered quiz choice's index, when the vote points inside the
/// choices.
pub fn answered_choice(is_quiz: bool, vote: Option<usize>, choice_count: usize) -> Option<usize> {
    if is_quiz {
        vote.filter(|index| *index < choice_count)
    } else {
        None
    }
}

/// One choice's correctness and explanation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChoiceExplanation<'a> {
    pub is_correct: bool,
    pub explanation: Option<&'a str>,
}

/// The explanation shown: the answered choice's, or the correct
/// answer's when revealed without answering. An answered choice
/// without an explanation does not fall through to the correct one;
/// the original's `??` only skips a missing answered choice.
pub fn explanation<'a>(
    choices: &[ChoiceExplanation<'a>],
    answered: Option<usize>,
) -> Option<&'a str> {
    match answered.and_then(|index| choices.get(index)) {
        Some(choice) => choice.explanation,
        None => choices
            .iter()
            .find(|choice| choice.is_correct)
            .and_then(|choice| choice.explanation),
    }
}

/// The quiz result line shows for a quiz with answers shown and an
/// answered choice or an explanation to announce.
pub fn shows_quiz_result(
    is_quiz: bool,
    show_answers: bool,
    has_answered_choice: bool,
    has_explanation: bool,
) -> bool {
    is_quiz && show_answers && (has_answered_choice || has_explanation)
}

/// The result line's icon and label key for the answered choice.
pub fn quiz_result_mark(is_correct: bool) -> (&'static str, &'static str) {
    if is_correct {
        ("check", "Channel.Posts.Correct")
    } else {
        ("xmark", "Channel.Posts.Incorrect")
    }
}

/// The reveal-answers row shows for an unanswered quiz; its icon and
/// label key follow whether answers are currently revealed.
pub fn reveal_row(
    is_quiz: bool,
    vote: Option<usize>,
    reveal_answer: bool,
) -> Option<(&'static str, &'static str)> {
    if !is_quiz || vote.is_some() {
        return None;
    }
    if reveal_answer {
        Some(("eye-slash", "Channel.Posts.Hide Answers"))
    } else {
        Some(("eye", "Channel.Posts.Reveal Answers"))
    }
}

/// What choosing a choice does, when it can be chosen at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollChoiceAction {
    AnswerQuiz { index: usize, is_correct: bool },
    ToggleVote { index: usize },
}

pub fn choose(
    is_choosable: bool,
    is_quiz: bool,
    index: usize,
    choice_is_correct: Option<bool>,
) -> Option<PollChoiceAction> {
    if !is_choosable {
        return None;
    }
    if is_quiz {
        Some(PollChoiceAction::AnswerQuiz {
            index,
            // The original coerces with `!!`.
            is_correct: choice_is_correct == Some(true),
        })
    } else {
        Some(PollChoiceAction::ToggleVote { index })
    }
}

/// One candidate image for a choice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PollImage<'a> {
    pub width: f64,
    pub height: f64,
    pub url: &'a str,
}

/// The smallest image by height, since it is resized to 125px
/// anyway; ties keep the earlier image (the comparison is strict),
/// and no candidates means no image.
pub fn smallest_poll_image<'a>(images: &[PollImage<'a>]) -> Option<PollImage<'a>> {
    images.iter().copied().reduce(|previous, image| {
        if image.height < previous.height {
            image
        } else {
            previous
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voting_needs_ids_and_a_signed_in_account() {
        assert!(is_quiz("quiz"));
        assert!(!is_quiz("poll"));
        assert!(can_vote("post", "channel", true));
        assert!(!can_vote("", "channel", true));
        assert!(!can_vote("post", "", true));
        assert!(!can_vote("post", "channel", false));
        assert_eq!(vote(true, Some(2)), Some(2));
        assert_eq!(vote(false, Some(2)), None);
        assert_eq!(vote(true, None), None);
    }

    #[test]
    fn quiz_answers_are_final_but_poll_votes_move() {
        assert!(is_choosable(true, false, Some(1)));
        assert!(is_choosable(true, true, None));
        assert!(!is_choosable(true, true, Some(1)));
        assert!(!is_choosable(false, false, None));
    }

    #[test]
    fn counts_and_formatting_follow_the_post_and_the_vote() {
        assert_eq!(total_votes(true, 101.0, Some(100.0)), 101.0);
        assert_eq!(total_votes(false, 101.0, Some(100.0)), 100.0);
        assert_eq!(total_votes(false, 101.0, None), 0.0);
        assert_eq!(vote_count_format(true), VoteCountFormat::Compact);
        assert_eq!(vote_count_format(false), VoteCountFormat::Default);
    }

    #[test]
    fn answers_and_results_visibility() {
        assert!(show_answers(true, None));
        assert!(show_answers(false, Some(0)));
        assert!(!show_answers(false, None));
        assert!(should_load_results(false, Some(0)));
        assert!(!should_load_results(true, Some(0)));
        assert!(!should_load_results(false, None));
        assert!(results_usable(false, Some(0), Some(3), 3));
        assert!(!results_usable(false, Some(0), Some(2), 3));
        assert!(!results_usable(false, Some(0), None, 3));
        assert!(!results_usable(true, Some(0), Some(3), 3));
        assert!(!results_usable(false, None, Some(3), 3));
    }

    #[test]
    fn shares_pick_the_selected_ratio_for_the_vote() {
        let results = [
            PollResult {
                selected_ratio: 0.6,
                unselected_ratio: 0.5,
            },
            PollResult {
                selected_ratio: 0.4,
                unselected_ratio: 0.5,
            },
        ];
        assert_eq!(share(&results, 0, Some(0)), Some(0.6));
        assert_eq!(share(&results, 1, Some(0)), Some(0.5));
        assert_eq!(share(&results, 2, Some(0)), None);
        assert_eq!(share(&[], 0, None), None);
    }

    #[test]
    fn choice_element_and_classes_follow_state() {
        assert_eq!(
            choice_element(true, Some(1), 1),
            ChoiceElement {
                component: "button",
                button_type: Some("button"),
                aria_pressed: Some(true),
            }
        );
        assert_eq!(choice_element(true, None, 0).aria_pressed, Some(false));
        assert_eq!(
            choice_element(false, Some(0), 0),
            ChoiceElement {
                component: "div",
                button_type: None,
                aria_pressed: None,
            }
        );

        let quiz_correct = ChoiceState {
            is_choosable: false,
            is_quiz: true,
            show_answers: true,
            is_correct: true,
            vote: Some(0),
            index: 1,
            has_share: false,
        };
        assert_eq!(choice_classes(quiz_correct), ["correct-option"]);
        let quiz_wrong = ChoiceState {
            is_correct: false,
            index: 0,
            ..quiz_correct
        };
        assert_eq!(choice_classes(quiz_wrong), ["wrong-option"]);
        let poll_voted = ChoiceState {
            is_choosable: true,
            is_quiz: false,
            show_answers: false,
            is_correct: false,
            vote: Some(2),
            index: 2,
            has_share: true,
        };
        assert_eq!(
            choice_classes(poll_voted),
            ["votableOption", "resultOption", "votedOption"]
        );
    }

    #[test]
    fn filled_circle_and_image_size() {
        assert!(shows_filled_circle(Some(1), 1, false, false, false));
        assert!(shows_filled_circle(None, 1, true, true, true));
        assert!(!shows_filled_circle(None, 1, true, false, true));
        assert!(!shows_filled_circle(Some(0), 1, false, false, false));
        assert_eq!(poll_image_inline_size(250.0, 125.0), 250.0);
        assert_eq!(poll_image_inline_size(0.0, 125.0), 125.0);
        assert_eq!(poll_image_inline_size(100.0, 0.0), f64::INFINITY);
        assert_eq!(poll_image_inline_size(0.0, 0.0), 125.0);
    }

    #[test]
    fn answered_choice_and_explanation() {
        assert_eq!(answered_choice(true, Some(1), 3), Some(1));
        assert_eq!(answered_choice(true, Some(3), 3), None);
        assert_eq!(answered_choice(false, Some(1), 3), None);
        assert_eq!(answered_choice(true, None, 3), None);

        let choices = [
            ChoiceExplanation {
                is_correct: false,
                explanation: Some("Not this one."),
            },
            ChoiceExplanation {
                is_correct: true,
                explanation: Some("Because."),
            },
        ];
        assert_eq!(explanation(&choices, Some(0)), Some("Not this one."));
        assert_eq!(explanation(&choices, None), Some("Because."));
        // An answered choice without an explanation hides the
        // correct choice's explanation too.
        let choices = [
            ChoiceExplanation {
                is_correct: false,
                explanation: None,
            },
            ChoiceExplanation {
                is_correct: true,
                explanation: Some("Because."),
            },
        ];
        assert_eq!(explanation(&choices, Some(0)), None);
        assert_eq!(explanation(&[], None), None);
    }

    #[test]
    fn quiz_result_and_reveal_row() {
        assert!(shows_quiz_result(true, true, true, false));
        assert!(shows_quiz_result(true, true, false, true));
        assert!(!shows_quiz_result(true, true, false, false));
        assert!(!shows_quiz_result(true, false, true, true));
        assert!(!shows_quiz_result(false, true, true, true));
        assert_eq!(quiz_result_mark(true), ("check", "Channel.Posts.Correct"));
        assert_eq!(
            quiz_result_mark(false),
            ("xmark", "Channel.Posts.Incorrect")
        );
        assert_eq!(
            reveal_row(true, None, false),
            Some(("eye", "Channel.Posts.Reveal Answers"))
        );
        assert_eq!(
            reveal_row(true, None, true),
            Some(("eye-slash", "Channel.Posts.Hide Answers"))
        );
        assert_eq!(reveal_row(true, Some(0), false), None);
        assert_eq!(reveal_row(false, None, false), None);
    }

    #[test]
    fn choosing_answers_quizzes_and_toggles_polls() {
        assert_eq!(
            choose(true, true, 2, Some(true)),
            Some(PollChoiceAction::AnswerQuiz {
                index: 2,
                is_correct: true
            })
        );
        assert_eq!(
            choose(true, true, 2, None),
            Some(PollChoiceAction::AnswerQuiz {
                index: 2,
                is_correct: false
            })
        );
        assert_eq!(
            choose(true, false, 1, None),
            Some(PollChoiceAction::ToggleVote { index: 1 })
        );
        assert_eq!(choose(false, false, 1, None), None);
    }

    #[test]
    fn smallest_image_wins_and_ties_keep_the_first() {
        let images = [
            PollImage {
                width: 400.0,
                height: 200.0,
                url: "large",
            },
            PollImage {
                width: 200.0,
                height: 100.0,
                url: "small-a",
            },
            PollImage {
                width: 300.0,
                height: 100.0,
                url: "small-b",
            },
        ];
        assert_eq!(
            smallest_poll_image(&images).map(|image| image.url),
            Some("small-a")
        );
        assert_eq!(smallest_poll_image(&[]), None);
    }
}
