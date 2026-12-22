//! Port of the pure rules in
//! `src/renderer/components/CommentSection/CommentThread.vue`: a top-level
//! comment with its replies, rendered per thread so loading, translating
//! or expanding one leaves the others as they are. Vue reactivity,
//! rendering, viewport observation and injected handlers stay in the
//! caller.

pub const LOADER_SIZE: &str = "18px";

/// A personally pinned thread (index null) keys by comment ID; loaded
/// threads key by position.
pub fn root_id(index: Option<usize>, comment_id: &str) -> String {
    match index {
        Some(index) => format!("comment{index}"),
        None => format!("comment-pinned-{comment_id}"),
    }
}

pub fn is_reply_loading(loading_ids_contain: bool) -> bool {
    loading_ids_contain
}

/// Creator-only filtering loads owner replies for a thread that has none
/// loaded yet.
pub fn should_load_filtered_creator_replies(
    creator_comments_only: bool,
    has_owner_replied: bool,
    reply_node_count: usize,
) -> bool {
    creator_comments_only && has_owner_replied && reply_node_count == 0
}

pub fn show_reply_toggle(
    num_replies: i64,
    show_replies_flag: bool,
    filtering: bool,
    should_load_filtered_creator_replies: bool,
) -> bool {
    if num_replies <= 0 || show_replies_flag {
        return false;
    }
    !filtering || should_load_filtered_creator_replies
}

pub fn show_reply_continuation(
    is_reply_loading: bool,
    has_reply_token: bool,
    filtering: bool,
    should_load_filtered_creator_replies: bool,
) -> bool {
    let can_load_more = is_reply_loading || has_reply_token;
    can_load_more && (!filtering || should_load_filtered_creator_replies)
}

pub fn show_replies(
    reply_node_count: usize,
    show_replies_flag: bool,
    filtering: bool,
    show_reply_continuation: bool,
) -> bool {
    (reply_node_count > 0 && (show_replies_flag || filtering))
        || (show_replies_flag && show_reply_continuation)
}

/// The thread line toggle shows for loaded threads outside filtering when
/// replies are shown or can be toggled.
pub fn show_line_toggle(
    index: Option<usize>,
    filtering: bool,
    show_replies: bool,
    show_reply_toggle: bool,
) -> bool {
    index.is_some() && !filtering && (show_replies || show_reply_toggle)
}

