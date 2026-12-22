//! Port of the pure state logic in
//! `src/renderer/components/WatchVideoSponsorBlock/SponsorBlockSegmentEditor.vue`.
//!
//! The caller owns rendering, `getSponsorBlockCategoryVoteOptions` and
//! category translation; this module models the editor's refs and which
//! actions show or are disabled.

/// Events emitted to the parent.
pub const CATEGORY_VOTE_EVENT: &str = "category-vote";
pub const COPY_AND_DOWNVOTE_EVENT: &str = "copy-and-downvote";
pub const RESIZE_EVENT: &str = "resize";

/// The primary action beside the always-present copy-and-downvote button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimaryAction {
    /// Choosing a category: submit the vote. Disabled while pending or
    /// when the chosen value still equals the segment's category.
    SubmitCategoryVote { disabled: bool },
    /// Not choosing, and more than one category option exists: open the
    /// category picker. Disabled while pending.
    ChangeCategory { disabled: bool },
    /// Not choosing and at most one option: no primary action.
    None,
}

/// Editor state: the segment's identity/category plus the local refs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentEditor {
    pub segment_uuid: String,
    pub segment_category: String,
    pub pending: bool,
    pub center_wrapped_cancel: bool,
    pub choosing_category: bool,
    pub category_vote_value: String,
}

impl SegmentEditor {
    /// Props `pending`/`centerWrappedCancel` default to false in JS;
    /// `choosingCategory` starts false and `categoryVoteValue` starts as
    /// the segment's category.
    pub fn new(segment_uuid: impl Into<String>, segment_category: impl Into<String>) -> Self {
        let segment_category = segment_category.into();
        Self {
            segment_uuid: segment_uuid.into(),
            category_vote_value: segment_category.clone(),
            segment_category,
            pending: false,
            center_wrapped_cancel: false,
            choosing_category: false,
        }
    }

    /// The category select only renders while choosing.
    pub fn show_category_select(&self) -> bool {
        self.choosing_category
    }

    /// The select is disabled while a vote is pending.
    pub fn category_select_disabled(&self) -> bool {
        self.pending
    }

    /// Primary action for the current state. `category_option_count` is
    /// `categoryOptions.length` from the caller.
    pub fn primary_action(&self, category_option_count: usize) -> PrimaryAction {
        if self.choosing_category {
            PrimaryAction::SubmitCategoryVote {
                disabled: self.pending || self.category_vote_value == self.segment_category,
            }
        } else if category_option_count > 1 {
            PrimaryAction::ChangeCategory {
                disabled: self.pending,
            }
        } else {
            PrimaryAction::None
        }
    }

    /// Copy-and-downvote is always rendered, disabled while pending.
    pub fn copy_and_downvote_disabled(&self) -> bool {
        self.pending
    }

    /// Cancel only renders while choosing, disabled while pending.
    pub fn show_cancel(&self) -> bool {
        self.choosing_category
    }

    pub fn cancel_disabled(&self) -> bool {
        self.pending
    }

    /// `openCategoryVote`: reset the vote value to the segment's current
    /// category and start choosing. Returns true when `choosingCategory`
    /// changed, which is when the Vue watcher emits `resize`.
    pub fn open_category_vote(&mut self) -> bool {
        self.category_vote_value = self.segment_category.clone();
        let changed = !self.choosing_category;
        self.choosing_category = true;
        changed
    }

    /// Cancel click: `choosingCategory = false`. Returns true when that
    /// changed the value and the watcher emits `resize`.
    pub fn cancel(&mut self) -> bool {
        let changed = self.choosing_category;
        self.choosing_category = false;
        changed
    }

    /// Payload of the `category-vote` emit: `(segment.uuid, value)`.
    pub fn category_vote_payload(&self) -> (&str, &str) {
        (&self.segment_uuid, &self.category_vote_value)
    }

    /// Payload of the `copy-and-downvote` emit: `segment.uuid`.
    pub fn copy_and_downvote_payload(&self) -> &str {
        &self.segment_uuid
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor() -> SegmentEditor {
        SegmentEditor::new("uuid-1", "sponsor")
    }

    #[test]
    fn initial_state_not_choosing() {
        let editor = editor();
        assert!(!editor.choosing_category);
        assert_eq!(editor.category_vote_value, "sponsor");
        assert!(!editor.pending);
        assert!(!editor.show_category_select());
        assert!(!editor.show_cancel());
    }

    #[test]
    fn change_category_needs_more_than_one_option() {
        let editor = editor();
        assert_eq!(
            editor.primary_action(2),
            PrimaryAction::ChangeCategory { disabled: false }
        );
        assert_eq!(editor.primary_action(1), PrimaryAction::None);
        assert_eq!(editor.primary_action(0), PrimaryAction::None);
    }

    #[test]
    fn pending_disables_everything() {
        let mut editor = editor();
        editor.pending = true;
        assert_eq!(
            editor.primary_action(3),
            PrimaryAction::ChangeCategory { disabled: true }
        );
        assert!(editor.copy_and_downvote_disabled());
        assert!(editor.category_select_disabled());
        assert!(editor.cancel_disabled());
        editor.choosing_category = true;
        editor.category_vote_value = "intro".to_owned();
        assert_eq!(
            editor.primary_action(3),
            PrimaryAction::SubmitCategoryVote { disabled: true }
        );
    }

    #[test]
    fn submit_disabled_until_category_changes() {
        let mut editor = editor();
        assert!(editor.open_category_vote());
        assert!(editor.show_category_select());
        assert!(editor.show_cancel());
        // Value was reset to the segment category, so submit is disabled
        // even with several options.
        assert_eq!(
            editor.primary_action(5),
            PrimaryAction::SubmitCategoryVote { disabled: true }
        );
        editor.category_vote_value = "selfpromo".to_owned();
        assert_eq!(
            editor.primary_action(5),
            PrimaryAction::SubmitCategoryVote { disabled: false }
        );
        assert_eq!(editor.category_vote_payload(), ("uuid-1", "selfpromo"));
    }

    #[test]
    fn open_resets_stale_vote_value() {
        let mut editor = editor();
        editor.category_vote_value = "intro".to_owned();
        let _ = editor.open_category_vote();
        assert_eq!(editor.category_vote_value, "sponsor");
    }

    #[test]
    fn resize_only_when_choosing_changes() {
        let mut editor = editor();
        assert!(editor.open_category_vote());
        // Already choosing: the watcher does not fire again.
        assert!(!editor.open_category_vote());
        assert!(editor.cancel());
        assert!(!editor.cancel());
        assert!(!editor.choosing_category);
    }

    #[test]
    fn copy_payload_is_uuid() {
        assert_eq!(editor().copy_and_downvote_payload(), "uuid-1");
        assert_eq!(CATEGORY_VOTE_EVENT, "category-vote");
        assert_eq!(COPY_AND_DOWNVOTE_EVENT, "copy-and-downvote");
        assert_eq!(RESIZE_EVENT, "resize");
    }
}
