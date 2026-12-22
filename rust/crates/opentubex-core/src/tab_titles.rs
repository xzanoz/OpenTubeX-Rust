//! Port of `src/renderer/helpers/tabTitles.js`. The JS tests that import
//! it (`tests/unit/post-loading.test.mjs`,
//! `tests/unit/navigation-playback.test.mjs`) exercise the views that
//! consume it rather than these functions directly, so the tests below
//! cover the branches of the source functions.
//!
//! Caller boundary: for [`with_tab_title`] the caller owns the route
//! location object. `Some(title)` means the source returns a copy of the
//! location whose state carries `tabTitle: title` alongside the existing
//! state fields; `None` means it returns the location unchanged.

/// The title of a community post's tab, also used while the tab stays
/// unloaded. An empty or missing author leaves the bare title, matching
/// the source's truthiness check.
pub fn get_post_tab_title(author: Option<&str>) -> String {
    match author {
        Some(author) if !author.is_empty() => format!("Community Post | {author}"),
        _ => "Community Post".to_string(),
    }
}

/// Whether a route location's tab should show the page's title while the
/// page loads instead of its route, and the title to show: the title
/// itself, untrimmed, when it is a string with non-whitespace content.
pub fn with_tab_title(title: Option<&str>) -> Option<&str> {
    title.filter(|title| title.chars().any(|c| !is_js_whitespace(c)))
}

/// The characters JavaScript's `String.prototype.trim` removes, which
/// differ slightly from Rust's `char::is_whitespace` (notably U+FEFF).
fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn post_title_names_the_author_when_present() {
        assert_eq!(
            get_post_tab_title(Some("Some Channel")),
            "Community Post | Some Channel"
        );
        // Whitespace is truthy in the source, so it is kept as the author.
        assert_eq!(get_post_tab_title(Some(" ")), "Community Post |  ");
    }

    #[test]
    fn post_title_is_bare_without_an_author() {
        assert_eq!(get_post_tab_title(None), "Community Post");
        assert_eq!(get_post_tab_title(Some("")), "Community Post");
    }

    #[test]
    fn real_title_is_carried_untrimmed() {
        assert_eq!(with_tab_title(Some("Some video")), Some("Some video"));
        assert_eq!(
            with_tab_title(Some("  Some video  ")),
            Some("  Some video  ")
        );
    }

    #[test]
    fn missing_or_blank_title_leaves_the_location_unchanged() {
        assert_eq!(with_tab_title(None), None);
        assert_eq!(with_tab_title(Some("")), None);
        assert_eq!(with_tab_title(Some("  \t\n")), None);
        assert_eq!(with_tab_title(Some("\u{FEFF}\u{00A0}")), None);
    }
}
