//! Port of `src/renderer/components/FtTimestampNotePrompt/FtTimestampNotePrompt.vue`
//! (pure logic).
//!
//! Caller boundary: rendering `FtPrompt`/`FtInput`, focusing the
//! input on mount, formatting the timestamp label, the
//! `TIMESTAMP_NOTE_MAX_LENGTH` limit from the timestamp-notes helper,
//! and emitting `save`/`close` stay with the caller. Trimming uses
//! Rust's Unicode whitespace where the source uses JavaScript's
//! `String.prototype.trim`; the two agree on the whitespace a note
//! can contain from the keyboard. There is no JavaScript unit test
//! for this component; the tests below follow the source branches.

pub const DEFAULT_TEXT: &str = "";
pub const DEFAULT_BUSY: bool = false;
pub const SAVE_EVENT: &str = "save";
pub const CLOSE_EVENT: &str = "close";
pub const NOTE_ICON: [&str; 2] = ["fas", "note-sticky"];
pub const SAVE_ICON: [&str; 2] = ["fas", "floppy-disk"];
pub const CANCEL_ICON: [&str; 2] = ["fas", "xmark"];

/// The note starts as the `text` prop: the existing text when
/// editing, empty for a new note.
pub fn initial_note(text: &str) -> &str {
    text
}

/// What a keydown in the multiline input does. Enter starts a new
/// line, so only Ctrl+Enter or Cmd+Enter submits, and never while an
/// IME composition is in progress. A submitting keydown is also
/// `preventDefault`ed, even when `busy` then blocks the save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeydownAction {
    Ignore,
    PreventDefaultAndSave,
}

pub fn keydown_action(
    key: &str,
    ctrl_key: bool,
    meta_key: bool,
    is_composing: bool,
) -> KeydownAction {
    if key == "Enter" && (ctrl_key || meta_key) && !is_composing {
        KeydownAction::PreventDefaultAndSave
    } else {
        KeydownAction::Ignore
    }
}

/// `save()`: while the parent is saving (`busy`) nothing is emitted;
/// otherwise the trimmed note is, even when trimming leaves it
/// empty.
pub fn save_payload(note: &str, busy: bool) -> Option<String> {
    if busy {
        None
    } else {
        Some(note.trim().to_string())
    }
}

/// The save button and the prompt itself are disabled while busy;
/// the cancel button is not.
pub fn save_disabled(busy: bool) -> bool {
    busy
}

pub fn cancel_disabled(_busy: bool) -> bool {
    false
}

/// `close()` has no busy guard: cancelling emits even while a save
/// is in flight.
pub fn close_emits(_busy: bool) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_starts_from_the_text_prop() {
        assert_eq!(initial_note("existing"), "existing");
        assert_eq!(initial_note(std::hint::black_box(DEFAULT_TEXT)), "");
    }

    #[test]
    fn only_modified_enter_outside_composition_submits() {
        assert_eq!(
            keydown_action("Enter", true, false, false),
            KeydownAction::PreventDefaultAndSave
        );
        assert_eq!(
            keydown_action("Enter", false, true, false),
            KeydownAction::PreventDefaultAndSave
        );
        assert_eq!(
            keydown_action("Enter", true, true, false),
            KeydownAction::PreventDefaultAndSave
        );
        // Plain Enter is a new line in the multiline input.
        assert_eq!(
            keydown_action("Enter", false, false, false),
            KeydownAction::Ignore
        );
        // IME composition Enter confirms the composition instead.
        assert_eq!(
            keydown_action("Enter", true, false, true),
            KeydownAction::Ignore
        );
        assert_eq!(
            keydown_action("a", true, false, false),
            KeydownAction::Ignore
        );
        assert_eq!(
            keydown_action("enter", true, false, false),
            KeydownAction::Ignore
        );
    }

    #[test]
    fn save_emits_the_trimmed_note_unless_busy() {
        assert_eq!(
            save_payload("  watch this  ", std::hint::black_box(DEFAULT_BUSY)),
            Some("watch this".to_string())
        );
        assert_eq!(
            save_payload("\n\tmulti\nline\t", false),
            Some("multi\nline".to_string())
        );
        // An all-whitespace note still saves, as empty text.
        assert_eq!(save_payload("   ", false), Some(String::new()));
        assert_eq!(save_payload("", false), Some(String::new()));
        assert_eq!(save_payload("note", true), None);
    }

    #[test]
    fn busy_disables_save_but_not_cancel_or_close() {
        assert!(save_disabled(true));
        assert!(!save_disabled(false));
        assert!(!cancel_disabled(true));
        assert!(!cancel_disabled(false));
        assert!(close_emits(true));
        assert!(close_emits(false));
    }
}
