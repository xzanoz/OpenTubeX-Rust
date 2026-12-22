//! Port of the pure helpers in
//! `src/renderer/components/CommentSection/youTubeComments.js`:
//! root comment IDs, finding mention ranges in a text, the submit
//! text, edit drafts and edited fields, and the shape of a just
//! posted comment. `comment_composer` left these to the caller.
//!
//! Caller boundary: Vue provide/inject (the `youTubeComments`
//! symbol key), `DOMParser` (it supplies the body text and the
//! links it found), `Autolinker.link` (applied to
//! [`format_comment_text`]'s output), the selected account profile,
//! and the clock stay with the caller. Ranges are UTF-16 code-unit
//! offsets like JavaScript string indices. The `\p{L}\p{M}\p{N}`
//! handle class is approximated with `char::is_alphanumeric` plus
//! the common combining-mark ranges, as in `feed_metadata`.
//! Preserved quirks: a mention may be followed by sentence periods;
//! the overlap filter compares against the previous range in sorted
//! order, even one it dropped; and the boundary tests read a single
//! UTF-16 code unit, so an astral letter beside a handle does not
//! block it (the lone surrogate is in no class).

/// A channel a comment mentions by its handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommentMention<'a> {
    pub handle: &'a str,
    pub channel_id: &'a str,
}

/// A mention found in a text, by UTF-16 offsets and the index of
/// the mention in the input list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MentionRange {
    pub start: usize,
    pub end: usize,
    pub mention_index: usize,
}

/// The top-level comment of a comment or reply: replies are
/// `parentId.replyId`, so the root is before the first period. A
/// leading period gives an empty root, as `split('.')[0]` does.
pub fn get_root_comment_id(comment_id: &str) -> &str {
    comment_id.split('.').next().unwrap_or("")
}

fn in_ranges(c: char, ranges: &[(u32, u32)]) -> bool {
    ranges
        .iter()
        .any(|(start, end)| (*start..=*end).contains(&(c as u32)))
}

/// The handle character class `[\p{L}\p{M}\p{N}_.\-·]`.
fn is_handle_character(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(c, '_' | '.' | '-' | '·')
        || in_ranges(
            c,
            &[
                (0x0300, 0x036F),
                (0x0483, 0x0489),
                (0x0591, 0x05BD),
                (0x0610, 0x061A),
                (0x064B, 0x065F),
                (0x0670, 0x0670),
                (0x06D6, 0x06DC),
                (0x0E31, 0x0E3A),
                (0x0E47, 0x0E4E),
                (0x1AB0, 0x1AFF),
                (0x1DC0, 0x1DFF),
                (0x20D0, 0x20FF),
                (0x3099, 0x309A),
                (0xFE00, 0xFE0F),
                (0xFE20, 0xFE2F),
            ],
        )
}

/// `MENTION_START` against the one code unit before a handle:
/// the start of the text, or anything but a handle character or
/// `@`. An astral character's trailing surrogate passes.
pub fn is_mention_start(previous: Option<char>) -> bool {
    match previous {
        None => true,
        Some(c) => c.len_utf16() == 2 || (!is_handle_character(c) && c != '@'),
    }
}

/// Where the mentions are in a text: every whole-word occurrence
/// of their handles, sorted by start, with overlaps dropped (a
/// shorter handle can be the start of a longer one). Occurrences
/// of one handle never overlap each other, because the search
/// resumes at the previous occurrence's end.
pub fn find_comment_mentions(text: &str, mentions: &[CommentMention<'_>]) -> Vec<MentionRange> {
    // Byte offset of each UTF-16 offset boundary the search needs
    // is found through char positions; ranges report UTF-16.
    let utf16_offset = |byte: usize| text[..byte].chars().map(char::len_utf16).sum::<usize>();
    let mut ranges = Vec::new();
    for (mention_index, mention) in mentions.iter().enumerate() {
        if mention.handle.is_empty() {
            continue;
        }
        let mut search_from = 0;
        while let Some(found) = text[search_from..].find(mention.handle) {
            let start = search_from + found;
            let end = start + mention.handle.len();
            // Periods after a handle can end the sentence.
            let mut next = end;
            while text[next..].starts_with('.') {
                next += 1;
            }
            let previous = text[..start].chars().next_back();
            let following = text[next..].chars().next();
            let following_ok = match following {
                None => true,
                Some(c) => c.len_utf16() == 2 || !is_handle_character(c),
            };
            if is_mention_start(previous) && following_ok {
                ranges.push(MentionRange {
                    start: utf16_offset(start),
                    end: utf16_offset(end),
                    mention_index,
                });
            }
            search_from = end;
        }
    }
    ranges.sort_by_key(|range| range.start);
    let mut kept = Vec::new();
    for (index, range) in ranges.iter().enumerate() {
        if index == 0 || range.start >= ranges[index - 1].end {
            kept.push(*range);
        }
    }
    kept
}

/// Remove the bidi isolates YouTube wraps handles in
/// (U+2066..U+2069).
pub fn strip_isolates(text: &str) -> String {
    text.chars()
        .filter(|c| !('\u{2066}'..='\u{2069}').contains(c))
        .collect()
}

/// One link of a loaded comment, as the caller's DOM walk found it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommentLink<'a> {
    pub href: Option<&'a str>,
    pub text: Option<&'a str>,
}

