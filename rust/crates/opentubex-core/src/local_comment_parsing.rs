//! `parseLocalComment` in `src/renderer/helpers/api/local.js`,
//! reduced to the fields it reads from a youtubei.js comment and
//! its thread.
//!
//! Caller boundary: the comment objects stay with the caller,
//! which hands in the text runs' parsed form
//! (`parseLocalTextRuns` with loose channel-name detection),
//! whether the text might contain an autolink and its linked
//! form, the author verification (`getAuthorVerification`,
//! ported in `verified_badges`), the image attachment, and the
//! subscriber-count parsing of the like and reply texts chosen
//! here. The published date and its relative form are likewise
//! the caller's, computed from [`ParsedComment::published_text`];
//! the source normalizes the published time with NFKC first, so
//! the caller passes that normalized text, and the full-width
//! parentheses NFKC folds are also accepted here directly.

/// The rendering priority marking a flat reply, from
/// `local-comment-response.js`.
pub const FLAT_REPLY_RENDERING_PRIORITY: &str = "RENDERING_PRIORITY_FLAT_REPLY";

/// The comment thread's fields the parser reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommentThreadInput<'a> {
    /// `commentThread.has_replies`
    pub has_replies: bool,
    /// `commentThread.comment_replies_data.has_channel_owner_replied`,
    /// missing when the thread carries no replies data.
    pub has_channel_owner_replied: Option<bool>,
    /// `commentThread.rendering_priority`
    pub rendering_priority: Option<&'a str>,
}

/// A comment reduced to the fields `parseLocalComment` reads.
/// Text fields are the parsed runs; counts are the source's
/// `String(...)` forms, missing for null or undefined.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommentInput<'a> {
    pub comment_id: &'a str,
    /// The voice reply transcript's parsed runs, when the comment
    /// carries a voice reply container with a transcript.
    pub voice_reply_text: Option<&'a str>,
    /// The content's parsed runs.
    pub content_text: Option<&'a str>,
    /// The linked form of the chosen text, used when the caller
    /// found it might contain an autolink.
    pub autolinked_text: Option<&'a str>,
    /// The NFKC-normalized `published_time`, empty when missing.
    pub published_time: &'a str,
    pub author_id: Option<&'a str>,
    pub author_name: Option<&'a str>,
    pub author_verified: bool,
    pub author_verified_artist: bool,
    pub author_thumbnail_url: Option<&'a str>,
    pub is_pinned: bool,
    pub author_is_channel_owner: bool,
    pub is_member: bool,
    pub is_hearted: bool,
    pub creator_thumbnail_url: Option<&'a str>,
    pub member_badge_url: Option<&'a str>,
    pub like_count: Option<&'a str>,
    pub reply_count_a11y: Option<&'a str>,
    pub reply_count: Option<&'a str>,
    pub thread: Option<CommentThreadInput<'a>>,
}

/// The parsed comment, in the source's field meanings. `text` is
/// the trimmed, possibly autolinked text; `published_text` is
/// what remains of the published time after the edited marker
/// is cut, for the caller's date parsing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedComment {
    pub id: String,
    pub author_link: String,
    pub author: String,
    pub author_id: String,
    pub author_verified: bool,
    pub author_verified_artist: bool,
    pub author_thumb: String,
    pub is_pinned: bool,
    pub is_owner: bool,
    pub is_member: bool,
    pub text: String,
    pub is_hearted: bool,
    pub creator_thumbnail: String,
    pub has_owner_replied: bool,
    pub has_reply_token: bool,
    pub show_replies: bool,
    pub is_flat_reply: bool,
    pub member_icon_url: String,
    pub published_text: String,
    pub is_edited: bool,
    /// The text the caller parses into the like count.
    pub likes_text: String,
    /// The text the caller parses into the reply count, missing
    /// when there is no reply token and the count is 0.
    pub num_replies_text: Option<String>,
}