pub fn reply_toggle_label_key(show_replies_flag: bool) -> &'static str {
    if show_replies_flag {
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

/// The personal-pin line distinguishes the thread itself being pinned from
/// only a reply being pinned.
pub fn personal_pin_text_key(is_personally_pinned: bool) -> &'static str {
    if is_personally_pinned {
        "Comments.Pinned by you"
    } else {
        "Comments.A reply is pinned"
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

/// Hide the comment photo only if it is not the video uploader's.
pub fn show_thumbnail_placeholder(
    has_author_thumb: bool,
    hide_comment_photos: bool,
    is_owner: bool,
) -> bool {
    !has_author_thumb || (hide_comment_photos && !is_owner)
}

pub fn author_initial(author: &str) -> String {
    author
        .chars()
        .nth(1)
        .map_or_else(String::new, |c| c.to_string())
}

pub fn show_member_icon(is_member: bool, member_icon_is_string: bool) -> bool {
    is_member && member_icon_is_string
}

pub fn show_translated_text(
    translation_enabled: bool,
    show_translated: bool,
    translated_language: Option<&str>,
    target_language: &str,
) -> bool {
    translation_enabled && show_translated && translated_language == Some(target_language)
}

/// The heart badge falls back to the channel thumbnail when the creator
/// thumbnail is missing or failed for this exact comment object.
pub fn use_creator_thumbnail(has_creator_thumbnail: bool, failed_for_this_comment: bool) -> bool {
    has_creator_thumbnail && !failed_for_this_comment
}

/// The owner avatar in the reply toggle needs both an owner reply and a
/// channel thumbnail.
pub fn show_owner_reply_thumbnail(has_owner_replied: bool, has_channel_thumbnail: bool) -> bool {
    has_owner_replied && has_channel_thumbnail
}

/// Replies can toggle their parent only in a loaded, unfiltered thread
/// that is not loading.
pub fn can_toggle_parent(index: Option<usize>, filtering: bool, is_reply_loading: bool) -> bool {
    index.is_some() && !filtering && !is_reply_loading
}

/// The collapse row under expanded replies.
pub fn show_collapse_row(index: Option<usize>, filtering: bool, num_replies: i64) -> bool {
    index.is_some() && !filtering && num_replies > 0
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorSegment {
    pub text: String,
    pub highlighted: bool,
}

/// Split the author name around case-insensitive matches of the search
/// query (the source lowercases the author, query as given).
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
    fn root_ids() {
        assert_eq!(root_id(Some(3), "abc"), "comment3");
        assert_eq!(root_id(None, "abc"), "comment-pinned-abc");
    }

    #[test]
    fn reply_toggle_visibility() {
        assert!(show_reply_toggle(5, false, false, false));
        assert!(!show_reply_toggle(0, false, false, false));
        assert!(!show_reply_toggle(5, true, false, false));
        assert!(!show_reply_toggle(5, false, true, false));
        assert!(show_reply_toggle(5, false, true, true));
        assert!(should_load_filtered_creator_replies(true, true, 0));
        assert!(!should_load_filtered_creator_replies(true, true, 2));
        assert!(!should_load_filtered_creator_replies(false, true, 0));
    }

    #[test]
    fn continuation_and_replies() {
        assert!(show_reply_continuation(true, false, false, false));
        assert!(show_reply_continuation(false, true, false, false));
        assert!(!show_reply_continuation(false, true, true, false));
        assert!(show_reply_continuation(false, true, true, true));
        assert!(show_replies(2, true, false, false));
        assert!(show_replies(2, false, true, false));
        assert!(show_replies(0, true, false, true));
        assert!(!show_replies(0, false, true, true));
        assert!(!show_replies(2, false, false, true));
    }

    #[test]
    fn line_toggle_and_parent_toggle() {
        assert!(show_line_toggle(Some(0), false, true, false));
        assert!(!show_line_toggle(None, false, true, true));
        assert!(!show_line_toggle(Some(0), true, true, true));
        assert!(can_toggle_parent(Some(0), false, false));
        assert!(!can_toggle_parent(Some(0), false, true));
        assert!(show_collapse_row(Some(0), false, 3));
        assert!(!show_collapse_row(Some(0), false, 0));
    }

    #[test]
    fn labels_and_icons() {
        assert_eq!(
            reply_toggle_label_key(true),
            "Comments.Hide {replyCount} replies"
        );
        assert_eq!(reply_toggle_label_key(false), "Comments.Reply Count");
        assert_eq!(personal_pin_text_key(true), "Comments.Pinned by you");
        assert_eq!(personal_pin_text_key(false), "Comments.A reply is pinned");
        assert_eq!(pin_icon(false), "thumbtack");
        assert_eq!(watch_icon(true), "bell");
        assert!(is_reply_loading(true));
    }

    #[test]
    fn thumbnail_translation_heart() {
        assert!(show_thumbnail_placeholder(false, false, true));
        assert!(show_thumbnail_placeholder(true, true, false));
        assert!(!show_thumbnail_placeholder(true, true, true));
        assert_eq!(author_initial("@zan"), "z");
        assert!(show_translated_text(true, true, Some("id"), "id"));
        assert!(!show_translated_text(true, false, Some("id"), "id"));
        assert!(use_creator_thumbnail(true, false));
        assert!(!use_creator_thumbnail(true, true));
        assert!(show_owner_reply_thumbnail(true, true));
        assert!(!show_owner_reply_thumbnail(true, false));
        assert!(show_member_icon(true, true));
    }

    #[test]
    fn author_segments() {
        let segs = author_search_segments("@Zan", "zan");
        assert_eq!(segs.len(), 2);
        assert!(!segs[0].highlighted);
        assert!(segs[1].highlighted);
        assert_eq!(segs[1].text, "Zan");
        assert_eq!(author_search_segments("@zan", "").len(), 1);
    }
}
