//! The pure row decisions of
//! `src/renderer/components/Settings/Subscriptions/RssFeedRow.vue`:
//! the displayed name, the leading icon, the checkbox model, and
//! the rename editing rules.
//!
//! Caller boundary: Vue reactivity and rendering, i18n, focus
//! management, relative-time formatting, and the emitted events
//! themselves stay with the caller, which supplies the plain row
//! values. There is no JavaScript unit test for this component,
//! so the tests below follow its code. Preserved quirks: a
//! whitespace-only title still counts as the name (only an empty
//! title falls back to the URL), renaming to an empty or unchanged
//! name emits nothing, and an IME composition's Enter or Escape
//! is ignored so it can confirm or cancel the composition.

/// The rename input's `maxlength`.
pub const RENAME_MAX_LENGTH: usize = 200;
/// The retry and bell icon buttons' size.
pub const ACTION_ICON_SIZE: u32 = 16;
/// The retry and bell icon buttons' padding.
pub const ACTION_ICON_PADDING: u32 = 8;

/// The displayed name: the title, or the URL when the title is
/// empty. A whitespace-only title is kept, as `title || url` does.
pub fn feed_name<'a>(title: &'a str, url: &'a str) -> &'a str {
    if title.is_empty() {
        url
    } else {
        title
    }
}

/// The row's leading icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedRowIcon {
    /// A loader while a retry runs.
    Retrying,
    /// An error mark when the feed failed.
    Error,
    /// The feed's avatar image.
    Avatar,
    /// The plain RSS mark.
    Rss,
}

/// Icon precedence: retrying beats error, error beats the avatar,
/// and an empty avatar falls back to the RSS mark.
pub fn feed_row_icon(retrying: bool, has_error: bool, avatar: &str) -> FeedRowIcon {
    if retrying {
        FeedRowIcon::Retrying
    } else if has_error {
        FeedRowIcon::Error
    } else if !avatar.is_empty() {
        FeedRowIcon::Avatar
    } else {
        FeedRowIcon::Rss
    }
}

/// The checkbox list's model value for the row's selection.
pub fn selection_model(selected: bool) -> &'static [&'static str] {
    if selected {
        &["selected"]
    } else {
        &[]
    }
}

/// The `select` event's payload from a checkbox model change:
/// whether anything is checked.
pub fn selection_from_model(model_length: usize) -> bool {
    model_length > 0
}

/// The latest-item line shows only when the feed has published.
pub fn show_last_item(last_item: Option<i64>) -> bool {
    last_item.is_some()
}

/// Whether the retry button shows, and whether it is disabled
/// while the retry it started is still running.
pub fn retry_button(has_error: bool, retrying: bool) -> Option<bool> {
    if has_error {
        Some(retrying)
    } else {
        None
    }
}

/// The notification bell, when notifications show at all: its
/// icon is `bell` or `bell-slash`, pressed state matching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BellState {
    /// The Font Awesome icon name.
    pub icon: &'static str,
    /// `aria-pressed`, and the row's `on` class.
    pub pressed: bool,
}

/// The bell's state, or `None` when the app does not show
/// notifications and the bell is absent.
pub fn bell_state(show_bell: bool, notifications: bool) -> Option<BellState> {
    if !show_bell {
        return None;
    }
    Some(BellState {
        icon: if notifications { "bell" } else { "bell-slash" },
        pressed: notifications,
    })
}

/// The `toggle-notifications` payload: the opposite of the
/// current state.
pub fn toggled_notifications(notifications: bool) -> bool {
    !notifications
}

/// The reorder grip shows only for reorderable rows; its keyboard
/// shortcuts are fixed.
pub const GRIP_KEY_SHORTCUTS: &str = "ArrowUp ArrowDown Home End";

/// Whether the reorder grip renders.
pub fn show_grip(reorderable: bool) -> bool {
    reorderable
}

/// The outcome of finishing a rename.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenameOutcome {
    /// Not renaming; nothing happens, not even closing the editor.
    NotRenaming,
    /// The editor closes. `emit` carries the new name to emit, or
    /// `None` when the trimmed name is empty or unchanged, which
    /// keeps the old name.
    Closed {
        /// The `rename` event's payload, if any.
        emit: Option<String>,
    },
}

