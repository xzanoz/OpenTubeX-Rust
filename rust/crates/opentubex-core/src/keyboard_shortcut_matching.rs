//! Keyboard shortcut matching and formatting, ported from
//! `src/renderer/helpers/keyboardShortcuts.js`.
//! There is no direct JavaScript unit test for this module, so the tests
//! below cover each branch of the source instead.
//!
//! Caller boundary: the caller supplies the keyboard event's fields and
//! whether the platform is macOS (`process.platform === 'darwin'` in the
//! original). A missing or empty shortcut is `None` or `Some("")`, both of
//! which the original treats as falsy.

/// The parts of a keyboard event the shortcut logic reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyboardEvent<'a> {
    pub key: &'a str,
    pub code: &'a str,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub alt_key: bool,
    pub shift_key: bool,
}

const MODIFIER_KEYS: [&str; 5] = ["Alt", "AltGraph", "Control", "Meta", "Shift"];

const IMPLICIT_SHIFT_KEYS: [&str; 23] = [
    "!", "\"", "#", "$", "%", "&", "'", "(", ")", "*", "+", "plus", ":", ";", "<", ">", "?", "@",
    "^", "_", "{", "|", "}",
];

fn is_implicit_shift_key(key: &str) -> bool {
    IMPLICIT_SHIFT_KEYS.contains(&key)
}

/// Whether an event matches a shortcut such as `ctrl+shift+k`, `cmd+k`,
/// `control+k`, `alt+option`-style aliases, or a digit range like `1..5`.
pub fn matches_keyboard_shortcut(
    event: &KeyboardEvent,
    shortcut: Option<&str>,
    is_darwin: bool,
) -> bool {
    let Some(shortcut) = shortcut.filter(|shortcut| !shortcut.is_empty()) else {
        return false;
    };

    let lowered = shortcut.to_lowercase();
    let mut parts: Vec<&str> = lowered.split('+').collect();
    let key = normalize_keyboard_key(parts.pop().unwrap_or(""));
    let expects_ctrl = parts.contains(&"ctrl");
    let expects_physical_control = parts.contains(&"control");
    let expects_command = parts.contains(&"cmd");
    let expects_alt = parts.contains(&"alt") || parts.contains(&"option");
    let expects_shift = parts.contains(&"shift");
    let implicit_shift = is_implicit_shift_key(&key);

    let control_modifiers_match = if expects_physical_control {
        event.ctrl_key && !event.meta_key
    } else if expects_ctrl {
        if is_darwin {
            event.meta_key && !event.ctrl_key
        } else {
            event.ctrl_key && !event.meta_key
        }
    } else if expects_command {
        event.meta_key && !event.ctrl_key
    } else {
        !event.ctrl_key && !event.meta_key
    };

    if !control_modifiers_match
        || event.alt_key != expects_alt
        || (!implicit_shift && event.shift_key != expects_shift)
        || (expects_shift && !event.shift_key)
    {
        return false;
    }

    let event_key = normalize_keyboard_key(event.key);
    if let Some((start, end)) = numeric_range(&key) {
        return event_key.as_str() >= start && event_key.as_str() <= end;
    }

    let physical_key = if let Some(rest) = event.code.strip_prefix("Key") {
        rest.to_lowercase()
    } else if let Some(rest) = event.code.strip_prefix("Digit") {
        rest.to_string()
    } else {
        String::new()
    };

    event_key == key || physical_key == key
}

/// The shortcut an event represents, or `None` for a bare modifier key.
pub fn keyboard_shortcut_from_event(event: &KeyboardEvent, is_darwin: bool) -> Option<String> {
    if MODIFIER_KEYS.contains(&event.key) {
        return None;
    }

    let key = normalize_keyboard_key(event.key);
    let mut shortcut: Vec<&str> = Vec::new();

    if is_darwin && event.ctrl_key {
        shortcut.push("control");
    } else if if is_darwin {
        event.meta_key
    } else {
        event.ctrl_key
    } {
        shortcut.push("ctrl");
    } else if event.meta_key {
        shortcut.push("cmd");
    }
    if event.alt_key {
        shortcut.push("alt");
    }
    if event.shift_key && !is_implicit_shift_key(&key) {
        shortcut.push("shift");
    }
    shortcut.push(&key);

    Some(shortcut.join("+"))
}

