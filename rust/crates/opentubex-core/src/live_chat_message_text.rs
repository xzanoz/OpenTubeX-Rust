//! Port of `parseLiveChatMessage`, `parseLiveChatComment`,
//! `parseLiveChatSuperChat`, `getLiveChatTranslationText` and
//! `isLiveChatAuthorVerified` in
//! `src/renderer/components/WatchVideoLiveChat/WatchVideoLiveChat.vue`, with
//! the `parseLocalTextRuns` slice of
//! `src/renderer/helpers/api/local-feed-parsers.js` they rely on. Tests
//! mirror `tests/unit/live-chat-message-text.test.mjs`.
//!
//! Caller boundary: youtubei.js nodes arrive reduced to [`TextRun`] /
//! [`LiveChatAuthor`] structs, Autolinker is the `autolink` closure, and
//! timestamp formatting and the Super Chat color class are caller-supplied.
//! DOM rendering of the resulting HTML stays with the caller.

/// An endpoint attached to a text run, reduced to the fields the original
/// reads from `run.endpoint.metadata` and `run.endpoint.payload`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunEndpoint {
    /// e.g. `WEB_PAGE_TYPE_WATCH`, `WEB_PAGE_TYPE_CHANNEL`.
    pub page_type: String,
    /// The endpoint's URL path, e.g. `/watch?v=...`.
    pub url: String,
    /// Channel ID for channel endpoints.
    pub browse_id: Option<String>,
}

/// One run of a live-chat message. An emoji run carries its image instead of
/// endpoint/formatting data, like youtubei.js' `EmojiRun`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextRun {
    pub text: String,
    pub emoji: Option<EmojiRun>,
    pub endpoint: Option<RunEndpoint>,
    pub bold: bool,
    pub italics: bool,
    pub strikethrough: bool,
    /// Icon attachment image URL, for icon links.
    pub attachment_image_url: Option<String>,
    pub accessibility_label: Option<String>,
}

impl TextRun {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            emoji: None,
            endpoint: None,
            bold: false,
            italics: false,
            strikethrough: false,
            attachment_image_url: None,
            accessibility_label: None,
        }
    }
}

/// An emoji run's image and alt text, already resolved by the caller from
/// the emoji's shortcuts/search terms. An empty `image_url` is dropped, like
/// a removed channel emoji with no image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiRun {
    pub image_url: String,
    pub alt_text: String,
}

/// A live-chat message: either text runs, or simple text with no runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveChatMessage {
    pub runs: Option<Vec<TextRun>>,
    pub text: Option<String>,
}

impl LiveChatMessage {
    pub fn simple_text(text: impl Into<String>) -> Self {
        Self {
            runs: None,
            text: Some(text.into()),
        }
    }

    pub fn runs(runs: Vec<TextRun>) -> Self {
        Self {
            runs: Some(runs),
            text: None,
        }
    }
}

/// An author badge, reduced to its icon type and member thumbnail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorBadge {
    /// e.g. `VERIFIED`; `None` for a badge without an icon.
    pub icon_type: Option<String>,
    /// Member badge thumbnail URL, when the badge carries one.
    pub custom_thumbnail_url: Option<String>,
    pub tooltip: Option<String>,
}

/// A live-chat author, reduced to the fields the original reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveChatAuthor {
    pub id: String,
    pub name: String,
    pub thumbnail_urls: Vec<String>,
    pub badges: Vec<AuthorBadge>,
    pub is_moderator: bool,
}