/// The channel ID of an `https://www.youtube.com/channel/<id>`
/// link, exactly: no query, fragment, or trailing path.
fn channel_id_from_href(href: &str) -> Option<&str> {
    let id = href.strip_prefix("https://www.youtube.com/channel/")?;
    if id.is_empty() || id.contains(['/', '?', '#']) {
        None
    } else {
        Some(id)
    }
}

/// A mention of an edit draft, owned because its handle had
/// isolates stripped and trimmed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedCommentMention {
    pub handle: String,
    pub channel_id: String,
}

/// A comment's text as written and its mentions, for editing.
/// Loaded comments keep the text for translation; comments posted
/// here only have the shown text, so `translation_text` wins when
/// present and the body text is the fallback. Mentions come from
/// channel links whose text is a handle, deduplicated by handle.
pub fn get_comment_edit_draft(
    translation_text: Option<&str>,
    body_text: Option<&str>,
    links: &[CommentLink<'_>],
) -> (String, Vec<OwnedCommentMention>) {
    let text = strip_isolates(translation_text.or(body_text).unwrap_or(""));
    let mut mentions: Vec<OwnedCommentMention> = Vec::new();
    for link in links {
        let Some(channel_id) = link.href.and_then(channel_id_from_href) else {
            continue;
        };
        let handle = strip_isolates(link.text.unwrap_or(""));
        let handle = handle.trim();
        if handle.starts_with('@') && !mentions.iter().any(|mention| mention.handle == handle) {
            mentions.push(OwnedCommentMention {
                handle: handle.to_string(),
                channel_id: channel_id.to_string(),
            });
        }
    }
    (text, mentions)
}

fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            c => escaped.push(c),
        }
    }
    escaped
}