/// Whether two shortcuts can match the same key press. Digit ranges overlap
/// any digit or range they share a digit with.
pub fn keyboard_shortcuts_overlap(
    first_shortcut: Option<&str>,
    second_shortcut: Option<&str>,
    is_darwin: bool,
) -> bool {
    let (Some(first_shortcut), Some(second_shortcut)) = (
        first_shortcut.filter(|shortcut| !shortcut.is_empty()),
        second_shortcut.filter(|shortcut| !shortcut.is_empty()),
    ) else {
        return false;
    };

    let first = shortcut_descriptor(first_shortcut, is_darwin);
    let second = shortcut_descriptor(second_shortcut, is_darwin);
    if first.modifiers != second.modifiers {
        return false;
    }

    match (
        numeric_shortcut_range(&first.key),
        numeric_shortcut_range(&second.key),
    ) {
        (Some(first_range), Some(second_range)) => {
            first_range.0 <= second_range.1 && second_range.0 <= first_range.1
        }
        _ => first.key == second.key,
    }
}

/// Whether two shortcuts are the same complete binding. Unlike overlap, a
/// digit range only equals the identical range.
pub fn keyboard_shortcuts_equal(
    first_shortcut: Option<&str>,
    second_shortcut: Option<&str>,
    is_darwin: bool,
) -> bool {
    let first_present = first_shortcut.is_some_and(|shortcut| !shortcut.is_empty());
    let second_present = second_shortcut.is_some_and(|shortcut| !shortcut.is_empty());
    if !first_present || !second_present {
        return first_shortcut == second_shortcut;
    }

    let first = shortcut_descriptor(first_shortcut.unwrap_or_default(), is_darwin);
    let second = shortcut_descriptor(second_shortcut.unwrap_or_default(), is_darwin);
    if first.modifiers != second.modifiers {
        return false;
    }

    match (
        numeric_shortcut_range(&first.key),
        numeric_shortcut_range(&second.key),
    ) {
        (Some(first_range), Some(second_range)) => first_range == second_range,
        _ => first.key == second.key,
    }
}

struct ShortcutDescriptor {
    key: String,
    modifiers: String,
}

fn shortcut_descriptor(shortcut: &str, is_darwin: bool) -> ShortcutDescriptor {
    let lowered = shortcut.to_lowercase();
    let mut parts: Vec<&str> = lowered.split('+').collect();
    let key = normalize_keyboard_key(parts.pop().unwrap_or(""));
    let mut modifiers: Vec<&str> = Vec::new();

    for modifier in parts {
        let modifier = match modifier {
            "ctrl" => Some(if is_darwin { "meta" } else { "control" }),
            "cmd" => Some("meta"),
            "control" => Some("control"),
            "alt" | "option" => Some("alt"),
            "shift" if !is_implicit_shift_key(&key) => Some("shift"),
            _ => None,
        };
        if let Some(modifier) = modifier {
            if !modifiers.contains(&modifier) {
                modifiers.push(modifier);
            }
        }
    }
    modifiers.sort_unstable();

    ShortcutDescriptor {
        key,
        modifiers: modifiers.join("+"),
    }
}

/// The `1..5` and `1-5` ranges `matches_keyboard_shortcut` accepts.
fn numeric_range(key: &str) -> Option<(&str, &str)> {
    let bytes = key.as_bytes();
    let valid = match bytes {
        [start, b'.', b'.', end] | [start, b'-', end] => {
            start.is_ascii_digit() && end.is_ascii_digit()
        }
        _ => false,
    };
    valid.then(|| (&key[..1], &key[key.len() - 1..]))
}

/// A digit range, or a single digit as a range of itself.
fn numeric_shortcut_range(key: &str) -> Option<(&str, &str)> {
    if let Some(range) = numeric_range(key) {
        return Some(range);
    }
    (key.len() == 1 && key.bytes().all(|byte| byte.is_ascii_digit())).then_some((key, key))
}

