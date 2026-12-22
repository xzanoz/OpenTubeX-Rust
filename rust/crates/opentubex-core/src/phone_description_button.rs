//! Port of the pure logic of
//! `src/renderer/components/PhoneDescriptionButton/PhoneDescriptionButton.vue`:
//! which description source wins, the excerpt text, the summary chips, the
//! button's visibility and its `aria-describedby` value.
//!
//! Caller boundary: the caller owns the DOM. It puts the chosen source into
//! an inert `<template>`, pads `br, p, div, li` elements with spaces, and
//! hands this module the resulting `textContent` plus whether the template
//! held an `<img>`. It also localizes the Music/Games/Tags chip labels and
//! formats chip counts. Vue props with defaults map to empty slices, empty
//! strings and `None` here.

/// Classes always on the button element.
pub const BUTTON_CLASSES: &str = "phonePanelButton phonePanelCard phoneDescriptionButton";

/// The button opens a dialog panel.
pub const ARIA_HAS_POPUP: &str = "dialog";

/// i18n key for the heading and the button's `aria-label`.
pub const TITLE_KEY: &str = "Description.Title";

/// Icon beside the heading.
pub const TITLE_ICON: [&str; 2] = ["fas", "file-lines"];

/// Icon after the heading.
pub const EXPAND_ICON: [&str; 2] = ["fas", "angle-down"];

/// Excerpt cap in code points: longer than two lines on any phone, but it
/// keeps the button's accessible description short.
pub const EXCERPT_LENGTH: usize = 300;

/// The markup the excerpt is read from: the escaped HTML (Invidious) is
/// preferred, since `description` is plain text there. Without it,
/// `description` can hold markup. Empty strings are falsy in the original,
/// so they fall through, ending at the empty string.
pub fn description_source<'a>(description_html: &'a str, description: &'a str) -> &'a str {
    if !description_html.is_empty() {
        description_html
    } else {
        description
    }
}

/// The JavaScript `\s` class: WhiteSpace plus LineTerminator. This differs
/// from Rust's `char::is_whitespace`, which adds U+0085 and drops U+FEFF.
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

/// `textContent.replaceAll(/\s+/g, ' ').trim()`, then the first
/// [`EXCERPT_LENGTH`] code points (`Array.from(text).slice(0, 300)`), so a
/// character outside the BMP counts once and is never split.
pub fn excerpt(text_content: &str) -> String {
    let mut collapsed = String::with_capacity(text_content.len());
    let mut pending_space = false;
    for c in text_content.chars() {
        if is_js_whitespace(c) {
            pending_space = !collapsed.is_empty();
        } else {
            if pending_space {
                collapsed.push(' ');
                pending_space = false;
            }
            collapsed.push(c);
        }
    }
    collapsed.chars().take(EXCERPT_LENGTH).collect()
}

/// One summary chip under the heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    pub key: String,
    /// Icon name; the template prefixes it with `fas`.
    pub icon: &'static str,
    pub label: String,
    /// `None` where the original chip has no `count` field.
    pub count: Option<usize>,
}

impl Chip {
    /// The count badge renders under `v-if="chip.count"`, so a count of
    /// zero (an empty section) shows no badge.
    pub fn displayed_count(&self) -> Option<usize> {
        self.count.filter(|count| *count > 0)
    }
}

/// A description section, such as a podcast or course. `playlist_ids` holds
/// each item's `playlistId`; `None` is a missing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Section<'a> {
    pub title: &'a str,
    pub playlist_ids: &'a [Option<&'a str>],
}

/// Localized chip labels, from `t('Description.Music')` and friends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChipLabels<'a> {
    pub music: &'a str,
    pub games: &'a str,
    pub tags: &'a str,
}

