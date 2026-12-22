//! Port of `src/renderer/composables/useActiveChatRow.js`. There is no
//! JS unit test for this module; the tests below cover the branches of
//! the source.
//!
//! Caller boundary: the caller (the thin JS side) owns the DOM. It
//! resolves the event target to the closest `[data-message-id]` row,
//! reports whether that row carries `data-translatable`, whether the
//! active row contains the focused element, whether a blur's related
//! target is inside the list, and whether the list is hovered. This
//! module only decides which row, if any, holds the chat's one
//! Translate button. Rows are identified by their message id.

/// A chat row an event landed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChatRow<'a> {
    pub message_id: &'a str,
    pub translatable: bool,
}

/// The chat message that is hovered, tapped or holds the focus.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActiveChatRow {
    active: Option<String>,
}

impl ActiveChatRow {
    pub fn new() -> Self {
        Self::default()
    }

    /// The active row's message id, if any.
    pub fn active(&self) -> Option<&str> {
        self.active.as_deref()
    }

    /// An event landed in `row`, or between messages (`None`, such as
    /// on the list's padding), where the button stays where it is.
    /// Returns whether the active row changed.
    pub fn activate_row(&mut self, row: Option<ChatRow<'_>>) -> bool {
        let Some(row) = row else {
            return false;
        };
        if self.active.as_deref() == Some(row.message_id) {
            return false;
        }
        let next = row.translatable.then(|| row.message_id.to_owned());
        let changed = self.active != next;
        self.active = next;
        changed
    }

    /// The pointer left the rows. The button stays for touch pointers
    /// and while it or its message has the focus. Returns whether the
    /// active row changed.
    pub fn leave_rows(&mut self, pointer_is_touch: bool, active_contains_focus: bool) -> bool {
        if pointer_is_touch || active_contains_focus {
            return false;
        }
        self.active.take().is_some()
    }

    /// Focus left a row. The button stays while focus moves within
    /// the list or the list is hovered. Returns whether the active
    /// row changed.
    pub fn blur_rows(&mut self, related_target_in_list: bool, list_hovered: bool) -> bool {
        if related_target_in_list || list_hovered {
            return false;
        }
        self.active.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(message_id: &str, translatable: bool) -> Option<ChatRow<'_>> {
        Some(ChatRow {
            message_id,
            translatable,
        })
    }

    #[test]
    fn a_translatable_row_becomes_active() {
        let mut active = ActiveChatRow::new();
        assert_eq!(active.active(), None);
        assert!(active.activate_row(row("a", true)));
        assert_eq!(active.active(), Some("a"));
    }

    #[test]
    fn between_messages_the_button_stays_where_it_is() {
        let mut active = ActiveChatRow::new();
        active.activate_row(row("a", true));
        assert!(!active.activate_row(None));
        assert_eq!(active.active(), Some("a"));
    }

    #[test]
    fn reactivating_the_same_row_changes_nothing() {
        let mut active = ActiveChatRow::new();
        active.activate_row(row("a", true));
        assert!(!active.activate_row(row("a", true)));
        assert_eq!(active.active(), Some("a"));
    }

    #[test]
    fn an_untranslatable_row_clears_the_button() {
        let mut active = ActiveChatRow::new();
        active.activate_row(row("a", true));
        assert!(active.activate_row(row("b", false)));
        assert_eq!(active.active(), None);
        // Already clear: assigning null again is not a change.
        assert!(!active.activate_row(row("c", false)));
        assert_eq!(active.active(), None);
    }

    #[test]
    fn leaving_with_a_mouse_clears_unless_focus_is_inside() {
        let mut active = ActiveChatRow::new();
        active.activate_row(row("a", true));
        assert!(!active.leave_rows(false, true));
        assert_eq!(active.active(), Some("a"));
        assert!(active.leave_rows(false, false));
        assert_eq!(active.active(), None);
        assert!(!active.leave_rows(false, false));
    }

    #[test]
    fn leaving_with_touch_keeps_the_button() {
        let mut active = ActiveChatRow::new();
        active.activate_row(row("a", true));
        assert!(!active.leave_rows(true, false));
        assert_eq!(active.active(), Some("a"));
    }

    #[test]
    fn blur_clears_only_when_focus_leaves_an_unhovered_list() {
        let mut active = ActiveChatRow::new();
        active.activate_row(row("a", true));
        assert!(!active.blur_rows(true, false));
        assert!(!active.blur_rows(false, true));
        assert_eq!(active.active(), Some("a"));
        assert!(active.blur_rows(false, false));
        assert_eq!(active.active(), None);
        assert!(!active.blur_rows(false, false));
    }
}