/// The edited marker at the end of a published time: the
/// source's `/\s*\([^()]*\)\s*$/` on the normalized text, so a
/// trailing parenthesized note, in half- or full-width
/// parentheses, is the marker, and the text before it, without
/// the whitespace that preceded it, is the published text. A
/// note containing parentheses does not match at all, as
/// `[^()]*` cannot cross the inner pair and the inner close is
/// not at the end.
pub fn split_edited_marker(published_time: &str) -> (&str, bool) {
    let trimmed = published_time.trim_end();
    let Some(close) = trimmed.chars().next_back() else {
        return (published_time, false);
    };
    if close != ')' && close != '）' {
        return (published_time, false);
    }
    let Some(open) = trimmed.rfind(['(', '（']) else {
        return (published_time, false);
    };
    let inside = &trimmed[open + trimmed[open..].chars().next().map_or(1, char::len_utf8)
        ..trimmed.len() - close.len_utf8()];
    if inside.contains(['(', ')', '（', '）']) {
        return (published_time, false);
    }
    (trimmed[..open].trim_end(), true)
}

/// The like-count text: `String(like_count ?? '0').trim() || '0'`,
/// so a blank count reads as 0.
pub fn likes_text(like_count: Option<&str>) -> &str {
    match like_count.map(str::trim) {
        Some(text) if !text.is_empty() => text,
        _ => "0",
    }
}

/// The reply-count text, read only with a reply token:
/// `reply_count_a11y ?? reply_count ?? '0'`, untrimmed, so an
/// empty accessibility count stays empty for the caller's
/// parser, as in the source.
pub fn num_replies_text<'a>(
    has_reply_token: bool,
    reply_count_a11y: Option<&'a str>,
    reply_count: Option<&'a str>,
) -> Option<&'a str> {
    if !has_reply_token {
        return None;
    }
    Some(reply_count_a11y.or(reply_count).unwrap_or("0"))
}