/// A parsed comment ready to render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedLiveChatComment {
    pub id: String,
    pub timestamp_text: String,
    pub message: String,
    pub translation_text: String,
    pub translatable: bool,
    pub author: ParsedLiveChatAuthor,
    pub badge: Option<ParsedBadge>,
    pub super_chat: Option<ParsedSuperChat>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedLiveChatAuthor {
    pub id: String,
    pub name: String,
    pub thumbnail_url: String,
    pub is_owner: bool,
    pub is_moderator: bool,
    pub is_verified: bool,
    pub is_member: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedBadge {
    pub url: Option<String>,
    pub tooltip: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSuperChat {
    pub amount: String,
    pub color_class: String,
}

/// Escapes HTML tags to avoid XSS, like `escapeHTML` in feed-metadata.
pub fn escape_html(untrusted: &str) -> String {
    untrusted
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Whether Autolinker could find a URL, email or phone number in `text`:
/// one of `.@:+`, or at least seven digits in any grouping.
pub fn might_contain_autolink(text: &str) -> bool {
    if text.contains(['.', '@', ':', '+']) {
        return true;
    }
    text.chars().filter(|c| c.is_ascii_digit()).count() >= 7
}

/// Live chat marks verified authors with a `VERIFIED` icon badge instead of
/// a badge style.
pub fn is_live_chat_author_verified(author: &LiveChatAuthor) -> bool {
    author
        .badges
        .iter()
        .any(|badge| badge.icon_type.as_deref() == Some("VERIFIED"))
}

/// The words of a message, without its emoji, to translate.
pub fn get_live_chat_translation_text(message: &LiveChatMessage) -> String {
    let Some(runs) = &message.runs else {
        return message.text.clone().unwrap_or_default();
    };
    let joined: String = runs
        .iter()
        .map(|run| {
            if run.emoji.is_some() {
                " "
            } else {
                run.text.as_str()
            }
        })
        .collect();
    joined.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Renders a message to HTML, autolinking it when a run could contain a
/// link. Endpoint runs can produce URLs even when their label has no
/// punctuation; Autolinker is skipped only when no run has an endpoint or
/// linkable characters.
pub fn parse_live_chat_message(
    message: &LiveChatMessage,
    autolink: impl Fn(&str) -> String,
) -> String {
    let fallback;
    let runs: &[TextRun] = match &message.runs {
        Some(runs) => runs,
        None => {
            fallback = vec![TextRun::text(message.text.clone().unwrap_or_default())];
            &fallback
        }
    };
    let html = parse_local_text_runs(runs, 20, false);
    let might_have_link = runs.iter().any(|run| {
        run.endpoint.is_some() || (run.emoji.is_none() && might_contain_autolink(&run.text))
    });
    if might_have_link {
        autolink(&html)
    } else {
        html
    }
}

/// The `parseLocalTextRuns` slice live chat uses. With
/// `loose_channel_name_detection`, a channel endpoint run whose label is a
/// channel name (not a handle) still links to the channel.
pub fn parse_local_text_runs(
    runs: &[TextRun],
    emoji_size: u32,
    loose_channel_name_detection: bool,
) -> String {
    let mut parsed = String::new();
    for run in runs {
        // May contain HTML, so escape it; unwanted HTML is not rendered.
        let text = escape_html(&run.text);
        if let Some(emoji) = &run.emoji {
            if !emoji.image_url.is_empty() {
                parsed.push_str(&format!(
                    "<img src=\"{}\" alt=\"{}\" width=\"{emoji_size}\" height=\"{emoji_size}\" loading=\"lazy\" style=\"vertical-align: middle\">",
                    emoji.image_url, emoji.alt_text
                ));
            }
            continue;
        }
        let Some(endpoint) = &run.endpoint else {
            let mut formatted = text;
            if run.bold {
                formatted = format!("<b>{formatted}</b>");
            }
            if run.italics {
                formatted = format!("<i>{formatted}</i>");
            }
            if run.strikethrough {
                formatted = format!("<s>{formatted}</s>");
            }
            parsed.push_str(&formatted);
            continue;
        };
        match endpoint.page_type.as_str() {
            "WEB_PAGE_TYPE_WATCH" => {
                // Android comments' timestamp links span the spaces around
                // the time.
                if is_timestamp(text.trim()) {
                    parsed.push_str(&text);
                } else {
                    parsed.push_str(&parse_local_youtube_link(run, &text));
                }
            }
            "WEB_PAGE_TYPE_CHANNEL" => {
                let channel_url = format!(
                    "https://www.youtube.com/channel/{}",
                    endpoint.browse_id.as_deref().unwrap_or_default()
                );
                if let Some(mention) = parse_local_icon_link(run, &text, &channel_url, '/') {
                    parsed.push_str(&mention);
                    continue;
                }
                let trimmed = text.trim();
                // In comments, a mention can be `@Channel Name`, not a handle.
                if is_channel_handle(trimmed) || loose_channel_name_detection {
                    let spaces_before = &text[..text.len() - text.trim_start().len()];
                    let spaces_after = &text[text.trim_end().len()..];
                    parsed.push_str(&format!(
                        "{spaces_before}<a href=\"{channel_url}\">{trimmed}</a>{spaces_after}"
                    ));
                } else {
                    parsed.push_str(&format!("https://www.youtube.com{}", endpoint.url));
                }
            }
            "WEB_PAGE_TYPE_PLAYLIST" | "WEB_PAGE_TYPE_SHORTS" => {
                parsed.push_str(&parse_local_youtube_link(run, &text));
            }
            "WEB_PAGE_TYPE_BROWSE" => {
                parsed.push_str(&format!(
                    "<a href=\"https://www.youtube.com{}\">{text}</a>",
                    endpoint.url
                ));
            }
            // Unknown/external endpoints: the caller resolves redirect URLs
            // and tracking parameters, passing the final URL in `url`.
            _ => {
                parsed.push_str(
                    &parse_local_icon_link(run, &text, &endpoint.url, '/')
                        .unwrap_or_else(|| endpoint.url.clone()),
                );
            }
        }
    }
    parsed
}

fn is_timestamp(text: &str) -> bool {
    let parts: Vec<&str> = text.split(':').collect();
    (2..=3).contains(&parts.len())
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}

/// `@` plus 3 to 30 letters, digits, `_`, `-`, `.` or `·`. The original's
/// shorter Han/Hangul/Hiragana/Katakana/Ethiopic handle forms are not
/// reproduced; loose detection covers channel names where it matters.
fn is_channel_handle(text: &str) -> bool {
    let Some(handle) = text.strip_prefix('@') else {
        return false;
    };
    let length = handle.chars().count();
    (3..=30).contains(&length)
        && handle
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '·'))
}

fn parse_local_youtube_link(run: &TextRun, text: &str) -> String {
    let url = format!(
        "https://www.youtube.com{}",
        run.endpoint.as_ref().map_or("", |endpoint| &endpoint.url)
    );
    parse_local_icon_link(run, text, &url, '•').unwrap_or(url)
}

fn parse_local_icon_link(run: &TextRun, text: &str, url: &str, separator: char) -> Option<String> {
    let image_url = run.attachment_image_url.as_deref()?;
    let label = text
        .trim_start()
        .strip_prefix(separator)?
        .trim()
        .to_string();
    if label.is_empty() {
        return None;
    }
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
        get_full_icon_link_label(&label, run.accessibility_label.as_deref())
    ))
}