fn normalize_keyboard_key(key: &str) -> String {
    match key {
        " " | "Spacebar" => "space".to_string(),
        "+" => "plus".to_string(),
        _ => key.to_lowercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event<'a>(key: &'a str, code: &'a str) -> KeyboardEvent<'a> {
        KeyboardEvent {
            key,
            code,
            ..KeyboardEvent::default()
        }
    }

    #[test]
    fn matches_plain_and_physical_keys() {
        assert!(matches_keyboard_shortcut(
            &event("K", "KeyK"),
            Some("k"),
            false
        ));
        // A layout where the key produces another character still matches
        // through the physical code.
        assert!(matches_keyboard_shortcut(
            &event("к", "KeyK"),
            Some("k"),
            false
        ));
        assert!(matches_keyboard_shortcut(
            &event("!", "Digit1"),
            Some("1"),
            false
        ));
        assert!(!matches_keyboard_shortcut(
            &event("j", "KeyJ"),
            Some("k"),
            false
        ));
        assert!(!matches_keyboard_shortcut(&event("k", "KeyK"), None, false));
        assert!(!matches_keyboard_shortcut(
            &event("k", "KeyK"),
            Some(""),
            false
        ));
    }

    #[test]
    fn matches_modifiers_per_platform() {
        let ctrl_k = KeyboardEvent {
            ctrl_key: true,
            ..event("k", "KeyK")
        };
        let meta_k = KeyboardEvent {
            meta_key: true,
            ..event("k", "KeyK")
        };
        // ctrl means the platform's primary modifier.
        assert!(matches_keyboard_shortcut(&ctrl_k, Some("ctrl+k"), false));
        assert!(!matches_keyboard_shortcut(&meta_k, Some("ctrl+k"), false));
        assert!(matches_keyboard_shortcut(&meta_k, Some("ctrl+k"), true));
        assert!(!matches_keyboard_shortcut(&ctrl_k, Some("ctrl+k"), true));
        // control and cmd always name the physical keys.
        assert!(matches_keyboard_shortcut(&ctrl_k, Some("control+k"), true));
        assert!(matches_keyboard_shortcut(&meta_k, Some("cmd+k"), false));
        // No modifier in the shortcut means neither may be held.
        assert!(!matches_keyboard_shortcut(&ctrl_k, Some("k"), false));
        assert!(!matches_keyboard_shortcut(&meta_k, Some("k"), false));

        let alt_k = KeyboardEvent {
            alt_key: true,
            ..event("k", "KeyK")
        };
        assert!(matches_keyboard_shortcut(&alt_k, Some("alt+k"), false));
        assert!(matches_keyboard_shortcut(&alt_k, Some("option+k"), false));
        assert!(!matches_keyboard_shortcut(&alt_k, Some("k"), false));
        assert!(!matches_keyboard_shortcut(
            &event("k", "KeyK"),
            Some("alt+k"),
            false
        ));
    }

    #[test]
    fn matches_shift_and_implicit_shift_keys() {
        let shift_k = KeyboardEvent {
            shift_key: true,
            ..event("K", "KeyK")
        };
        assert!(matches_keyboard_shortcut(&shift_k, Some("shift+k"), false));
        assert!(!matches_keyboard_shortcut(&shift_k, Some("k"), false));
        assert!(!matches_keyboard_shortcut(
            &event("k", "KeyK"),
            Some("shift+k"),
            false
        ));

        // "!" needs shift on most layouts, so the shortcut does not name it
        // and the event may or may not report it.
        let bang = KeyboardEvent {
            shift_key: true,
            ..event("!", "Digit1")
        };
        assert!(matches_keyboard_shortcut(&bang, Some("!"), false));
        assert!(matches_keyboard_shortcut(
            &event("!", "Digit1"),
            Some("!"),
            false
        ));
        // Naming shift as well still requires it.
        assert!(matches_keyboard_shortcut(&bang, Some("shift+!"), false));
        assert!(!matches_keyboard_shortcut(
            &event("!", "Digit1"),
            Some("shift+!"),
            false
        ));
        // "}" is in the implicit set too.
        let brace = KeyboardEvent {
            shift_key: true,
            ..event("}", "BracketRight")
        };
        assert!(matches_keyboard_shortcut(&brace, Some("}"), false));
    }

    #[test]
    fn matches_space_plus_and_digit_ranges() {
        assert!(matches_keyboard_shortcut(
            &event(" ", "Space"),
            Some("space"),
            false
        ));
        assert!(matches_keyboard_shortcut(
            &event("Spacebar", "Space"),
            Some("space"),
            false
        ));
        assert!(matches_keyboard_shortcut(
            &event("+", "Equal"),
            Some("plus"),
            false
        ));

        for digit in ["1", "3", "5"] {
            assert!(matches_keyboard_shortcut(
                &event(digit, "Digit1"),
                Some("1..5"),
                false
            ));
            assert!(matches_keyboard_shortcut(
                &event(digit, "Digit1"),
                Some("1-5"),
                false
            ));
        }
        assert!(!matches_keyboard_shortcut(
            &event("6", "Digit6"),
            Some("1..5"),
            false
        ));
        assert!(!matches_keyboard_shortcut(
            &event("0", "Digit0"),
            Some("1..5"),
            false
        ));
    }

    #[test]
    fn formats_events_as_shortcuts() {
        for modifier in MODIFIER_KEYS {
            assert_eq!(
                keyboard_shortcut_from_event(&event(modifier, ""), false),
                None
            );
        }
        assert_eq!(
            keyboard_shortcut_from_event(&event("k", "KeyK"), false).as_deref(),
            Some("k")
        );
        let everything = KeyboardEvent {
            ctrl_key: true,
            alt_key: true,
            shift_key: true,
            ..event("K", "KeyK")
        };
        assert_eq!(
            keyboard_shortcut_from_event(&everything, false).as_deref(),
            Some("ctrl+alt+shift+k")
        );
        // On macOS the physical control key is named, meta becomes ctrl,
        // and a lone meta elsewhere is cmd.
        assert_eq!(
            keyboard_shortcut_from_event(&everything, true).as_deref(),
            Some("control+alt+shift+k")
        );
        let meta = KeyboardEvent {
            meta_key: true,
            ..event("k", "KeyK")
        };
        assert_eq!(
            keyboard_shortcut_from_event(&meta, true).as_deref(),
            Some("ctrl+k")
        );
        assert_eq!(
            keyboard_shortcut_from_event(&meta, false).as_deref(),
            Some("cmd+k")
        );
        // Implicit-shift keys do not gain a shift part.
        let bang = KeyboardEvent {
            shift_key: true,
            ..event("!", "Digit1")
        };
        assert_eq!(
            keyboard_shortcut_from_event(&bang, false).as_deref(),
            Some("!")
        );
        assert_eq!(
            keyboard_shortcut_from_event(&event(" ", "Space"), false).as_deref(),
            Some("space")
        );
        assert_eq!(
            keyboard_shortcut_from_event(&event("+", "Equal"), false).as_deref(),
            Some("plus")
        );
    }

    #[test]
    fn overlap_and_equality_normalize_modifiers() {
        assert!(keyboard_shortcuts_overlap(
            Some("ctrl+k"),
            Some("control+k"),
            false
        ));
        assert!(keyboard_shortcuts_overlap(
            Some("ctrl+k"),
            Some("cmd+k"),
            true
        ));
        assert!(!keyboard_shortcuts_overlap(
            Some("ctrl+k"),
            Some("cmd+k"),
            false
        ));
        assert!(keyboard_shortcuts_overlap(
            Some("option+k"),
            Some("alt+k"),
            false
        ));
        // Shift is implicit for "!", so naming it changes nothing.
        assert!(keyboard_shortcuts_overlap(
            Some("shift+!"),
            Some("!"),
            false
        ));
        assert!(!keyboard_shortcuts_overlap(
            Some("shift+k"),
            Some("k"),
            false
        ));
        assert!(!keyboard_shortcuts_overlap(None, Some("k"), false));
        assert!(!keyboard_shortcuts_overlap(Some(""), Some(""), false));

        assert!(keyboard_shortcuts_equal(
            Some("ALT+K"),
            Some("option+k"),
            false
        ));
        assert!(!keyboard_shortcuts_equal(
            Some("alt+k"),
            Some("alt+j"),
            false
        ));
        assert!(keyboard_shortcuts_equal(None, None, false));
        assert!(keyboard_shortcuts_equal(Some(""), Some(""), false));
        assert!(!keyboard_shortcuts_equal(None, Some(""), false));
        assert!(!keyboard_shortcuts_equal(Some("k"), None, false));
    }

    #[test]
    fn overlap_and_equality_differ_on_digit_ranges() {
        assert!(keyboard_shortcuts_overlap(Some("1..5"), Some("3"), false));
        assert!(keyboard_shortcuts_overlap(Some("1-5"), Some("5..9"), false));
        assert!(!keyboard_shortcuts_overlap(
            Some("1..5"),
            Some("6..9"),
            false
        ));
        assert!(!keyboard_shortcuts_overlap(
            Some("ctrl+1..5"),
            Some("3"),
            false
        ));

        assert!(keyboard_shortcuts_equal(Some("1..5"), Some("1-5"), false));
        assert!(!keyboard_shortcuts_equal(Some("1..5"), Some("3"), false));
        assert!(!keyboard_shortcuts_equal(Some("1..5"), Some("1..6"), false));
    }
}
