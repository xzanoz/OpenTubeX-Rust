//! Port of the pure logic in
//! `src/renderer/components/CommentSection/CommentAccountActions.vue`:
//! which rating button is pressed, whether the comment is the signed-in
//! account's own, the reply/edit toggles, and the delete confirmation
//! flow.
//!
//! Caller boundary: Vue, i18n, the store, toasts, `formatViewCount`, and
//! the account helpers (`getCommentRating`, `getShownCommentLikeCount`,
//! `rateComment`, `performYouTubeCommentAction`, `getYouTubeChannelKey`)
//! stay with the caller. It passes their results in and performs the
//! actions this module returns. No JavaScript unit test covers this
//! component directly, so the tests below follow the branches of the
//! source.

/// The viewer's rating of a comment: `getCommentRating(id) ?? 'INDIFFERENT'`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CommentRating {
    Like,
    Dislike,
    #[default]
    Indifferent,
}

impl CommentRating {
    /// Parses the stored rating string. `None` is the JavaScript
    /// `null`/`undefined` the `??` replaces; any other unknown string is
    /// kept by the source but presses neither button, which is
    /// `Indifferent` here.
    pub fn from_stored(stored: Option<&str>) -> Self {
        match stored {
            Some("LIKE") => CommentRating::Like,
            Some("DISLIKE") => CommentRating::Dislike,
            _ => CommentRating::Indifferent,
        }
    }

    /// The string `rate(type)` passes to `rateComment`.
    pub fn as_str(self) -> &'static str {
        match self {
            CommentRating::Like => "LIKE",
            CommentRating::Dislike => "DISLIKE",
            CommentRating::Indifferent => "INDIFFERENT",
        }
    }
}

/// One rating button's rendered state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RatingButton {
    pub aria_pressed: bool,
    /// The `['fas', name]` icon: filled while the rating is active.
    pub icon: &'static str,
    /// Whether the like count shows beside the button. Only the like
    /// button has a count, and `hideCount` hides it.
    pub shows_count: bool,
    /// Whether the accessible label includes the count
    /// (`Display Label` with the formatted count) instead of just "Like".
    pub label_includes_count: bool,
}

/// The like button for the current rating.
pub fn like_button(rating: CommentRating, hide_count: bool) -> RatingButton {
    RatingButton {
        aria_pressed: rating == CommentRating::Like,
        icon: if rating == CommentRating::Like {
            "thumbs-up-filled"
        } else {
            "thumbs-up"
        },
        shows_count: !hide_count,
        label_includes_count: !hide_count,
    }
}

/// The dislike button for the current rating. It never shows a count.
pub fn dislike_button(rating: CommentRating) -> RatingButton {
    RatingButton {
        aria_pressed: rating == CommentRating::Dislike,
        icon: if rating == CommentRating::Dislike {
            "thumbs-down-filled"
        } else {
            "thumbs-down"
        },
        shows_count: false,
        label_includes_count: false,
    }
}

/// The like count the rating helpers work from: `comment.likes ?? 0`, so a
/// missing count is zero and a present one (even `NaN`) passes through.
pub fn base_like_count(likes: Option<f64>) -> f64 {
    likes.unwrap_or(0.0)
}

/// Whether the comment is the signed-in account's own, which shows the
/// edit and delete buttons:
///
/// ```js
/// (channelId !== null && authorId === channelId) ||
/// (postedBy.has(id) && postedBy.get(id) === getYouTubeChannelKey(account))
/// ```
///
/// `posted_by` is `None` when the map has no entry for the comment, and
/// `Some(None)` when it maps to `null`/`undefined`, which still equals a
/// `None` current channel key under `===`.
pub fn is_own_comment(
    author_id: Option<&str>,
    channel_id: Option<&str>,
    posted_by: Option<Option<&str>>,
    current_channel_key: Option<&str>,
) -> bool {
    (channel_id.is_some() && author_id == channel_id)
        || matches!(posted_by, Some(posted_key) if posted_key == current_channel_key)
}

/// The reply/edit toggle: `current === id ? null : id`. Returns the new
/// `replyingTo`/`editing` value, whose equality with the comment ID is
/// also the button's `aria-expanded`.
pub fn toggled_target<'a>(current: Option<&'a str>, comment_id: &'a str) -> Option<&'a str> {
    if current == Some(comment_id) {
        None
    } else {
        Some(comment_id)
    }
}

