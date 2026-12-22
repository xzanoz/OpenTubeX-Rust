//! Icon links in local descriptions, ported from `parseLocalIconLink`,
//! `getFullIconLinkLabel`, and `parseLocalYouTubeLink` in
//! `src/renderer/helpers/api/local-feed-parsers.js`, with `escapeHTML`
//! inlined from `src/renderer/helpers/feed-metadata.js`.
//!
//! Caller boundary: youtubei.js text runs arrive reduced to [`IconRun`]s,
//! and the run text arrives already escaped, as the source receives it.
//! Rendering the returned anchor (marked with the icon's name in
//! `data-link-icon`, which the description draws locally) stays with the
//! caller.

/// A text run, reduced to the fields the icon-link parser reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IconRun {
    /// Whether the run carries an attachment (the icon).
    pub has_attachment: bool,
    /// The attachment image's first source URL, when it has one.
    pub image_url: Option<String>,
    pub accessibility_label: Option<String>,
}

/// The separator between the icon and the label: `•` for videos and
/// playlists, `/` for channels and social media profiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconSeparator {
    Bullet,
    Slash,
}

impl IconSeparator {
    fn as_char(self) -> char {
        match self {
            IconSeparator::Bullet => '•',
            IconSeparator::Slash => '/',
        }
    }
}

