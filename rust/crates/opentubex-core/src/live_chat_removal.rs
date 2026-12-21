//! Port of `src/renderer/components/WatchVideoLiveChat/liveChatRemoval.js`.
//! The unit test below mirrors `tests/unit/live-chat-removal.test.mjs`.
//! `LiveChatAction` stands in for the youtubei.js action nodes the original
//! matches with `action.is(...)`; `deleted_message` is the text of its
//! `deleted_state_message`.

/// A live chat action, reduced to the fields the original reads. A missing
/// target is `None`, like the original's `undefined`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveChatAction {
    MarkChatItemAsDeleted {
        target_item_id: Option<String>,
        deleted_message: String,
    },
    MarkChatItemsByAuthorAsDeleted {
        external_channel_id: Option<String>,
        deleted_message: String,
    },
    RemoveChatItem {
        target_item_id: Option<String>,
    },
    RemoveChatItemByAuthor {
        external_channel_id: Option<String>,
    },
    /// Any other action, which removes nothing.
    Other,
}

/// The messages a removal takes out: one `item_id`, or every message by
/// `author_id`. `deleted_message` is what shows in their place, `None` when
/// they disappear.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveChatRemoval {
    pub item_id: Option<String>,
    pub author_id: Option<String>,
    pub deleted_message: Option<String>,
}

/// A live chat comment, reduced to the fields the original reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveChatComment {
    pub id: String,
    pub author_id: Option<String>,
}

/// The messages that a moderator removed, or that YouTube marks as deleted,
/// such as those of a user who was banned or put in a timeout.
pub fn get_live_chat_removal(action: LiveChatAction) -> Option<LiveChatRemoval> {
    match action {
        LiveChatAction::MarkChatItemAsDeleted {
            target_item_id,
            deleted_message,
        } => Some(LiveChatRemoval {
            item_id: target_item_id,
            author_id: None,
            deleted_message: Some(deleted_message),
        }),
        LiveChatAction::MarkChatItemsByAuthorAsDeleted {
            external_channel_id,
            deleted_message,
        } => Some(LiveChatRemoval {
            item_id: None,
            author_id: external_channel_id,
            deleted_message: Some(deleted_message),
        }),
        LiveChatAction::RemoveChatItem { target_item_id } => Some(LiveChatRemoval {
            item_id: target_item_id,
            author_id: None,
            deleted_message: None,
        }),
        LiveChatAction::RemoveChatItemByAuthor {
            external_channel_id,
        } => Some(LiveChatRemoval {
            item_id: None,
            author_id: external_channel_id,
            deleted_message: None,
        }),
        LiveChatAction::Other => None,
    }
}

pub fn removes_live_chat_comment(removal: &LiveChatRemoval, comment: &LiveChatComment) -> bool {
    match &removal.item_id {
        Some(item_id) => !item_id.is_empty() && comment.id == *item_id,
        None => match &removal.author_id {
            Some(author_id) => {
                !author_id.is_empty() && comment.author_id.as_deref() == Some(author_id)
            }
            None => false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comment(id: &str, author_id: &str) -> LiveChatComment {
        LiveChatComment {
            id: id.to_string(),
            author_id: Some(author_id.to_string()),
        }
    }

    #[test]
    fn reads_the_live_chat_messages_youtube_removes_or_marks_as_deleted() {
        let message = comment("message-1", "UC-author");
        let other = comment("message-2", "UC-other");

        let marked = get_live_chat_removal(LiveChatAction::MarkChatItemAsDeleted {
            target_item_id: Some("message-1".to_string()),
            deleted_message: "[message deleted]".to_string(),
        })
        .unwrap();
        assert_eq!(marked.deleted_message.as_deref(), Some("[message deleted]"));
        assert!(removes_live_chat_comment(&marked, &message));
        assert!(!removes_live_chat_comment(&marked, &other));

        let by_author = get_live_chat_removal(LiveChatAction::MarkChatItemsByAuthorAsDeleted {
            external_channel_id: Some("UC-author".to_string()),
            deleted_message: "[message deleted]".to_string(),
        })
        .unwrap();
        assert!(removes_live_chat_comment(
            &by_author,
            &comment("message-3", "UC-author")
        ));
        assert!(!removes_live_chat_comment(&by_author, &other));

        let removed = get_live_chat_removal(LiveChatAction::RemoveChatItem {
            target_item_id: Some("message-1".to_string()),
        })
        .unwrap();
        assert_eq!(removed.deleted_message, None);
        assert!(removes_live_chat_comment(&removed, &message));

        let removed_by_author = get_live_chat_removal(LiveChatAction::RemoveChatItemByAuthor {
            external_channel_id: Some("UC-author".to_string()),
        })
        .unwrap();
        assert!(removes_live_chat_comment(&removed_by_author, &message));
        assert!(!removes_live_chat_comment(&removed_by_author, &other));

        // An action without a target removes nothing.
        let untargeted = get_live_chat_removal(LiveChatAction::RemoveChatItem {
            target_item_id: None,
        })
        .unwrap();
        assert!(!removes_live_chat_comment(&untargeted, &message));
        assert_eq!(get_live_chat_removal(LiveChatAction::Other), None);
    }
}