/// `finishRename`: trims the typed name and emits it only when it
/// is non-empty and differs from the current name.
pub fn finish_rename(renaming: bool, new_name: &str, current_name: &str) -> RenameOutcome {
    if !renaming {
        return RenameOutcome::NotRenaming;
    }
    let value = new_name.trim();
    let emit = if !value.is_empty() && value != current_name {
        Some(value.to_owned())
    } else {
        None
    };
    RenameOutcome::Closed { emit }
}

/// What a keydown in the rename input does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenameKeyAction {
    /// Nothing: other keys, and Enter/Escape during an IME
    /// composition.
    Ignore,
    /// Enter: prevent the default and finish, keeping focus on
    /// the row's rename button.
    FinishKeepingFocus,
    /// Escape: prevent the default, stop propagation, and cancel,
    /// keeping focus on the rename button.
    CancelKeepingFocus,
}

/// `handleRenameKeydown`.
pub fn rename_key_action(key: &str, is_composing: bool) -> RenameKeyAction {
    if is_composing {
        return RenameKeyAction::Ignore;
    }
    match key {
        "Enter" => RenameKeyAction::FinishKeepingFocus,
        "Escape" => RenameKeyAction::CancelKeepingFocus,
        _ => RenameKeyAction::Ignore,
    }
}

/// The name the editor starts with: the displayed name.
pub fn rename_start_value<'a>(title: &'a str, url: &'a str) -> &'a str {
    feed_name(title, url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_falls_back_to_url_only_when_title_empty() {
        assert_eq!(feed_name("My Feed", "https://example.com"), "My Feed");
        assert_eq!(feed_name("", "https://example.com"), "https://example.com");
        assert_eq!(feed_name("  ", "https://example.com"), "  ");
        assert_eq!(
            rename_start_value("", "https://example.com"),
            "https://example.com"
        );
    }

    #[test]
    fn icon_precedence_is_retry_error_avatar_rss() {
        assert_eq!(feed_row_icon(true, true, "a.png"), FeedRowIcon::Retrying);
        assert_eq!(feed_row_icon(false, true, "a.png"), FeedRowIcon::Error);
        assert_eq!(feed_row_icon(false, false, "a.png"), FeedRowIcon::Avatar);
        assert_eq!(feed_row_icon(false, false, ""), FeedRowIcon::Rss);
    }

    #[test]
    fn selection_model_and_payload() {
        assert_eq!(selection_model(true), ["selected"]);
        assert!(selection_model(false).is_empty());
        assert!(selection_from_model(1));
        assert!(!selection_from_model(0));
    }

    #[test]
    fn row_actions_follow_their_flags() {
        assert!(show_last_item(Some(1_700_000_000)));
        assert!(!show_last_item(None));
        assert_eq!(retry_button(true, true), Some(true));
        assert_eq!(retry_button(true, false), Some(false));
        assert_eq!(retry_button(false, false), None);
        assert_eq!(
            bell_state(true, true),
            Some(BellState {
                icon: "bell",
                pressed: true
            })
        );
        assert_eq!(
            bell_state(true, false),
            Some(BellState {
                icon: "bell-slash",
                pressed: false
            })
        );
        assert_eq!(bell_state(false, true), None);
        assert!(toggled_notifications(false));
        assert!(show_grip(true));
        assert!(!show_grip(false));
    }

    #[test]
    fn rename_emits_only_a_changed_non_empty_name() {
        assert_eq!(
            finish_rename(true, "  New Name  ", "Old"),
            RenameOutcome::Closed {
                emit: Some("New Name".to_owned())
            }
        );
        assert_eq!(
            finish_rename(true, "   ", "Old"),
            RenameOutcome::Closed { emit: None }
        );
        assert_eq!(
            finish_rename(true, "Old", "Old"),
            RenameOutcome::Closed { emit: None }
        );
        assert_eq!(
            finish_rename(false, "New", "Old"),
            RenameOutcome::NotRenaming
        );
    }

    #[test]
    fn rename_keys_ignore_ime_composition() {
        assert_eq!(
            rename_key_action("Enter", false),
            RenameKeyAction::FinishKeepingFocus
        );
        assert_eq!(
            rename_key_action("Escape", false),
            RenameKeyAction::CancelKeepingFocus
        );
        assert_eq!(rename_key_action("Enter", true), RenameKeyAction::Ignore);
        assert_eq!(rename_key_action("Escape", true), RenameKeyAction::Ignore);
        assert_eq!(rename_key_action("a", false), RenameKeyAction::Ignore);
    }
}
