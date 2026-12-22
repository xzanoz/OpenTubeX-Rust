//! Port of `src/renderer/helpers/commentReplyNotifications.js`.
//!
//! Caller boundary: local storage, the store, network fetches, notification
//! delivery, locks, and timers stay with the caller; this module keeps the
//! storage names, the check cadence, and the gating decisions.

pub const STORAGE_KEY: &str = "commentReplyThreads";
pub const ANDROID_IMPORTED_STORAGE_KEY: &str = "commentReplyThreadsImported";
pub const LOCK_NAME: &str = "opentubex-comment-reply-check";
pub const CHECK_INTERVAL_MS: u64 = 15 * 60 * 1000;
/// Reply pages hold 10 replies each.
pub const MAX_REPLY_PAGES: usize = 10;
pub const CHANNEL_ID: &str = "comment-replies";
pub const BACKGROUND_TASK_NAME: &str = "commentReplies";

/// Comments can be watched only while the setting is on and notifications
/// are not off.
pub fn is_comment_watching_enabled(setting_enabled: bool, notification_mode: &str) -> bool {
    setting_enabled && notification_mode != "off"
}

/// A posted comment is tracked only with its account channel, so the
/// account's own replies are not announced too. An empty channel id is
/// falsy in the original and counts as missing.
pub fn can_track_posted_comment(
    watching_enabled: bool,
    account_reply_notifications: bool,
    account_channel_id: Option<&str>,
) -> bool {
    watching_enabled
        && account_reply_notifications
        && account_channel_id.is_some_and(|channel_id| !channel_id.is_empty())
}

/// The top-level thread of a comment id: replies are `threadId.replyId`.
pub fn thread_id_of(comment_id: &str) -> &str {
    comment_id.split('.').next().unwrap_or(comment_id)
}

/// How a watched comment identifies its page: a community post is stored
/// under its post id with the post author, a video under its video id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatchedCommentPage<'a> {
    pub video_id: &'a str,
    pub post_author_id: Option<&'a str>,
}

pub fn watched_comment_page<'a>(
    post_id: Option<&'a str>,
    video_id: &'a str,
    channel_id: &'a str,
) -> WatchedCommentPage<'a> {
    match post_id {
        Some(post_id) => WatchedCommentPage {
            video_id: post_id,
            post_author_id: Some(channel_id),
        },
        None => WatchedCommentPage {
            video_id,
            post_author_id: None,
        },
    }
}

/// A watched entry covers a loaded comment when it is the same comment, and
/// watching only the author's replies does not cover their top-level
/// comment's whole thread.
pub fn covers_loaded_comment(
    same_watched_comment: bool,
    loaded_id: &str,
    watched_comment_id: &str,
) -> bool {
    same_watched_comment
        && (loaded_id != thread_id_of(loaded_id) || watched_comment_id == loaded_id)
}

/// Threads are stored only while any remain; an empty list removes the key.
pub fn should_store_threads(thread_count: usize) -> bool {
    thread_count > 0
}

/// The stored comment text is cut to the caller's limit.
pub fn truncate_comment_text(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

/// The notification title key differs for the account's own comment.
pub fn reply_title_key(is_own_watched_comment: bool) -> &'static str {
    if is_own_watched_comment {
        "YouTube Account.{author} replied to your comment"
    } else {
        "YouTube Account.{author} replied to {commentAuthor}"
    }
}

/// Android checks while hidden or closed only when it may refresh
/// subscriptions then.
pub fn checks_while_closed(
    is_android: bool,
    watching_enabled: bool,
    closed_app_subscription_refresh: bool,
) -> bool {
    is_android && watching_enabled && closed_app_subscription_refresh
}

/// A scheduled check runs while watching is on; on Capacitor it pauses
/// while the app is hidden.
pub fn should_run_check(watching_enabled: bool, is_capacitor: bool, app_hidden: bool) -> bool {
    watching_enabled && !(is_capacitor && app_hidden)
}

/// Becoming visible rechecks once the interval since the last check passed.
pub fn check_is_due(now_ms: u64, last_check_ms: u64) -> bool {
    now_ms.saturating_sub(last_check_ms) >= CHECK_INTERVAL_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watching_gate() {
        assert!(is_comment_watching_enabled(true, "system"));
        assert!(!is_comment_watching_enabled(true, "off"));
        assert!(!is_comment_watching_enabled(false, "system"));
        assert!(can_track_posted_comment(true, true, Some("UC1")));
        assert!(!can_track_posted_comment(true, true, None));
        assert!(!can_track_posted_comment(true, true, Some("")));
        assert!(!can_track_posted_comment(true, false, Some("UC1")));
        assert!(!can_track_posted_comment(false, true, Some("UC1")));
    }

    #[test]
    fn ids_and_pages() {
        assert_eq!(thread_id_of("abc.def"), "abc");
        assert_eq!(thread_id_of("abc"), "abc");
        assert_eq!(
            watched_comment_page(Some("post1"), "video1", "UC1"),
            WatchedCommentPage {
                video_id: "post1",
                post_author_id: Some("UC1")
            }
        );
        assert_eq!(
            watched_comment_page(None, "video1", "UC1"),
            WatchedCommentPage {
                video_id: "video1",
                post_author_id: None
            }
        );
    }

    #[test]
    fn coverage_rules() {
        // A reply is covered by watching its author's replies.
        assert!(covers_loaded_comment(true, "abc.def", "abc.def"));
        // The top-level comment is not covered by a reply-only watch.
        assert!(!covers_loaded_comment(true, "abc", "abc.def"));
        assert!(covers_loaded_comment(true, "abc", "abc"));
        assert!(!covers_loaded_comment(false, "abc", "abc"));
    }

    #[test]
    fn storage_and_titles() {
        assert!(should_store_threads(1));
        assert!(!should_store_threads(0));
        assert_eq!(truncate_comment_text("hello", 3), "hel");
        assert_eq!(truncate_comment_text("hi", 10), "hi");
        assert!(reply_title_key(true).contains("your comment"));
        assert!(reply_title_key(false).contains("{commentAuthor}"));
    }

    #[test]
    fn check_scheduling() {
        assert!(checks_while_closed(true, true, true));
        assert!(!checks_while_closed(false, true, true));
        assert!(!checks_while_closed(true, false, true));
        assert!(!checks_while_closed(true, true, false));
        assert!(should_run_check(true, false, true));
        assert!(!should_run_check(true, true, true));
        assert!(should_run_check(true, true, false));
        assert!(!should_run_check(false, false, false));
        assert!(check_is_due(CHECK_INTERVAL_MS, 0));
        assert!(!check_is_due(CHECK_INTERVAL_MS - 1, 0));
        assert!(!check_is_due(0, CHECK_INTERVAL_MS));
    }
}
