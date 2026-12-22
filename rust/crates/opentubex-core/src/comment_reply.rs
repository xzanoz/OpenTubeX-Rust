//! Port of the pure rules in
//! `src/renderer/components/CommentSection/CommentReply.vue`: one nested
//! reply branch. Vue reactivity, rendering, i18n formatting and emitted
//! events stay in the caller.

/// Narrow comment sections stop indenting replies below this depth.
pub const MAX_INDENTED_REPLY_DEPTH: u32 = 3;
pub const DEFAULT_DEPTH: u32 = 1;
pub const LOADER_SIZE: &str = "18px";
pub const EMITS: [&str; 9] = [
    "toggle-parent",
    "replies-toggled",
    "copy-youtube-link",
    "get-more-replies",
    "timestamp-event",
    "toggle-personal-pin",
    "translate-comment",
    "translate-comment-automatically",
    "translation-unavailable",
];

pub fn branch_id(reply_id: &str) -> String {
    format!("comment-{reply_id}")
}

pub fn indent_capped(depth: u32) -> bool {
    depth >= MAX_INDENTED_REPLY_DEPTH
}

pub fn is_highlighted(reply_id: &str, highlighted_comment_id: Option<&str>) -> bool {
    highlighted_comment_id == Some(reply_id)
}

/// Children exist when nested nodes are loaded, or (outside filtering) a
/// local reply can load more or is already loading.
pub fn has_reply_children(
    child_count: usize,
    filtering: bool,
    data_type: Option<&str>,
    has_reply_token: bool,
    loading: bool,
) -> bool {
    child_count > 0 || (!filtering && ((data_type == Some("local") && has_reply_token) || loading))
}

/// Filtering always shows children; otherwise the collapse toggle decides.
pub fn show_reply_children(has_children: bool, collapsed: bool, filtering: bool) -> bool {
    has_children && (!collapsed || filtering)
}

/// The line toggle button only appears outside filtering.
pub fn show_line_toggle(has_children: bool, filtering: bool) -> bool {
    has_children && !filtering
}

/// Count nested reply nodes below a node.
pub fn count_reply_nodes(children: &[Vec<usize>]) -> usize {
    // children[i] holds the child indexes of node i; node 0 is the root.
    fn count(children: &[Vec<usize>], node: usize) -> usize {
        children.get(node).map_or(0, |kids| {
            kids.iter().map(|kid| 1 + count(children, *kid)).sum()
        })
    }
    count(children, 0)
}

/// Replies nested by mentions are only in the node's children, so the
/// toggle count is the larger of the reported and nested counts.
pub fn reply_toggle_count(reported: u64, nested: u64) -> u64 {
    reported.max(nested)
}

pub fn reply_toggle_label_key(show_children: bool) -> &'static str {
    if show_children {
        "Comments.Hide {replyCount} replies"
    } else {
        "Comments.Reply Count"
    }
}

pub fn personal_pin_label_key(pinned: bool) -> &'static str {
    if pinned {
        "Comments.Unpin comment by author"
    } else {
        "Comments.Pin comment by author"
    }
}

pub fn pin_icon(pinned: bool) -> &'static str {
    if pinned {
        "thumbtack-slash"
    } else {
        "thumbtack"
    }
}

pub fn watch_icon(watched: bool) -> &'static str {
    if watched {
        "bell"
    } else {
        "bell-outline"
    }
}

/// The placeholder initial replaces the photo when there is none, or when
/// photos are hidden and the author is not the channel owner.
pub fn show_thumbnail_placeholder(
    has_author_thumb: bool,
    hide_comment_photos: bool,
    is_owner: bool,
) -> bool {
    !has_author_thumb || (hide_comment_photos && !is_owner)
}

/// Second character of the author name (the first is usually `@`).
pub fn author_initial(author: &str) -> String {
    author
        .chars()
        .nth(1)
        .map_or_else(String::new, |c| c.to_string())
}

pub fn show_member_icon(is_member: bool, member_icon_is_string: bool) -> bool {
    is_member && member_icon_is_string
}

/// Translated text shows only while enabled, toggled on and in the current
/// target language.
pub fn show_translated_text(
    translation_enabled: bool,
    show_translated: bool,
    translated_language: Option<&str>,
    target_language: &str,
) -> bool {
    translation_enabled && show_translated && translated_language == Some(target_language)
}

/// The heart badge falls back to the channel thumbnail when the creator
/// thumbnail is missing or failed for this exact reply object.
pub fn use_creator_thumbnail(has_creator_thumbnail: bool, failed_for_this_reply: bool) -> bool {
    has_creator_thumbnail && !failed_for_this_reply
}

/// Replying mentions the author only for `@handle` authors with a channel.
pub fn initial_mention(author: &str, author_id: Option<&str>) -> Option<(String, String)> {
    if author.starts_with('@') {
        author_id.map(|id| (author.to_string(), id.to_string()))
    } else {
        None
    }
}

/// The "show more replies" continuation inside expanded children.
pub fn show_continuation(
    filtering: bool,
    loading: bool,
    data_type: Option<&str>,
    has_reply_token: bool,
) -> bool {
    !filtering && (loading || (data_type == Some("local") && has_reply_token))
}

