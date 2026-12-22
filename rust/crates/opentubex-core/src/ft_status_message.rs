//! Port of `src/renderer/components/FtStatusMessage/FtStatusMessage.vue`
//! (pure logic).
//!
//! Caller boundary: rendering (`FtCard` or a plain `div`, the icon,
//! the actions slot), the Vue lifecycle hooks, and scheduling the
//! `queueMicrotask` that forgets a removed message stay with the
//! caller. This module owns the tone validator, the long-message
//! threshold, the content identity string, whether the actions row
//! renders, and the removed-message memory that suppresses a repeated
//! entrance animation. There is no JS unit test for this component;
//! the tests below follow the source branches.

pub const DEFAULT_DESCRIPTION: &str = "";
pub const DEFAULT_ROLE: &str = "";
pub const DEFAULT_ICON: [&str; 2] = ["fas", "circle-exclamation"];
pub const DEFAULT_TONE: &str = "error";
pub const DEFAULT_CARD: bool = false;
pub const DEFAULT_SMALL: bool = false;
pub const DEFAULT_COMPACT: bool = false;

/// `error` for failures; `neutral` for empty states and content that
/// is missing, restricted, or unsupported, which retrying does not
/// fix.
pub const TONES: [&str; 2] = ["error", "neutral"];

/// The `tone` prop validator.
pub fn is_valid_tone(value: &str) -> bool {
    TONES.contains(&value)
}

/// Which element wraps the message: its own card for states that
/// replace a whole page, a plain `div` otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusRoot {
    Card,
    Div,
}

pub fn status_root(card: bool) -> StatusRoot {
    if card {
        StatusRoot::Card
    } else {
        StatusRoot::Div
    }
}

/// The root classes: the tone class plus whichever of the boolean
/// flags are set, in template order.
pub fn root_classes(
    tone: &str,
    compact: bool,
    small: bool,
    card: bool,
    skips_entrance: bool,
) -> Vec<String> {
    let mut classes = vec!["statusMessage".to_string(), format!("tone-{tone}")];
    if compact {
        classes.push("compact".to_string());
    }
    if small {
        classes.push("small".to_string());
    }
    if card {
        classes.push("statusMessageCard".to_string());
    }
    if skips_entrance {
        classes.push("skipsEntrance".to_string());
    }
    classes
}

/// Longer than a headline, such as a message that explains what to do.
/// JS `length` counts UTF-16 code units, so an astral character
/// counts twice, as it does here.
pub fn is_long_message(message: &str) -> bool {
    message.encode_utf16().count() > 80
}

/// The description paragraph renders only when non-empty.
pub fn shows_description(description: &str) -> bool {
    !description.is_empty()
}

/// The live-region `role` attribute: an empty role omits it
/// (`role || undefined`).
pub fn role_attr(role: &str) -> Option<&str> {
    if role.is_empty() {
        None
    } else {
        Some(role)
    }
}

/// Whether the actions row renders. Actions behind a false `v-if`
/// leave only a comment vnode, which needs no row; `None` is a
/// missing default slot. Each entry says whether that vnode is a
/// comment.
pub fn has_actions(slot_vnodes_are_comments: Option<&[bool]>) -> bool {
    match slot_vnodes_are_comments {
        Some(vnodes) => vnodes.iter().any(|is_comment| !is_comment),
        None => false,
    }
}

fn push_json_string(out: &mut String, value: &str) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
}

/// What the message shows, to recognize the same message in another
/// component: `JSON.stringify([message, description, icon, tone, card,
/// compact, small])`.
pub fn content_key(
    message: &str,
    description: &str,
    icon: &[&str],
    tone: &str,
    card: bool,
    compact: bool,
    small: bool,
) -> String {
    let mut out = String::from("[");
    push_json_string(&mut out, message);
    out.push(',');
    push_json_string(&mut out, description);
    out.push_str(",[");
    for (index, part) in icon.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        push_json_string(&mut out, part);
    }
    out.push_str("],");
    push_json_string(&mut out, tone);
    out.push_str(&format!(",{card},{compact},{small}]"));
    out
}

/// The message the current render removed. A replacement with the
/// same content, mounted in the same render, skips its entrance
/// animation instead of entering again; the memory is forgotten at
/// the end of that render (the caller's microtask).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemovedMessage {
    remembered: Option<(String, u64)>,
    next_token: u64,
}