/// JavaScript `encodeURIComponent`: everything but
/// `A-Za-z0-9-_.!~*'()` is percent-encoded UTF-8.
fn encode_uri_component(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => encoded.push(byte as char),
            byte => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// Slices of `text` between UTF-16 offsets, for range rewriting.
fn utf16_slice(text: &str, start: usize, end: usize) -> &str {
    let byte_at = |offset: usize| {
        let mut seen = 0;
        for (byte, c) in text.char_indices() {
            if seen == offset {
                return byte;
            }
            seen += c.len_utf16();
        }
        text.len()
    };
    &text[byte_at(start)..byte_at(end)]
}

fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// A comment's text as HTML, linking its mentions like loaded
/// comments do, before the caller runs Autolinker over it (which
/// leaves the mention links alone).
pub fn format_comment_text(text: &str, mentions: &[CommentMention<'_>]) -> String {
    let mut html = String::new();
    let mut index = 0;
    for range in find_comment_mentions(text, mentions) {
        let mention = mentions[range.mention_index];
        html.push_str(&escape_html(utf16_slice(text, index, range.start)));
        html.push_str(&format!(
            "<a href=\"https://www.youtube.com/channel/{}\">{}</a>",
            encode_uri_component(mention.channel_id),
            escape_html(mention.handle)
        ));
        index = range.end;
    }
    html.push_str(&escape_html(utf16_slice(text, index, utf16_len(text))));
    html
}

/// The text YouTube gets for a comment: mentions go by channel
/// ID (`@<channelId>`), which YouTube links and shows as the
/// handle. A handle typed without picking a suggestion stays
/// plain text, because it is not in `mentions`.
pub fn get_comment_submit_text(text: &str, mentions: &[CommentMention<'_>]) -> String {
    let mut submit_text = String::new();
    let mut index = 0;
    for range in find_comment_mentions(text, mentions) {
        submit_text.push_str(utf16_slice(text, index, range.start));
        submit_text.push('@');
        submit_text.push_str(mentions[range.mention_index].channel_id);
        index = range.end;
    }
    submit_text.push_str(utf16_slice(text, index, utf16_len(text)));
    submit_text
}

/// What an edit changes on a comment, shown until the comments
/// load again. `text` still needs the caller's Autolinker pass,
/// as in [`format_comment_text`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditedCommentFields {
    pub text: String,
    /// The new text when the comment had a translation text (a
    /// translation of the old text no longer applies), else `None`.
    pub translation_text: Option<String>,
    pub translated_text: Option<String>,
    pub translated_language: Option<String>,
    pub show_translated: bool,
    pub is_edited: bool,
}

pub fn get_edited_comment_fields(
    had_translation_text: bool,
    text: &str,
    mentions: &[CommentMention<'_>],
) -> EditedCommentFields {
    EditedCommentFields {
        text: format_comment_text(text, mentions),
        translation_text: had_translation_text.then(|| text.to_string()),
        translated_text: None,
        translated_language: None,
        show_translated: false,
        is_edited: true,
    }
}

/// The selected profile of the account, as far as a posted comment
/// reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PostedCommentProfile<'a> {
    pub handle: Option<&'a str>,
    pub name: Option<&'a str>,
    pub thumbnail: Option<&'a str>,
}

/// A comment the account just posted, in the shape of the parsed
/// comments. Empty strings fall through the `||` chains like
/// missing values. `text` still needs the caller's Autolinker
/// pass; `published_ms` is the caller's `Date.now()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostedComment<'a> {
    pub id: &'a str,
    pub data_type: &'static str,
    pub author_link: &'a str,
    pub author: &'a str,
    pub author_id: &'a str,
    pub author_thumb: &'a str,
    pub is_pinned: bool,
    pub is_owner: bool,
    pub is_member: bool,
    pub text: String,
    pub translation_text: Option<String>,
    pub image_attachment: Option<String>,
    pub is_hearted: bool,
    pub has_owner_replied: bool,
    pub has_reply_token: bool,
    pub show_replies: bool,
    pub member_icon_url: &'static str,
    pub time: &'static str,
    pub published_ms: i64,
    pub is_edited: bool,
    pub likes: u32,
    pub num_replies: u32,
}

#[allow(clippy::too_many_arguments)]
pub fn create_posted_comment<'a>(
    id: &'a str,
    posted_author: &'a str,
    posted_author_thumb: &'a str,
    text: &str,
    mentions: &[CommentMention<'_>],
    account_channel_id: Option<&'a str>,
    profile: Option<PostedCommentProfile<'a>>,
    published_ms: i64,
) -> PostedComment<'a> {
    let author_id = account_channel_id.unwrap_or("");
    let first_non_empty = |values: [Option<&'a str>; 3]| {
        values
            .into_iter()
            .flatten()
            .find(|value| !value.is_empty())
            .unwrap_or("")
    };
    PostedComment {
        id,
        data_type: "local",
        author_link: author_id,
        author: first_non_empty([
            Some(posted_author),
            profile.and_then(|profile| profile.handle),
            profile.and_then(|profile| profile.name),
        ]),
        author_id,
        author_thumb: first_non_empty([
            Some(posted_author_thumb),
            profile.and_then(|profile| profile.thumbnail),
            None,
        ]),
        is_pinned: false,
        is_owner: false,
        is_member: false,
        text: format_comment_text(text, mentions),
        translation_text: None,
        image_attachment: None,
        is_hearted: false,
        has_owner_replied: false,
        has_reply_token: false,
        show_replies: false,
        member_icon_url: "",
        time: "",
        published_ms,
        is_edited: false,
        likes: 0,
        num_replies: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALICE: CommentMention<'static> = CommentMention {
        handle: "@alice",
        channel_id: "UCalice",
    };
    const AL: CommentMention<'static> = CommentMention {
        handle: "@al",
        channel_id: "UCal",
    };

    #[test]
    fn root_comment_id_splits_at_the_first_period() {
        assert_eq!(get_root_comment_id("abc.def"), "abc");
        assert_eq!(get_root_comment_id("abc"), "abc");
        assert_eq!(get_root_comment_id(".def"), "");
        assert_eq!(get_root_comment_id(""), "");
    }

    #[test]
    fn mentions_need_word_boundaries() {
        assert_eq!(
            find_comment_mentions("hi @alice!", &[ALICE]),
            [MentionRange {
                start: 3,
                end: 9,
                mention_index: 0
            }]
        );
        // Glued to a word, an email-like prefix, or a longer handle.
        assert!(find_comment_mentions("hi@alice", &[ALICE]).is_empty());
        assert!(find_comment_mentions("x @alice2", &[ALICE]).is_empty());
        assert!(find_comment_mentions("@@alice", &[ALICE]).is_empty());
        // Sentence periods after the handle are fine.
        assert_eq!(find_comment_mentions("thanks @alice.", &[ALICE]).len(), 1);
        assert_eq!(
            find_comment_mentions("(@alice) and @alice", &[ALICE]).len(),
            2
        );
    }

    #[test]
    fn shorter_handle_inside_a_longer_one_is_dropped() {
        // "@al" occurs inside "@alice" but its following character
        // is a handle character, so only the long mention stands.
        let ranges = find_comment_mentions("@alice @al", &[AL, ALICE]);
        assert_eq!(
            ranges,
            [
                MentionRange {
                    start: 0,
                    end: 6,
                    mention_index: 1
                },
                MentionRange {
                    start: 7,
                    end: 10,
                    mention_index: 0
                },
            ]
        );
    }

    #[test]
    fn ranges_are_utf16_offsets() {
        // The emoji is two UTF-16 code units.
        let ranges = find_comment_mentions("\u{1F600} @alice", &[ALICE]);
        assert_eq!(ranges[0].start, 3);
        assert_eq!(ranges[0].end, 9);
        assert_eq!(
            get_comment_submit_text("\u{1F600} @alice hi", &[ALICE]),
            "\u{1F600} @UCalice hi"
        );
    }

    #[test]
    fn submit_text_mentions_by_channel_id() {
        assert_eq!(
            get_comment_submit_text("hi @alice and @bob", &[ALICE]),
            "hi @UCalice and @bob"
        );
        assert_eq!(
            get_comment_submit_text("no mentions", &[ALICE]),
            "no mentions"
        );
    }

    #[test]
    fn format_links_mentions_and_escapes_the_rest() {
        assert_eq!(
            format_comment_text("<hi> @alice & 'bye'", &[ALICE]),
            "&lt;hi&gt; <a href=\"https://www.youtube.com/channel/UCalice\">@alice</a> &amp; &apos;bye&apos;"
        );
    }

    #[test]
    fn edit_draft_prefers_translation_text_and_dedups_mentions() {
        let links = [
            CommentLink {
                href: Some("https://www.youtube.com/channel/UCalice"),
                text: Some(" \u{2066}@alice\u{2069} "),
            },
            CommentLink {
                href: Some("https://www.youtube.com/channel/UCalice"),
                text: Some("@alice"),
            },
            CommentLink {
                href: Some("https://www.youtube.com/channel/UCbob?x=1"),
                text: Some("@bob"),
            },
            CommentLink {
                href: Some("https://example.com/channel/UCeve"),
                text: Some("@eve"),
            },
            CommentLink {
                href: None,
                text: Some("@nobody"),
            },
        ];
        let (text, mentions) =
            get_comment_edit_draft(Some("hola \u{2066}@alice\u{2069}"), Some("shown"), &links);
        assert_eq!(text, "hola @alice");
        assert_eq!(
            mentions,
            [OwnedCommentMention {
                handle: "@alice".to_string(),
                channel_id: "UCalice".to_string()
            }]
        );
        let (text, _) = get_comment_edit_draft(None, Some("shown"), &[]);
        assert_eq!(text, "shown");
        let (text, _) = get_comment_edit_draft(None, None, &[]);
        assert_eq!(text, "");
    }

    #[test]
    fn edited_fields_clear_the_translation() {
        let fields = get_edited_comment_fields(true, "hi @alice", &[ALICE]);
        assert_eq!(fields.translation_text.as_deref(), Some("hi @alice"));
        assert_eq!(fields.translated_text, None);
        assert!(!fields.show_translated);
        assert!(fields.is_edited);
        let fields = get_edited_comment_fields(false, "hi", &[]);
        assert_eq!(fields.translation_text, None);
    }

    #[test]
    fn posted_comment_falls_back_to_the_profile() {
        let profile = PostedCommentProfile {
            handle: Some("@me"),
            name: Some("Me"),
            thumbnail: Some("thumb.png"),
        };
        let comment = create_posted_comment(
            "id1",
            "",
            "",
            "hi @alice",
            &[ALICE],
            Some("UCme"),
            Some(profile),
            1234,
        );
        assert_eq!(comment.author, "@me");
        assert_eq!(comment.author_thumb, "thumb.png");
        assert_eq!(comment.author_id, "UCme");
        assert_eq!(comment.author_link, "UCme");
        assert_eq!(comment.data_type, "local");
        assert_eq!(comment.published_ms, 1234);
        assert_eq!(comment.likes, 0);
        let anonymous = create_posted_comment("id2", "", "", "hi", &[], None, None, 0);
        assert_eq!(anonymous.author, "");
        assert_eq!(anonymous.author_id, "");
    }
}
