//! Which notification-history entries seeing news marks read or
//! removes, ported from `src/renderer/helpers/notificationHistory.js`
//! (the `mark*NotificationsRead` and `removeDownloadNotifications`
//! selectors, `NOTIFICATION_KIND_ICONS`, the thumbnail rules, and
//! `showInAppNotification`'s toast fields), with the watch/post route
//! rule of `isNotificationAboutRoute` inlined from
//! `src/notificationHistory.js`.
//!
//! Caller boundary: the history store, toasts, and settings window
//! stay with the caller, which runs the updates these selectors pick
//! (only when [`should_update_notifications`] allows) and parses a
//! Twitch login out of an entry's query URL. There is no direct
//! JavaScript unit test for these selectors, so the tests follow the
//! source branches.

/// Kinds whose entries a `/watch/<id>` route is about.
const WATCH_KINDS: [&str; 4] = ["video", "short", "live", "live-reminder"];

/// One history entry, as far as these selectors read it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotificationEntry {
    pub id: String,
    pub kind: String,
    pub path: String,
    pub read: bool,
    pub thumbnail: Option<String>,
    /// `entry.query?.url`
    pub query_url: Option<String>,
    /// `entry.query?.stream`
    pub query_stream: Option<String>,
    /// `entry.query?.downloadId`
    pub query_download_id: Option<String>,
    /// `parseTwitchChannelLogin(entry.query?.url)`, parsed by the caller.
    pub twitch_login: Option<String>,
}

/// The icon each notification kind shows, as a Font Awesome
/// `[prefix, name]` pair.
pub fn notification_kind_icon(kind: &str) -> Option<(&'static str, &'static str)> {
    Some(match kind {
        "live-reminder" | "live" => ("fas", "tower-broadcast"),
        "video" => ("fas", "video"),
        "short" => ("fas", "film"),
        "post" => ("fas", "message"),
        "video-removed" => ("fas", "link-slash"),
        "comment-reply" => ("fas", "reply"),
        "comment-heart" => ("fas", "heart"),
        "comment-like" => ("fas", "thumbs-up"),
        "feed-item" => ("fas", "rss"),
        "download-started" | "download-completed" => ("fas", "download"),
        "download-failed" | "tool-update-failed" => ("fas", "circle-exclamation"),
        "app-update" => ("fas", "arrows-rotate"),
        "sync-blocked" | "tool-outdated" => ("fas", "triangle-exclamation"),
        "youtube-signed-out" => ("fas", "circle-user"),
        "youtube-subscriptions" => ("fas", "subscriptions"),
        "twitch-signed-out" | "twitch-follows" => ("fab", "twitch"),
        "channels-inactive" => ("fas", "clock"),
        "feeds-inactive" => ("fas", "rss"),
        _ => return None,
    })
}

/// Whether notifications may show thumbnails. Toasts and system
/// notifications cannot blur images, so blurred thumbnails leave
/// them out too.
pub fn notification_thumbnails_allowed(thumbnail_preference: &str, blur_thumbnails: bool) -> bool {
    thumbnail_preference != "hidden" && !blur_thumbnails
}

/// The thumbnail field of a notification about a video, empty with
/// hidden thumbnails. `medium_url` is the caller's
/// `getMediumVideoThumbnailUrl(videoId, getters)`.
pub fn notification_thumbnail_field(
    thumbnail_preference: &str,
    blur_thumbnails: bool,
    medium_url: Option<String>,
) -> Option<String> {
    if notification_thumbnails_allowed(thumbnail_preference, blur_thumbnails) {
        medium_url.filter(|url| !url.is_empty())
    } else {
        None
    }
}

/// Whether recording toast-only news in the bell applies at all:
/// only the desktop and mobile apps show system notifications, the
/// Android hidden renderer cannot update the app's bell, and the
/// mode must show in-app notifications.
pub fn should_record_notification(
    supports_history: bool,
    android_background_renderer: bool,
    shows_in_app: bool,
) -> bool {
    supports_history && !android_background_renderer && shows_in_app
}

/// Whether history updates (marking read, removing) apply at all.
pub fn should_update_notifications(
    supports_history: bool,
    android_background_renderer: bool,
) -> bool {
    supports_history && !android_background_renderer
}

fn is_about_route(entry: &NotificationEntry, path: &str) -> bool {
    if path.starts_with("/watch/") {
        WATCH_KINDS.contains(&entry.kind.as_str()) && entry.path == path
    } else if path.starts_with("/post/") {
        entry.kind == "post" && entry.path == path
    } else {
        false
    }
}

fn mark_seen_ids(
    entries: &[NotificationEntry],
    is_seen: impl Fn(&NotificationEntry) -> bool,
) -> Vec<&str> {
    entries
        .iter()
        .filter(|entry| !entry.read && is_seen(entry))
        .map(|entry| entry.id.as_str())
        .collect()
}

