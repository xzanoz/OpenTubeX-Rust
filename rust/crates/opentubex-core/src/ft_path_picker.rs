//! Port of `src/renderer/components/FtPathPicker/FtPathPicker.vue`
//! (pure logic).
//!
//! Caller boundary: rendering `FtInput`, the native file picker, the
//! `browse`/`clear` emits and `preventDefault` stay with the caller. The
//! field is read-only on purpose: a path changes only through the native
//! picker, so typed or pasted paths never reach the setting. There is no
//! JavaScript unit test for this component; the tests below follow the
//! source branches.

pub const DEFAULT_ICON: [&str; 2] = ["fas", "folder-open"];
pub const ACTION_BUTTON_ICON: [&str; 2] = ["fas", "folder-open"];
pub const CLEAR_ICON: [&str; 2] = ["fas", "xmark"];
pub const DEFAULT_PLACEHOLDER: &str = "";
pub const DEFAULT_SUPPORTING_TEXT: &str = "";
pub const DEFAULT_TOOLTIP: &str = "";

/// The `hasPath` class and the clear button both key off a non-empty
/// value; a whitespace-only path still counts as a path.
pub fn has_path(value: &str) -> bool {
    !value.is_empty()
}

/// The clear (use-default-path) button renders only with a path to clear.
pub fn shows_clear_button(value: &str) -> bool {
    has_path(value)
}

/// The root classes: `ftPathPicker`, plus `hasPath` when set.
pub fn root_classes(value: &str) -> Vec<&'static str> {
    let mut classes = vec!["ftPathPicker"];
    if has_path(value) {
        classes.push("hasPath");
    }
    classes
}

/// What a keydown on the read-only field does. Only Space opens the
/// picker (with `preventDefault`, so the page does not scroll); Enter
/// and every other key fall through untouched, unlike a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Browse,
    Ignore,
}

pub fn key_action(key: &str) -> KeyAction {
    if key == " " {
        KeyAction::Browse
    } else {
        KeyAction::Ignore
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_value_has_no_path_and_no_clear_button() {
        assert!(!has_path(""));
        assert!(!shows_clear_button(""));
        assert_eq!(root_classes(""), ["ftPathPicker"]);
    }

    #[test]
    fn set_value_has_path_and_clear_button() {
        assert!(has_path("/home/user/downloads"));
        assert!(shows_clear_button("/home/user/downloads"));
        assert_eq!(
            root_classes("/home/user/downloads"),
            ["ftPathPicker", "hasPath"]
        );
        // Only '' is empty in the source; spaces are a (bad) path.
        assert!(has_path(" "));
    }

    #[test]
    fn only_space_opens_the_picker() {
        assert_eq!(key_action(" "), KeyAction::Browse);
        assert_eq!(key_action("Enter"), KeyAction::Ignore);
        assert_eq!(key_action("a"), KeyAction::Ignore);
        assert_eq!(key_action("Spacebar"), KeyAction::Ignore);
    }
}