/// `parseLocalComment` over the reduced input. The reply token
/// itself is the thread object, which stays with the caller;
/// `has_reply_token` says whether to keep it.
pub fn parse_local_comment(input: CommentInput<'_>) -> ParsedComment {
    let thread = input.thread;
    let has_reply_token = thread.is_some_and(|thread| thread.has_replies);
    let has_owner_replied = has_reply_token
        && thread
            .and_then(|thread| thread.has_channel_owner_replied)
            .unwrap_or(false);
    let is_flat_reply =
        thread.and_then(|thread| thread.rendering_priority) == Some(FLAT_REPLY_RENDERING_PRIORITY);

    // A voice reply's transcript replaces the content runs, and
    // the parsed text is trimmed, which also removes the space
    // a timed comment can start with around its timestamp. The
    // autolinked form, when the caller produced one, replaces
    // the trimmed text, as the source links the trimmed text.
    let chosen = input.voice_reply_text.or(input.content_text).unwrap_or("");
    let text = match input.autolinked_text {
        Some(linked) => linked.to_string(),
        None => chosen.trim().to_string(),
    };

    let (published_text, is_edited) = split_edited_marker(input.published_time);
    let author_id = input.author_id.unwrap_or("");

    ParsedComment {
        id: input.comment_id.to_string(),
        author_link: author_id.to_string(),
        author: input.author_name.unwrap_or("").to_string(),
        author_id: author_id.to_string(),
        author_verified: input.author_verified,
        author_verified_artist: input.author_verified_artist,
        author_thumb: input.author_thumbnail_url.unwrap_or("").to_string(),
        is_pinned: input.is_pinned,
        is_owner: input.author_is_channel_owner,
        is_member: input.is_member,
        text,
        is_hearted: input.is_hearted,
        creator_thumbnail: input.creator_thumbnail_url.unwrap_or("").to_string(),
        has_owner_replied,
        has_reply_token,
        show_replies: false,
        is_flat_reply,
        member_icon_url: input.member_badge_url.unwrap_or("").to_string(),
        published_text: published_text.to_string(),
        is_edited,
        likes_text: likes_text(input.like_count).to_string(),
        num_replies_text: num_replies_text(
            has_reply_token,
            input.reply_count_a11y,
            input.reply_count,
        )
        .map(str::to_string),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> CommentInput<'static> {
        CommentInput {
            comment_id: "Ug123",
            content_text: Some("  nice video  "),
            published_time: "2 days ago",
            author_id: Some("UC123"),
            author_name: Some("Channel"),
            author_thumbnail_url: Some("https://x.test/thumb.jpg"),
            like_count: Some(" 1.2K "),
            ..Default::default()
        }
    }

    #[test]
    fn parses_a_plain_comment_with_defaults() {
        let parsed = parse_local_comment(input());
        assert_eq!(parsed.id, "Ug123");
        assert_eq!(parsed.author_link, "UC123");
        assert_eq!(parsed.author_id, "UC123");
        assert_eq!(parsed.text, "nice video");
        assert_eq!(parsed.published_text, "2 days ago");
        assert!(!parsed.is_edited);
        assert_eq!(parsed.likes_text, "1.2K");
        assert_eq!(parsed.num_replies_text, None);
        assert!(!parsed.has_reply_token);
        assert!(!parsed.has_owner_replied);
        assert!(!parsed.is_flat_reply);
        assert_eq!(parsed.creator_thumbnail, "");
        assert_eq!(parsed.member_icon_url, "");
    }

    #[test]
    fn missing_author_fields_default_to_empty() {
        let parsed = parse_local_comment(CommentInput {
            comment_id: "Ug1",
            ..Default::default()
        });
        assert_eq!(parsed.author, "");
        assert_eq!(parsed.author_id, "");
        assert_eq!(parsed.author_thumb, "");
        assert_eq!(parsed.text, "");
        assert_eq!(parsed.likes_text, "0");
    }

    #[test]
    fn a_voice_reply_transcript_replaces_the_content() {
        let parsed = parse_local_comment(CommentInput {
            voice_reply_text: Some(" spoken "),
            ..input()
        });
        assert_eq!(parsed.text, "spoken");
        // The autolinked form of the chosen text wins when given.
        let parsed = parse_local_comment(CommentInput {
            autolinked_text: Some("see <a href=\"https://x.test\">x.test</a>"),
            ..input()
        });
        assert_eq!(parsed.text, "see <a href=\"https://x.test\">x.test</a>");
    }

    #[test]
    fn the_edited_marker_is_cut_from_the_published_time() {
        assert_eq!(
            split_edited_marker("2 days ago (edited)"),
            ("2 days ago", true)
        );
        assert_eq!(
            split_edited_marker("2 days ago（edited）"),
            ("2 days ago", true)
        );
        assert_eq!(
            split_edited_marker("2 days ago (edited)  "),
            ("2 days ago", true)
        );
        assert_eq!(split_edited_marker("(edited)"), ("", true));
        assert_eq!(split_edited_marker("2 days ago"), ("2 days ago", false));
        assert_eq!(split_edited_marker(""), ("", false));
        // A parenthesized note that is not at the end stays.
        assert_eq!(
            split_edited_marker("(edited) 2 days ago"),
            ("(edited) 2 days ago", false)
        );
        // A nested pair is not a marker: the inner close is not
        // at the end, and the outer pair contains parentheses.
        assert_eq!(
            split_edited_marker("2 days ago (see (edited))"),
            ("2 days ago (see (edited))", false)
        );
    }

    #[test]
    fn reply_state_comes_from_the_thread() {
        let parsed = parse_local_comment(CommentInput {
            reply_count_a11y: Some("12 replies"),
            reply_count: Some("12"),
            thread: Some(CommentThreadInput {
                has_replies: true,
                has_channel_owner_replied: Some(true),
                rendering_priority: Some(FLAT_REPLY_RENDERING_PRIORITY),
            }),
            ..input()
        });
        assert!(parsed.has_reply_token);
        assert!(parsed.has_owner_replied);
        assert!(parsed.is_flat_reply);
        assert_eq!(parsed.num_replies_text.as_deref(), Some("12 replies"));

        // Without replies the owner flag and count are not read,
        // but a flat rendering priority still marks the reply.
        let parsed = parse_local_comment(CommentInput {
            reply_count: Some("12"),
            thread: Some(CommentThreadInput {
                has_replies: false,
                has_channel_owner_replied: Some(true),
                rendering_priority: Some(FLAT_REPLY_RENDERING_PRIORITY),
            }),
            ..input()
        });
        assert!(!parsed.has_reply_token);
        assert!(!parsed.has_owner_replied);
        assert!(parsed.is_flat_reply);
        assert_eq!(parsed.num_replies_text, None);
    }

    #[test]
    fn count_texts_follow_the_source_fallbacks() {
        assert_eq!(likes_text(None), "0");
        assert_eq!(likes_text(Some("   ")), "0");
        assert_eq!(likes_text(Some(" 42 ")), "42");
        assert_eq!(num_replies_text(true, None, Some("3")), Some("3"));
        assert_eq!(num_replies_text(true, None, None), Some("0"));
        // An empty accessibility count is kept, untrimmed.
        assert_eq!(num_replies_text(true, Some(""), Some("3")), Some(""));
        assert_eq!(num_replies_text(false, Some("3"), None), None);
    }
}