/// The collapsed continuation button under hidden children.
pub fn show_collapsed_continuation(filtering: bool, show_children: bool) -> bool {
    !filtering && !show_children
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorSegment {
    pub text: String,
    pub highlighted: bool,
}

/// Split the author name around case-insensitive matches of the query
/// (the source lowercases the author and searches the query as given).
pub fn author_search_segments(author: &str, query: &str) -> Vec<AuthorSegment> {
    if query.is_empty() {
        return vec![AuthorSegment {
            text: author.to_string(),
            highlighted: false,
        }];
    }
    let lowered = author.to_lowercase();
    let mut segments = Vec::new();
    let mut start = 0;
    while let Some(found) = lowered[start..].find(query) {
        let match_index = start + found;
        if match_index > start {
            segments.push(AuthorSegment {
                text: author[start..match_index].to_string(),
                highlighted: false,
            });
        }
        let end = match_index + query.len();
        segments.push(AuthorSegment {
            text: author[match_index..end].to_string(),
            highlighted: true,
        });
        start = end;
    }
    if start < author.len() {
        segments.push(AuthorSegment {
            text: author[start..].to_string(),
            highlighted: false,
        });
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_and_highlight() {
        assert!(!indent_capped(2));
        assert!(indent_capped(3));
        assert!(indent_capped(9));
        assert_eq!(branch_id("abc"), "comment-abc");
        assert!(is_highlighted("abc", Some("abc")));
        assert!(!is_highlighted("abc", None));
    }

    #[test]
    fn children_visibility() {
        assert!(has_reply_children(1, true, None, false, false));
        assert!(has_reply_children(0, false, Some("local"), true, false));
        assert!(has_reply_children(0, false, None, false, true));
        assert!(!has_reply_children(0, true, Some("local"), true, true));
        assert!(!has_reply_children(
            0,
            false,
            Some("invidious"),
            true,
            false
        ));
        assert!(show_reply_children(true, true, true));
        assert!(!show_reply_children(true, true, false));
        assert!(show_line_toggle(true, false));
        assert!(!show_line_toggle(true, true));
    }

    #[test]
    fn nested_count_and_toggle_label() {
        // root 0 -> 1,2 ; 1 -> 3
        let tree = vec![vec![1, 2], vec![3], vec![], vec![]];
        assert_eq!(count_reply_nodes(&tree), 3);
        assert_eq!(count_reply_nodes(&[vec![]]), 0);
        assert_eq!(reply_toggle_count(2, 5), 5);
        assert_eq!(reply_toggle_count(7, 5), 7);
        assert_eq!(
            reply_toggle_label_key(true),
            "Comments.Hide {replyCount} replies"
        );
        assert_eq!(reply_toggle_label_key(false), "Comments.Reply Count");
    }

    #[test]
    fn thumbnail_and_icons() {
        assert!(show_thumbnail_placeholder(false, false, true));
        assert!(show_thumbnail_placeholder(true, true, false));
        assert!(!show_thumbnail_placeholder(true, true, true));
        assert_eq!(author_initial("@zan"), "z");
        assert_eq!(author_initial(""), "");
        assert_eq!(pin_icon(true), "thumbtack-slash");
        assert_eq!(watch_icon(false), "bell-outline");
        assert!(show_member_icon(true, true));
        assert!(!show_member_icon(true, false));
    }

    #[test]
    fn translation_heart_and_mention() {
        assert!(show_translated_text(true, true, Some("id"), "id"));
        assert!(!show_translated_text(true, true, Some("en"), "id"));
        assert!(!show_translated_text(false, true, Some("id"), "id"));
        assert!(use_creator_thumbnail(true, false));
        assert!(!use_creator_thumbnail(true, true));
        assert_eq!(
            initial_mention("@zan", Some("UC1")),
            Some(("@zan".to_string(), "UC1".to_string()))
        );
        assert_eq!(initial_mention("zan", Some("UC1")), None);
        assert_eq!(initial_mention("@zan", None), None);
    }

    #[test]
    fn continuation_rules() {
        assert!(show_continuation(false, true, None, false));
        assert!(show_continuation(false, false, Some("local"), true));
        assert!(!show_continuation(true, true, Some("local"), true));
        assert!(show_collapsed_continuation(false, false));
        assert!(!show_collapsed_continuation(false, true));
    }

    #[test]
    fn author_segments() {
        let segs = author_search_segments("@ZanZan", "zan");
        assert_eq!(
            segs,
            vec![
                AuthorSegment {
                    text: "@".into(),
                    highlighted: false
                },
                AuthorSegment {
                    text: "Zan".into(),
                    highlighted: true
                },
                AuthorSegment {
                    text: "Zan".into(),
                    highlighted: true
                },
            ]
        );
        assert_eq!(author_search_segments("@zan", "").len(), 1);
        let none = author_search_segments("@zan", "xyz");
        assert_eq!(none.len(), 1);
        assert!(!none[0].highlighted);
    }
}