impl RemovedMessage {
    pub fn new() -> Self {
        Self::default()
    }

    /// `replacesRemovedMessage`: whether the remembered removed
    /// message has this exact content.
    pub fn replaces(&self, content: &str) -> bool {
        matches!(&self.remembered, Some((remembered, _)) if remembered == content)
    }

    /// `rememberRemovedMessage` on unmount/deactivate. Returns the
    /// token the caller's microtask passes to [`Self::forget_if_current`],
    /// mirroring the original's identity check on the remembered
    /// object.
    pub fn remember(&mut self, content: String) -> u64 {
        self.next_token += 1;
        let token = self.next_token;
        self.remembered = Some((content, token));
        token
    }

    /// The microtask at the end of the render that removed the
    /// message: forget it unless a newer removal replaced it.
    pub fn forget_if_current(&mut self, token: u64) {
        if matches!(&self.remembered, Some((_, current)) if *current == token) {
            self.remembered = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tone_validator_and_root_element() {
        assert!(is_valid_tone("error"));
        assert!(is_valid_tone("neutral"));
        assert!(!is_valid_tone("warning"));
        assert_eq!(status_root(true), StatusRoot::Card);
        assert_eq!(status_root(false), StatusRoot::Div);
    }

    #[test]
    fn root_classes_compose_in_order() {
        assert_eq!(
            root_classes("error", false, false, false, false),
            ["statusMessage", "tone-error"]
        );
        assert_eq!(
            root_classes("neutral", true, true, true, true),
            [
                "statusMessage",
                "tone-neutral",
                "compact",
                "small",
                "statusMessageCard",
                "skipsEntrance"
            ]
        );
    }

    #[test]
    fn long_message_threshold_counts_utf16_units() {
        assert!(!is_long_message(&"a".repeat(80)));
        assert!(is_long_message(&"a".repeat(81)));
        // An astral character is two UTF-16 units, as in JS.
        assert!(is_long_message(&format!("{}😀", "a".repeat(79))));
        assert!(!is_long_message(""));
    }

    #[test]
    fn description_and_role_visibility() {
        assert!(!shows_description(""));
        assert!(shows_description("details"));
        assert_eq!(role_attr(""), None);
        assert_eq!(role_attr("alert"), Some("alert"));
    }

    #[test]
    fn actions_row_needs_a_non_comment_vnode() {
        assert!(!has_actions(None));
        assert!(!has_actions(Some(&[])));
        assert!(!has_actions(Some(&[true, true])));
        assert!(has_actions(Some(&[true, false])));
    }

    #[test]
    fn content_key_matches_json_stringify() {
        assert_eq!(
            content_key(
                "No results",
                "",
                &DEFAULT_ICON,
                "neutral",
                false,
                false,
                false
            ),
            r#"["No results","",["fas","circle-exclamation"],"neutral",false,false,false]"#
        );
        assert_eq!(
            content_key(
                "Say \"hi\"\n",
                "a\\b",
                &["fas", "x"],
                "error",
                true,
                true,
                true
            ),
            r#"["Say \"hi\"\n","a\\b",["fas","x"],"error",true,true,true]"#
        );
        // Distinct content gives a distinct key.
        assert_ne!(
            content_key("A", "", &DEFAULT_ICON, "error", false, false, false),
            content_key("A", "", &DEFAULT_ICON, "error", true, false, false)
        );
    }

    #[test]
    fn removed_message_suppresses_same_content_until_forgotten() {
        let mut removed = RemovedMessage::new();
        assert!(!removed.replaces("same"));
        let token = removed.remember("same".to_string());
        assert!(removed.replaces("same"));
        assert!(!removed.replaces("other"));
        removed.forget_if_current(token);
        assert!(!removed.replaces("same"));
    }

    #[test]
    fn newer_removal_survives_older_microtask() {
        let mut removed = RemovedMessage::new();
        let first = removed.remember("first".to_string());
        let second = removed.remember("second".to_string());
        removed.forget_if_current(first);
        assert!(removed.replaces("second"));
        removed.forget_if_current(second);
        assert!(!removed.replaces("second"));
    }
}