/// The `chips` computed: unique content-disclosure labels first, then
/// music, games, one chip per section, then tags. A disclosure label that
/// is `None` or empty is dropped by `filter(Boolean)` before the `Set`
/// de-duplicates, keeping first-seen order.
pub fn chips(
    disclosure_labels: &[Option<&str>],
    music_track_count: usize,
    game_count: usize,
    sections: &[Section<'_>],
    tag_count: usize,
    labels: ChipLabels<'_>,
) -> Vec<Chip> {
    let mut result: Vec<Chip> = Vec::new();
    for label in disclosure_labels.iter().flatten() {
        if label.is_empty() || result.iter().any(|chip| chip.label == *label) {
            continue;
        }
        result.push(Chip {
            key: format!("disclosure-{label}"),
            icon: "circle-info",
            label: (*label).to_owned(),
            count: None,
        });
    }
    if music_track_count > 0 {
        result.push(Chip {
            key: "music".to_owned(),
            icon: "music",
            label: labels.music.to_owned(),
            count: Some(music_track_count),
        });
    }
    if game_count > 0 {
        result.push(Chip {
            key: "games".to_owned(),
            icon: "gamepad",
            label: labels.games.to_owned(),
            count: Some(game_count),
        });
    }
    for (index, section) in sections.iter().enumerate() {
        // A podcast or course section lists only the one item the video is
        // part of, so it carries no count; other sections count their items.
        let is_playlist_section = section
            .playlist_ids
            .iter()
            .flatten()
            .any(|playlist_id| !playlist_id.is_empty());
        result.push(Chip {
            key: format!("section-{index}"),
            icon: if is_playlist_section {
                "podcast"
            } else {
                "users"
            },
            label: section.title.to_owned(),
            count: if is_playlist_section {
                None
            } else {
                Some(section.playlist_ids.len())
            },
        });
    }
    if tag_count > 0 {
        result.push(Chip {
            key: "tags".to_owned(),
            icon: "hashtag",
            label: labels.tags.to_owned(),
            count: Some(tag_count),
        });
    }
    result
}

/// The button's `v-if`: an excerpt, description images (a description of
/// only custom emoji images has no text, but the sheet still shows it),
/// chips, or a license. An empty license string is falsy and does not
/// count, matching the prop default of `null`.
pub fn is_visible(
    excerpt: &str,
    has_images: bool,
    chip_count: usize,
    license: Option<&str>,
) -> bool {
    !excerpt.is_empty()
        || has_images
        || chip_count > 0
        || license.is_some_and(|license| !license.is_empty())
}

/// The `describedBy` computed: the excerpt and chips element ids that
/// exist, space-joined, or `None` when neither does (the original's
/// `|| null`).
pub fn described_by(id: &str, excerpt: &str, chip_count: usize) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if !excerpt.is_empty() {
        parts.push(format!("{id}-excerpt"));
    }
    if chip_count > 0 {
        parts.push(format!("{id}-chips"));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LABELS: ChipLabels<'static> = ChipLabels {
        music: "Music",
        games: "Games",
        tags: "Tags",
    };

    #[test]
    fn html_source_wins_and_empty_falls_through() {
        assert_eq!(description_source("<p>hi</p>", "hi"), "<p>hi</p>");
        assert_eq!(description_source("", "hi"), "hi");
        assert_eq!(description_source("", ""), "");
    }

    #[test]
    fn excerpt_collapses_whitespace_and_trims() {
        assert_eq!(excerpt("  a \n\t b\r\n c  "), "a b c");
        assert_eq!(excerpt(""), "");
        assert_eq!(excerpt(" \u{00A0}\u{3000} "), "");
    }

    #[test]
    fn excerpt_uses_js_whitespace_not_rust_whitespace() {
        // U+FEFF is JavaScript \s but not Rust whitespace.
        assert_eq!(excerpt("a\u{FEFF}b"), "a b");
        // U+0085 is Rust whitespace but not JavaScript \s.
        assert_eq!(excerpt("a\u{0085}b"), "a\u{0085}b");
    }

    #[test]
    fn excerpt_caps_at_300_code_points() {
        let text = "é".repeat(301);
        assert_eq!(excerpt(&text).chars().count(), 300);
        // Astral characters count once and stay whole.
        let text = "\u{1F600}".repeat(301);
        let result = excerpt(&text);
        assert_eq!(result.chars().count(), 300);
        assert!(result.ends_with('\u{1F600}'));
        assert_eq!(excerpt(&"a".repeat(300)).len(), 300);
    }

    #[test]
    fn disclosure_chips_dedupe_and_drop_empty() {
        let result = chips(
            &[
                Some("Paid promotion"),
                None,
                Some(""),
                Some("Paid promotion"),
            ],
            0,
            0,
            &[],
            0,
            LABELS,
        );
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].key, "disclosure-Paid promotion");
        assert_eq!(result[0].icon, "circle-info");
        assert_eq!(result[0].count, None);
    }

    #[test]
    fn chip_order_and_counts() {
        let sections = [Section {
            title: "Cast",
            playlist_ids: &[None, None],
        }];
        let result = chips(&[], 3, 2, &sections, 5, LABELS);
        let keys: Vec<&str> = result.iter().map(|chip| chip.key.as_str()).collect();
        assert_eq!(keys, ["music", "games", "section-0", "tags"]);
        assert_eq!(result[0].displayed_count(), Some(3));
        assert_eq!(result[2].icon, "users");
        assert_eq!(result[2].displayed_count(), Some(2));
    }

    #[test]
    fn playlist_section_chip_has_no_count() {
        let sections = [
            Section {
                title: "Course",
                playlist_ids: &[None, Some("PL1")],
            },
            Section {
                title: "Empty",
                playlist_ids: &[],
            },
            Section {
                title: "Blank ids",
                playlist_ids: &[Some("")],
            },
        ];
        let result = chips(&[], 0, 0, &sections, 0, LABELS);
        assert_eq!(result[0].icon, "podcast");
        assert_eq!(result[0].count, None);
        // An empty section still chips, with a zero count the badge hides.
        assert_eq!(result[1].count, Some(0));
        assert_eq!(result[1].displayed_count(), None);
        // An empty playlistId is falsy, so this is not a playlist section.
        assert_eq!(result[2].icon, "users");
        assert_eq!(result[2].count, Some(1));
    }

    #[test]
    fn no_chips_when_everything_empty() {
        assert!(chips(&[], 0, 0, &[], 0, LABELS).is_empty());
    }

    #[test]
    fn visibility_rules() {
        assert!(is_visible("text", false, 0, None));
        assert!(is_visible("", true, 0, None));
        assert!(is_visible("", false, 1, None));
        assert!(is_visible("", false, 0, Some("CC BY")));
        assert!(!is_visible("", false, 0, None));
        assert!(!is_visible("", false, 0, Some("")));
    }

    #[test]
    fn described_by_joins_existing_ids() {
        assert_eq!(
            described_by("v1", "text", 2).as_deref(),
            Some("v1-excerpt v1-chips")
        );
        assert_eq!(described_by("v1", "text", 0).as_deref(), Some("v1-excerpt"));
        assert_eq!(described_by("v1", "", 1).as_deref(), Some("v1-chips"));
        assert_eq!(described_by("v1", "", 0), None);
    }
}