fn social_media_icon(image_url: &str) -> Option<&str> {
    let rest = image_url.split("/social_media/").nth(1)?;
    let end = rest.find('_')?;
    let icon = &rest[..end];
    (!icon.is_empty()
        && icon
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
    .then_some(icon)
}

/// YouTube cuts long labels off with `...`, but keeps the whole text in the
/// run's accessibility label, e.g. `YouTube Channel Link: Full video title`.
fn get_full_icon_link_label(label: &str, accessibility_label: Option<&str>) -> String {
    let visible_start = label
        .strip_suffix("...")
        .or_else(|| label.strip_suffix('…'))
        .map(str::trim_end);
    let (Some(visible_start), Some(accessibility_label)) = (visible_start, accessibility_label)
    else {
        return label.to_string();
    };
    if visible_start.is_empty() {
        return label.to_string();
    }
    // The visible label separates words with non-breaking spaces, the
    // accessibility label with normal ones.
    let normalize_spaces = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let full_label = normalize_spaces(&escape_html(accessibility_label));
    let normalized_start = normalize_spaces(visible_start);
    // The title follows the label's description, e.g. `YouTube Channel
    // Link: `, so skip matches inside the description.
    if let Some(title_start) = full_label.find(&format!(": {normalized_start}")) {
        return full_label[title_start + 2..].trim().to_string();
    }
    if full_label.starts_with(&normalized_start) {
        return full_label.trim().to_string();
    }
    label.to_string()
}

/// Parses a regular live-chat comment. `channel_id` is the video's channel,
/// for marking the owner.
pub fn parse_live_chat_comment(
    id: &str,
    message: &LiveChatMessage,
    author: &LiveChatAuthor,
    channel_id: &str,
    timestamp_text: String,
    autolink: impl Fn(&str) -> String,
) -> ParsedLiveChatComment {
    let badge = author
        .badges
        .iter()
        .find(|badge| badge.custom_thumbnail_url.is_some());
    let translation_text = get_live_chat_translation_text(message);
    ParsedLiveChatComment {
        id: id.to_string(),
        timestamp_text,
        message: parse_live_chat_message(message, autolink),
        translatable: translation_text.chars().any(|c| c.is_alphabetic()),
        translation_text,
        author: ParsedLiveChatAuthor {
            id: author.id.clone(),
            name: author.name.clone(),
            // The original takes the last thumbnail for regular comments.
            thumbnail_url: author.thumbnail_urls.last().cloned().unwrap_or_default(),
            is_owner: author.id == channel_id,
            is_moderator: author.is_moderator,
            is_verified: is_live_chat_author_verified(author),
            is_member: badge.is_some(),
        },
        badge: badge.map(|badge| ParsedBadge {
            url: badge.custom_thumbnail_url.clone(),
            tooltip: badge.tooltip.clone().unwrap_or_default(),
        }),
        super_chat: None,
    }
}

/// Parses a paid live-chat message (Super Chat). The donor handle in
/// `author.name` is preserved as sent.
pub fn parse_live_chat_super_chat(
    id: &str,
    message: &LiveChatMessage,
    author: &LiveChatAuthor,
    purchase_amount: &str,
    timestamp_text: String,
    color_class: String,
    autolink: impl Fn(&str) -> String,
) -> ParsedLiveChatComment {
    let translation_text = get_live_chat_translation_text(message);
    ParsedLiveChatComment {
        id: id.to_string(),
        timestamp_text,
        message: parse_live_chat_message(message, autolink),
        translatable: translation_text.chars().any(|c| c.is_alphabetic()),
        translation_text,
        author: ParsedLiveChatAuthor {
            id: author.id.clone(),
            name: author.name.clone(),
            // The original takes the first thumbnail for Super Chats.
            thumbnail_url: author.thumbnail_urls.first().cloned().unwrap_or_default(),
            is_owner: false,
            is_moderator: false,
            is_verified: is_live_chat_author_verified(author),
            is_member: false,
        },
        badge: None,
        super_chat: Some(ParsedSuperChat {
            amount: purchase_amount.to_string(),
            color_class,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn author(name: &str) -> LiveChatAuthor {
        LiveChatAuthor {
            id: "author-id".to_string(),
            name: name.to_string(),
            thumbnail_urls: vec!["avatar".to_string()],
            badges: Vec::new(),
            is_moderator: false,
        }
    }

    #[test]
    fn parses_a_live_chat_message_represented_as_simple_text() {
        let parsed = parse_live_chat_comment(
            "message-id",
            &LiveChatMessage::simple_text("<message>"),
            &author("Author"),
            "channel-id",
            String::new(),
            |text| text.to_string(),
        );
        assert_eq!(parsed.message, "&lt;message&gt;");
    }

    #[test]
    fn parses_a_paid_live_chat_message_represented_as_simple_text() {
        let parsed = parse_live_chat_super_chat(
            "message-id",
            &LiveChatMessage::simple_text("<paid message>"),
            &author("Author"),
            "$5.00",
            String::new(),
            "color-class".to_string(),
            |text| text.to_string(),
        );
        assert_eq!(parsed.message, "&lt;paid message&gt;");
        assert_eq!(parsed.author.name, "Author");
    }

    #[test]
    fn preserves_the_donor_handle_from_a_paid_message_node() {
        // `authorName: { simpleText: '@donor' }` in the JS test.
        let mut donor = author("@donor");
        donor.id = "donor-channel".to_string();
        let parsed = parse_live_chat_super_chat(
            "donation",
            &LiveChatMessage::simple_text("Thank you!"),
            &donor,
            "$10.00",
            String::new(),
            "color-class".to_string(),
            |text| text.to_string(),
        );
        assert_eq!(parsed.author.name, "@donor");
        assert_eq!(parsed.author.id, "donor-channel");
        assert_eq!(parsed.super_chat.unwrap().amount, "$10.00");
    }

    #[test]
    fn links_endpoint_runs_even_when_their_label_has_no_punctuation() {
        let linked = Cell::new(0);
        let mut run = TextRun::text("Watch");
        run.endpoint = Some(RunEndpoint {
            page_type: "WEB_PAGE_TYPE_WATCH".to_string(),
            url: "/watch?v=dQw4w9WgXcQ".to_string(),
            browse_id: None,
        });
        let parsed = parse_live_chat_message(&LiveChatMessage::runs(vec![run]), |text| {
            linked.set(linked.get() + 1);
            format!("<linked>{text}</linked>")
        });
        assert_eq!(linked.get(), 1);
        assert!(parsed.starts_with("<linked>"));
    }

    #[test]
    fn marks_live_chat_authors_with_a_verified_badge_as_verified() {
        let mut creator = author("@creator");
        creator.id = "creator-channel".to_string();
        creator.badges = vec![AuthorBadge {
            icon_type: Some("VERIFIED".to_string()),
            custom_thumbnail_url: None,
            tooltip: Some("VERIFIED".to_string()),
        }];
        let parsed = parse_live_chat_comment(
            "message-id",
            &LiveChatMessage::simple_text("Hello"),
            &creator,
            "channel-id",
            String::new(),
            |text| text.to_string(),
        );
        assert!(parsed.author.is_verified);
    }
}