/// Whether a toggle button is expanded for this comment
/// (`replyingTo.value === comment.id`).
pub fn is_expanded(current: Option<&str>, comment_id: &str) -> bool {
    current == Some(comment_id)
}

/// The delete confirmation prompt's options, in order. The first option is
/// destructive; the caller supplies the translated names and the icons
/// (`trash`, `xmark`).
pub const DELETE_PROMPT_OPTION_VALUES: [&str; 2] = ["delete", "cancel"];
pub const DELETE_PROMPT_OPTION_ICONS: [&str; 2] = ["trash", "xmark"];

/// What settling the delete prompt does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeletePromptOutcome {
    /// Anything but choosing delete (`cancel`, dismissal, another value):
    /// the prompt closes and nothing else happens.
    Dismissed,
    /// Delete was chosen: the caller runs
    /// `performYouTubeCommentAction('delete', id, target)` while the
    /// delete button is disabled.
    Delete,
}

/// The toast a settled deletion shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeleteToast {
    /// "Comment Deleted", with the `trash` icon. The caller also removes
    /// the comment from the list.
    Deleted,
    /// "Delete Comment Failed" with the error text, and the error toast
    /// icon. The comment stays.
    Failed { error: String },
}

/// The delete flow's state: whether the confirmation prompt shows and
/// whether a deletion is in flight (the delete button's `disabled`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeleteFlow {
    pub prompt_shown: bool,
    pub deleting: bool,
}

impl DeleteFlow {
    /// Clicking the delete button shows the confirmation prompt.
    pub fn request_delete(&mut self) {
        self.prompt_shown = true;
    }

    /// `handleDeletePrompt(value)`: the prompt always closes first; only
    /// the `delete` value starts a deletion.
    pub fn settle_prompt(&mut self, value: Option<&str>) -> DeletePromptOutcome {
        self.prompt_shown = false;
        if value != Some("delete") {
            return DeletePromptOutcome::Dismissed;
        }
        self.deleting = true;
        DeletePromptOutcome::Delete
    }

    /// The delete action resolved: remove the comment and toast. The
    /// `finally` re-enables the delete button either way.
    pub fn delete_succeeded(&mut self) -> DeleteToast {
        self.deleting = false;
        DeleteToast::Deleted
    }