/// Escapes HTML tags to avoid XSS, in the source's replacement order.
pub fn escape_html(untrusted: &str) -> String {
    untrusted
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// JavaScript `\s` / `trim` whitespace, including the byte-order mark.
fn is_js_whitespace(character: char) -> bool {
    character.is_whitespace() || character == '\u{feff}'
}

fn trim_js(text: &str) -> &str {
    text.trim_matches(is_js_whitespace)
}

/// YouTube shows some links in descriptions as an icon followed by a short
/// label instead of their URL. Returns the anchor HTML, or `None` if the
/// run doesn't have that shape.
pub fn parse_local_icon_link(
    run: &IconRun,
    text: &str,
    url: &str,
    separator: IconSeparator,
) -> Option<String> {
    if !run.has_attachment {
        return None;
    }
    let rest = text.trim_start_matches(is_js_whitespace);
    let label = trim_js(rest.strip_prefix(separator.as_char())?);
    if label.is_empty() {
        return None;
    }
    let image_url = run.image_url.as_deref().unwrap_or("");
    let icon = social_media_icon(image_url).unwrap_or_else(|| {
        if image_url.contains("/yt_favicon") {
            "youtube"
        } else {
            "link"
        }
    });
    Some(format!(
        "<a href=\"{}\" data-link-icon=\"{icon}\">{}</a>",
        escape_html(url),
        get_full_icon_link_label(label, run.accessibility_label.as_deref())
    ))
}

/// The icon name in a `/social_media/<name>_` image URL, the first match
/// of the source's `/\/social_media\/([a-z\d]+)_/`.
fn social_media_icon(image_url: &str) -> Option<&str> {
    let mut search_from = 0;
    while let Some(found) = image_url[search_from..].find("/social_media/") {
        let name_start = search_from + found + "/social_media/".len();
        let name: &str = &image_url[name_start..];
        let name_len = name
            .char_indices()
            .take_while(|(_, character)| {
                character.is_ascii_lowercase() || character.is_ascii_digit()
            })
            .map(|(index, character)| index + character.len_utf8())
            .last()
            .unwrap_or(0);
        if name_len > 0 && name[name_len..].starts_with('_') {
            return Some(&name[..name_len]);
        }
        search_from = name_start;
    }
    None
}

/// YouTube cuts long labels off with `...`, but keeps the whole text in the
/// run's accessibility label, e.g. `YouTube Channel Link: Full video title`.
/// Returns the escaped full label, or the visible one if the accessibility
/// label doesn't continue it.
pub fn get_full_icon_link_label(label: &str, accessibility_label: Option<&str>) -> String {
    let Some(visible_start) = visible_start(label) else {
        return label.to_owned();
    };
    let Some(accessibility_label) = accessibility_label.filter(|text| !text.is_empty()) else {
        return label.to_owned();
    };

    // The visible label separates words with non-breaking spaces, the
    // accessibility label with normal ones.
    let full_label = normalize_spaces(&escape_html(accessibility_label));
    let normalized_start = normalize_spaces(visible_start);
    // The title follows the label's description, e.g. `YouTube Channel
    // Link: `, so skip matches inside the description.
    if let Some(title_start) = full_label.find(&format!(": {normalized_start}")) {
        return trim_js(&full_label[title_start + 2..]).to_owned();
    }
    if full_label.starts_with(&normalized_start) {
        trim_js(&full_label).to_owned()
    } else {
        label.to_owned()
    }
}

/// The `^(.+?)\s*(?:\.\.\.|…)$` capture: the shortest non-empty prefix
/// after which only whitespace and an ellipsis remain.
fn visible_start(label: &str) -> Option<&str> {
    label.char_indices().skip(1).find_map(|(index, _)| {
        let (prefix, suffix) = label.split_at(index);
        let suffix = suffix.trim_start_matches(is_js_whitespace);
        (suffix == "..." || suffix == "…").then_some(prefix)
    })
}

fn normalize_spaces(text: &str) -> String {
    let mut normalized = String::with_capacity(text.len());
    let mut in_whitespace = false;
    for character in text.chars() {
        if is_js_whitespace(character) {
            if !in_whitespace {
                normalized.push(' ');
            }
            in_whitespace = true;
        } else {
            normalized.push(character);
            in_whitespace = false;
        }
    }
    normalized
}

/// A YouTube link run: its icon anchor when it has that shape, else the
/// plain URL.
pub fn parse_local_youtube_link(run: &IconRun, text: &str, endpoint_url: &str) -> String {
    let url = format!("https://www.youtube.com{endpoint_url}");
    parse_local_icon_link(run, text, &url, IconSeparator::Bullet).unwrap_or(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(image_url: Option<&str>, accessibility_label: Option<&str>) -> IconRun {
        IconRun {
            has_attachment: true,
            image_url: image_url.map(str::to_owned),
            accessibility_label: accessibility_label.map(str::to_owned),
        }
    }

    #[test]
    fn bullet_label_becomes_a_youtube_icon_anchor() {
        let anchor = parse_local_icon_link(
            &run(Some("https://i.ytimg.com/yt_favicon.png"), None),
            "   • Title  ",
            "https://www.youtube.com/watch?v=abc&x=1",
            IconSeparator::Bullet,
        );
        assert_eq!(
            anchor.as_deref(),
            Some(
                "<a href=\"https://www.youtube.com/watch?v=abc&amp;x=1\" \
                 data-link-icon=\"youtube\">Title</a>"
            )
        );
    }

    #[test]
    fn slash_label_and_social_media_icon() {
        let anchor = parse_local_icon_link(
            &run(
                Some("https://yt3.ggpht.com/social_media/instagram_64.png"),
                None,
            ),
            "/ name",
            "https://example.com/name",
            IconSeparator::Slash,
        );
        assert_eq!(
            anchor.as_deref(),
            Some("<a href=\"https://example.com/name\" data-link-icon=\"instagram\">name</a>")
        );
    }

    #[test]
    fn unknown_icon_falls_back_to_link() {
        for image_url in [None, Some("https://example.com/other.png")] {
            let anchor = parse_local_icon_link(
                &run(image_url, None),
                "• Title",
                "https://example.com",
                IconSeparator::Bullet,
            );
            assert!(anchor.unwrap().contains("data-link-icon=\"link\""));
        }
        // A social-media path whose name is not followed by `_` is no match.
        let anchor = parse_local_icon_link(
            &run(Some("https://example.com/social_media/instagram.png"), None),
            "• Title",
            "https://example.com",
            IconSeparator::Bullet,
        );
        assert!(anchor.unwrap().contains("data-link-icon=\"link\""));
    }

    #[test]
    fn runs_without_the_icon_shape_are_no_link() {
        let mut no_attachment = run(None, None);
        no_attachment.has_attachment = false;
        assert_eq!(
            parse_local_icon_link(&no_attachment, "• Title", "u", IconSeparator::Bullet),
            None
        );
        // Wrong separator, and a separator with no label after it.
        assert_eq!(
            parse_local_icon_link(&run(None, None), "/ name", "u", IconSeparator::Bullet),
            None
        );
        assert_eq!(
            parse_local_icon_link(&run(None, None), "•   ", "u", IconSeparator::Bullet),
            None
        );
        assert_eq!(
            parse_local_icon_link(&run(None, None), "Title", "u", IconSeparator::Bullet),
            None
        );
    }

    #[test]
    fn truncated_label_recovers_the_full_title() {
        let anchor = parse_local_icon_link(
            &run(
                Some("https://i.ytimg.com/yt_favicon.png"),
                Some("YouTube Channel Link: A very long title here"),
            ),
            "• A very long...",
            "https://www.youtube.com/watch?v=abc",
            IconSeparator::Bullet,
        );
        assert!(anchor.unwrap().ends_with(">A very long title here</a>"));

        // The ellipsis character, and non-breaking spaces in the visible label.
        assert_eq!(
            get_full_icon_link_label("A\u{a0}very\u{a0}long…", Some("A very long title")),
            "A very long title"
        );
        // The full label is escaped before it is used.
        assert_eq!(
            get_full_icon_link_label("A &lt;b&gt;...", Some("A <b> & more")),
            "A &lt;b&gt; &amp; more"
        );
    }

    #[test]
    fn label_kept_when_accessibility_does_not_continue_it() {
        assert_eq!(
            get_full_icon_link_label("Whole title", Some("Other")),
            "Whole title"
        );
        assert_eq!(
            get_full_icon_link_label("Cut off...", Some("Unrelated")),
            "Cut off..."
        );
        assert_eq!(get_full_icon_link_label("Cut off...", None), "Cut off...");
        assert_eq!(
            get_full_icon_link_label("Cut off...", Some("")),
            "Cut off..."
        );
        // A match inside the description is skipped for the title after it.
        assert_eq!(
            get_full_icon_link_label("Link...", Some("Link: Link and more")),
            "Link and more"
        );
    }

    #[test]
    fn youtube_link_falls_back_to_the_plain_url() {
        let mut no_attachment = run(None, None);
        no_attachment.has_attachment = false;
        assert_eq!(
            parse_local_youtube_link(&no_attachment, "• Title", "/watch?v=abc"),
            "https://www.youtube.com/watch?v=abc"
        );
        let anchor = parse_local_youtube_link(&run(None, None), "• Title", "/watch?v=abc");
        assert!(anchor.starts_with("<a href=\"https://www.youtube.com/watch?v=abc\""));
    }

    #[test]
    fn escape_html_replaces_in_order() {
        assert_eq!(
            escape_html("<a href=\"x\">&'</a>"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&apos;&lt;/a&gt;"
        );
    }
}