/// Unread entries about the opened video.
pub fn mark_video_notifications_read<'a>(
    entries: &'a [NotificationEntry],
    video_id: &str,
) -> Vec<&'a str> {
    let path = format!("/watch/{video_id}");
    mark_seen_ids(entries, |entry| is_about_route(entry, &path))
}

/// Unread entries about the opened post.
pub fn mark_post_notifications_read<'a>(
    entries: &'a [NotificationEntry],
    post_id: &str,
) -> Vec<&'a str> {
    let path = format!("/post/{post_id}");
    mark_seen_ids(entries, |entry| is_about_route(entry, &path))
}

/// Unread entries about the Twitch channel whose live stream opened.
pub fn mark_twitch_live_notifications_read<'a>(
    entries: &'a [NotificationEntry],
    login: &str,
) -> Vec<&'a str> {
    mark_seen_ids(entries, |entry| {
        entry.kind == "live"
            && entry.path == "/external-media"
            && entry.twitch_login.as_deref() == Some(login)
    })
}

/// Unread entries about RSS items shown as seen, by the items' links.
pub fn mark_feed_item_notifications_read<'a>(
    entries: &'a [NotificationEntry],
    urls: &[&str],
) -> Vec<&'a str> {
    if urls.is_empty() {
        return Vec::new();
    }
    mark_seen_ids(entries, |entry| {
        entry.kind == "feed-item" && urls.contains(&entry.query_url.as_deref().unwrap_or(""))
    })
}

/// Unread entries about feed entries marked as seen.
pub fn mark_feed_notifications_read<'a>(
    entries: &'a [NotificationEntry],
    video_ids: &[&str],
    post_ids: &[&str],
    twitch_stream_ids: &[&str],
) -> Vec<&'a str> {
    let paths: Vec<String> = video_ids
        .iter()
        .map(|id| format!("/watch/{id}"))
        .chain(post_ids.iter().map(|id| format!("/post/{id}")))
        .collect();
    if paths.is_empty() && twitch_stream_ids.is_empty() {
        return Vec::new();
    }
    mark_seen_ids(entries, |entry| {
        if paths.contains(&entry.path) {
            is_about_route(entry, &entry.path)
        } else {
            entry.kind == "live"
                && entry.path == "/external-media"
                && twitch_stream_ids.contains(&entry.query_stream.as_deref().unwrap_or(""))
        }
    })
}

/// Entries about downloads that were played or removed.
pub fn remove_download_notifications<'a>(
    entries: &'a [NotificationEntry],
    download_ids: &[i64],
) -> Vec<&'a str> {
    let ids: Vec<String> = download_ids.iter().map(i64::to_string).collect();
    entries
        .iter()
        .filter(|entry| {
            entry.kind.starts_with("download-")
                && ids.contains(&entry.query_download_id.clone().unwrap_or_default())
        })
        .map(|entry| entry.id.as_str())
        .collect()
}

/// The settings section a notification leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsTarget {
    pub path: &'static str,
    pub section: String,
}

pub fn settings_notification_target(section: &str) -> SettingsTarget {
    SettingsTarget {
        path: "/settings",
        section: section.to_string(),
    }
}

/// The toast fields `showInAppNotification` sets besides the
/// localized message and the open action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InAppToast {
    pub icon: Option<(&'static str, &'static str)>,
    pub image: Option<String>,
    /// Notifications the user turned on stay when only important
    /// ones are shown.
    pub important: bool,
    pub time_ms: u32,
}