    /// The delete action rejected: toast the failure with
    /// `error?.message ?? String(error)`. The caller passes the error's
    /// `message` when it has one and the stringified error otherwise; an
    /// empty message is kept, as `??` only replaces `null`/`undefined`.
    pub fn delete_failed(
        &mut self,
        error_message: Option<&str>,
        stringified_error: &str,
    ) -> DeleteToast {
        self.deleting = false;
        DeleteToast::Failed {
            error: error_message.unwrap_or(stringified_error).to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_ratings_parse_with_indifferent_default() {
        assert_eq!(
            CommentRating::from_stored(Some("LIKE")),
            CommentRating::Like
        );
        assert_eq!(
            CommentRating::from_stored(Some("DISLIKE")),
            CommentRating::Dislike
        );
        assert_eq!(
            CommentRating::from_stored(Some("INDIFFERENT")),
            CommentRating::Indifferent
        );
        assert_eq!(CommentRating::from_stored(None), CommentRating::Indifferent);
        // Unknown strings press neither button.
        assert_eq!(
            CommentRating::from_stored(Some("like")),
            CommentRating::Indifferent
        );
        assert_eq!(CommentRating::Like.as_str(), "LIKE");
        assert_eq!(CommentRating::Dislike.as_str(), "DISLIKE");
    }

    #[test]
    fn rating_buttons_press_and_fill() {
        let like = like_button(CommentRating::Like, false);
        assert!(like.aria_pressed);
        assert_eq!(like.icon, "thumbs-up-filled");
        assert!(like.shows_count);
        assert!(like.label_includes_count);

        let like = like_button(CommentRating::Dislike, true);
        assert!(!like.aria_pressed);
        assert_eq!(like.icon, "thumbs-up");
        assert!(!like.shows_count);
        assert!(!like.label_includes_count);

        let dislike = dislike_button(CommentRating::Dislike);
        assert!(dislike.aria_pressed);
        assert_eq!(dislike.icon, "thumbs-down-filled");
        assert!(!dislike.shows_count);

        let dislike = dislike_button(CommentRating::Indifferent);
        assert!(!dislike.aria_pressed);
        assert_eq!(dislike.icon, "thumbs-down");
    }

    #[test]
    fn base_like_count_defaults_only_when_missing() {
        assert_eq!(base_like_count(Some(42.0)), 42.0);
        assert_eq!(base_like_count(Some(0.0)), 0.0);
        assert_eq!(base_like_count(None), 0.0);
        assert!(base_like_count(Some(f64::NAN)).is_nan());
    }

    #[test]
    fn own_comment_by_channel_id() {
        assert!(is_own_comment(Some("UC1"), Some("UC1"), None, Some("key1")));
        assert!(!is_own_comment(
            Some("UC2"),
            Some("UC1"),
            None,
            Some("key1")
        ));
        // No signed-in channel: the first half cannot match, even when
        // the author is also missing.
        assert!(!is_own_comment(None, None, None, Some("key1")));
        assert!(!is_own_comment(Some("UC1"), None, None, None));
    }

    #[test]
    fn own_comment_by_posted_by_map() {
        assert!(is_own_comment(
            Some("UC2"),
            Some("UC1"),
            Some(Some("key1")),
            Some("key1")
        ));
        assert!(!is_own_comment(
            Some("UC2"),
            Some("UC1"),
            Some(Some("key2")),
            Some("key1")
        ));
        // A stored null key equals a missing current key under ===.
        assert!(is_own_comment(None, None, Some(None), None));
        // But no entry at all never matches.
        assert!(!is_own_comment(None, None, None, None));
    }

    #[test]
    fn toggles_open_close_and_switch() {
        assert_eq!(toggled_target(None, "c1"), Some("c1"));
        assert_eq!(toggled_target(Some("c1"), "c1"), None);
        assert_eq!(toggled_target(Some("c2"), "c1"), Some("c1"));
        assert!(is_expanded(Some("c1"), "c1"));
        assert!(!is_expanded(Some("c2"), "c1"));
        assert!(!is_expanded(None, "c1"));
    }

    #[test]
    fn delete_prompt_only_deletes_on_the_delete_value() {
        for value in [Some("cancel"), None, Some(""), Some("Delete")] {
            let mut flow = DeleteFlow::default();
            flow.request_delete();
            assert!(flow.prompt_shown);
            assert_eq!(flow.settle_prompt(value), DeletePromptOutcome::Dismissed);
            assert!(!flow.prompt_shown);
            assert!(!flow.deleting);
        }

        let mut flow = DeleteFlow::default();
        flow.request_delete();
        assert_eq!(
            flow.settle_prompt(Some("delete")),
            DeletePromptOutcome::Delete
        );
        assert!(!flow.prompt_shown);
        assert!(flow.deleting);
        assert_eq!(flow.delete_succeeded(), DeleteToast::Deleted);
        assert!(!flow.deleting);
    }

    #[test]
    fn delete_failure_toasts_the_error_message() {
        let mut flow = DeleteFlow {
            prompt_shown: false,
            deleting: true,
        };
        assert_eq!(
            flow.delete_failed(Some("quota exceeded"), "Error: quota exceeded"),
            DeleteToast::Failed {
                error: "quota exceeded".to_string()
            }
        );
        assert!(!flow.deleting);

        // No message property: String(error) is used.
        flow.deleting = true;
        assert_eq!(
            flow.delete_failed(None, "network down"),
            DeleteToast::Failed {
                error: "network down".to_string()
            }
        );

        // An empty message is kept; ?? does not replace it.
        flow.deleting = true;
        assert_eq!(
            flow.delete_failed(Some(""), "Error"),
            DeleteToast::Failed {
                error: String::new()
            }
        );
        assert!(!flow.deleting);
    }

    #[test]
    fn delete_prompt_options_are_delete_then_cancel() {
        assert_eq!(DELETE_PROMPT_OPTION_VALUES, ["delete", "cancel"]);
        assert_eq!(DELETE_PROMPT_OPTION_ICONS, ["trash", "xmark"]);
    }
}
