//! Port of
//! `src/renderer/components/FtCollaboratorsPrompt/FtCollaboratorsPrompt.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the prompt and rows, the store getters
//! (`getDisableChannelLinks`, `getHideUnsubscribeButton`), the tab context,
//! routing, and the subscribe button stay with the caller, which passes
//! their values in. There is no JS unit test for this component; the tests
//! below follow the source branches.

pub const THEME: &str = "collaboratorsPrompt";
pub const TITLE_KEY: &str = "Video.Collaborators";
pub const FALLBACK_ICON: [&str; 2] = ["fas", "circle-user"];
/// The subscribe button shows no subscription count in this prompt.
pub const SUBSCRIPTION_COUNT_TEXT: &str = "";

/// Whether the prompt renders at all: `isTabPresented !== false`, so an
/// unknown tab context (`None`) still shows it.
pub fn is_shown(is_tab_presented: Option<bool>) -> bool {
    is_tab_presented != Some(false)
}

/// `enableChannelLinks`: the negation of the store's disable flag.
pub fn enable_channel_links(disable_channel_links: bool) -> bool {
    !disable_channel_links
}

/// Whether each row's subscribe button renders.
pub fn show_subscribe_button(hide_unsubscribe_button: bool) -> bool {
    !hide_unsubscribe_button
}

/// The row link component: a `RouterLink`, or a plain `div` with the
/// initial cursor when channel links are disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowComponent {
    RouterLink,
    Div,
}

pub fn row_component(enable_channel_links: bool) -> RowComponent {
    if enable_channel_links {
        RowComponent::RouterLink
    } else {
        RowComponent::Div
    }
}

/// The `initialCursor` class binding.
pub fn initial_cursor(enable_channel_links: bool) -> bool {
    !enable_channel_links
}

/// The row's channel route, `/channel/${id}`.
pub fn channel_route(channel_id: &str) -> String {
    format!("/channel/{channel_id}")
}

/// The JavaScript `\s` class, which differs slightly from Rust's
/// `char::is_whitespace` (it includes U+FEFF).
fn is_js_whitespace(ch: char) -> bool {
    matches!(
        ch,
        '\t' | '\n' | '\u{000B}' | '\u{000C}' | '\r' | ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// `splitSubtitle`: splits a subtitle such as `@handle • 10 subscribers`
/// on `/\s+•\s+/` into parts that keep their separator (as a non-breaking
/// space plus the bullet), so lines break only after it, not inside a part.
pub fn split_subtitle(subtitle: &str) -> Vec<String> {
    let chars: Vec<(usize, char)> = subtitle.char_indices().collect();
    let mut parts: Vec<&str> = Vec::new();
    let mut part_start = 0;
    let mut i = 0;
    while i < chars.len() {
        if is_js_whitespace(chars[i].1) {
            // A separator is a whitespace run, a bullet, a whitespace run.
            let mut j = i;
            while j < chars.len() && is_js_whitespace(chars[j].1) {
                j += 1;
            }
            if j < chars.len()
                && chars[j].1 == '•'
                && j + 1 < chars.len()
                && is_js_whitespace(chars[j + 1].1)
            {
                let mut k = j + 1;
                while k < chars.len() && is_js_whitespace(chars[k].1) {
                    k += 1;
                }
                parts.push(&subtitle[part_start..chars[i].0]);
                part_start = if k < chars.len() {
                    chars[k].0
                } else {
                    subtitle.len()
                };
                i = k;
                continue;
            }
            i = j;
        } else {
            i += 1;
        }
    }
    parts.push(&subtitle[part_start..]);

    let last = parts.len() - 1;
    parts
        .into_iter()
        .enumerate()
        .map(|(index, part)| {
            if index < last {
                format!("{part}\u{00A0}•")
            } else {
                part.to_owned()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_unless_tab_not_presented() {
        assert!(is_shown(None));
        assert!(is_shown(Some(true)));
        assert!(!is_shown(Some(false)));
    }

    #[test]
    fn link_and_subscribe_flags() {
        assert!(enable_channel_links(false));
        assert!(!enable_channel_links(true));
        assert!(show_subscribe_button(false));
        assert!(!show_subscribe_button(true));
        assert_eq!(row_component(true), RowComponent::RouterLink);
        assert_eq!(row_component(false), RowComponent::Div);
        assert!(!initial_cursor(true));
        assert!(initial_cursor(false));
        assert_eq!(channel_route("UC123"), "/channel/UC123");
    }

    #[test]
    fn split_subtitle_keeps_the_separator() {
        assert_eq!(
            split_subtitle("@handle • 10 subscribers"),
            ["@handle\u{00A0}•", "10 subscribers"]
        );
        assert_eq!(split_subtitle("just a name"), ["just a name"]);
        assert_eq!(split_subtitle(""), [""]);
        assert_eq!(
            split_subtitle("a • b • c"),
            ["a\u{00A0}•", "b\u{00A0}•", "c"]
        );
    }

    #[test]
    fn split_subtitle_whitespace_rules() {
        // Wider whitespace runs and other JS whitespace still separate.
        assert_eq!(split_subtitle("a  •\t b"), ["a\u{00A0}•", "b"]);
        assert_eq!(split_subtitle("a\u{00A0}•\u{3000}b"), ["a\u{00A0}•", "b"]);
        // A bullet without whitespace on both sides is not a separator.
        assert_eq!(split_subtitle("a•b"), ["a•b"]);
        assert_eq!(split_subtitle("a •b"), ["a •b"]);
        assert_eq!(split_subtitle("a• b"), ["a• b"]);
        // Leading and trailing separators leave empty parts, as JS split does.
        assert_eq!(split_subtitle(" • b"), ["\u{00A0}•", "b"]);
        assert_eq!(split_subtitle("a • "), ["a\u{00A0}•", ""]);
    }
}