pub fn in_app_toast(
    entry: &NotificationEntry,
    thumbnail_preference: &str,
    blur_thumbnails: bool,
) -> InAppToast {
    InAppToast {
        icon: notification_kind_icon(&entry.kind),
        // The entry may predate hiding or blurring thumbnails.
        image: if notification_thumbnails_allowed(thumbnail_preference, blur_thumbnails) {
            entry.thumbnail.clone()
        } else {
            None
        },
        important: true,
        time_ms: 10_000,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, kind: &str, path: &str) -> NotificationEntry {
        NotificationEntry {
            id: id.to_string(),
            kind: kind.to_string(),
            path: path.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn kind_icons_cover_the_table() {
        assert_eq!(
            notification_kind_icon("live"),
            Some(("fas", "tower-broadcast"))
        );
        assert_eq!(
            notification_kind_icon("live-reminder"),
            notification_kind_icon("live")
        );
        assert_eq!(
            notification_kind_icon("twitch-follows"),
            Some(("fab", "twitch"))
        );
        assert_eq!(
            notification_kind_icon("feeds-inactive"),
            Some(("fas", "rss"))
        );
        assert_eq!(notification_kind_icon("unknown"), None);
    }

    #[test]
    fn thumbnails_need_a_visible_unblurred_preference() {
        assert!(notification_thumbnails_allowed("default", false));
        assert!(!notification_thumbnails_allowed("hidden", false));
        assert!(!notification_thumbnails_allowed("default", true));
        let url = Some("https://example.com/mq.jpg".to_string());
        assert_eq!(
            notification_thumbnail_field("default", false, url.clone()),
            url
        );
        assert_eq!(notification_thumbnail_field("hidden", false, url), None);
        assert_eq!(
            notification_thumbnail_field("default", false, Some(String::new())),
            None
        );
        assert_eq!(notification_thumbnail_field("default", false, None), None);
    }

    #[test]
    fn guards_follow_support_and_renderer() {
        assert!(should_record_notification(true, false, true));
        assert!(!should_record_notification(false, false, true));
        assert!(!should_record_notification(true, true, true));
        assert!(!should_record_notification(true, false, false));
        assert!(should_update_notifications(true, false));
        assert!(!should_update_notifications(true, true));
        assert!(!should_update_notifications(false, false));
    }

    #[test]
    fn video_and_post_marks_match_kind_and_path() {
        let mut read = entry("read", "video", "/watch/v1");
        read.read = true;
        let entries = vec![
            entry("video", "video", "/watch/v1"),
            entry("short", "short", "/watch/v1"),
            entry("reminder", "live-reminder", "/watch/v1"),
            entry("post-on-watch", "post", "/watch/v1"),
            entry("other", "video", "/watch/v2"),
            entry("post", "post", "/post/p1"),
            read,
        ];
        assert_eq!(
            mark_video_notifications_read(&entries, "v1"),
            ["video", "short", "reminder"]
        );
        assert_eq!(mark_post_notifications_read(&entries, "p1"), ["post"]);
        assert!(mark_video_notifications_read(&entries, "nope").is_empty());
    }

    #[test]
    fn twitch_and_feed_item_marks_match_their_query() {
        let mut live = entry("live", "live", "/external-media");
        live.twitch_login = Some("channel".to_string());
        let mut wrong_path = entry("wrong", "live", "/watch/v1");
        wrong_path.twitch_login = Some("channel".to_string());
        let mut item = entry("item", "feed-item", "/external-media");
        item.query_url = Some("https://example.com/a".to_string());
        let entries = vec![live, wrong_path, item];
        assert_eq!(
            mark_twitch_live_notifications_read(&entries, "channel"),
            ["live"]
        );
        assert!(mark_twitch_live_notifications_read(&entries, "other").is_empty());
        assert_eq!(
            mark_feed_item_notifications_read(&entries, &["https://example.com/a"]),
            ["item"]
        );
        assert!(mark_feed_item_notifications_read(&entries, &[]).is_empty());
        // An entry without a URL matches only an empty shown link.
        let bare = vec![entry("bare", "feed-item", "/external-media")];
        assert_eq!(mark_feed_item_notifications_read(&bare, &[""]), ["bare"]);
    }

    #[test]
    fn feed_marks_combine_paths_and_twitch_streams() {
        let mut stream = entry("stream", "live", "/external-media");
        stream.query_stream = Some("s1".to_string());
        let entries = vec![
            entry("video", "video", "/watch/v1"),
            entry("post-kind", "post", "/watch/v1"),
            entry("post", "post", "/post/p1"),
            stream,
            entry("unseen", "video", "/watch/v2"),
        ];
        assert_eq!(
            mark_feed_notifications_read(&entries, &["v1"], &["p1"], &["s1"]),
            ["video", "post", "stream"]
        );
        assert!(mark_feed_notifications_read(&entries, &[], &[], &[]).is_empty());
    }

    #[test]
    fn download_removal_matches_kind_prefix_and_id() {
        let mut done = entry("done", "download-completed", "/downloads");
        done.query_download_id = Some("7".to_string());
        let mut failed = entry("failed", "download-failed", "/downloads");
        failed.query_download_id = Some("8".to_string());
        let mut video = entry("video", "video", "/watch/v1");
        video.query_download_id = Some("7".to_string());
        let entries = vec![done, failed, video];
        assert_eq!(remove_download_notifications(&entries, &[7]), ["done"]);
        assert_eq!(
            remove_download_notifications(&entries, &[7, 8]),
            ["done", "failed"]
        );
        assert!(remove_download_notifications(&entries, &[]).is_empty());
    }

    #[test]
    fn settings_target_and_toast_fields() {
        assert_eq!(
            settings_notification_target("player"),
            SettingsTarget {
                path: "/settings",
                section: "player".to_string(),
            }
        );
        let mut video = entry("video", "video", "/watch/v1");
        video.thumbnail = Some("https://example.com/mq.jpg".to_string());
        let toast = in_app_toast(&video, "default", false);
        assert_eq!(toast.icon, Some(("fas", "video")));
        assert_eq!(toast.image, video.thumbnail);
        assert!(toast.important);
        assert_eq!(toast.time_ms, 10_000);
        assert_eq!(in_app_toast(&video, "hidden", false).image, None);
        assert_eq!(in_app_toast(&video, "default", true).image, None);
    }
}
