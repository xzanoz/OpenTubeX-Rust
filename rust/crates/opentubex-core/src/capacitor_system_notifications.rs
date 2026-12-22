//! Port of the pure decisions in
//! `src/renderer/helpers/capacitorSystemNotifications.js`.
//!
//! Caller boundary: the Capacitor LocalNotifications plugin, local storage,
//! parsing notification keys and Twitch channel logins (already ported
//! elsewhere), and cancelling Android upload notifications stay with the
//! caller. This module holds the local notification IDs, the Android
//! notification a target maps to, the deferred-reminder queue, which
//! reminders to remove or cancel, and how a close request is routed.
//! The tests mirror `tests/unit/capacitor-live-reminders.test.mjs`.

/// Reminders may be delivered this early, in milliseconds
/// (`REMINDER_EARLY_MS` in `src/notificationHistory.js`).
pub const REMINDER_EARLY_MS: f64 = 60_000.0;
/// Storage key of the deferred reminder closes.
pub const DEFERRED_REMINDERS_KEY: &str = "opentubex-deferred-reminder-closes";
/// Most deferred reminder closes kept.
pub const DEFERRED_REMINDER_LIMIT: usize = 200;

/// FNV-1a over Unicode code points, as the original hashes with
/// `codePointAt` and `Math.imul`, halved to a positive 31-bit ID.
fn local_notification_id(text: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for character in text.chars() {
        hash ^= character as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash >> 1
}

/// ID of the system notification for a Twitch broadcast on iOS.
pub fn twitch_local_notification_id(stream_id: &str) -> u32 {
    local_notification_id(&format!("twitch:{stream_id}"))
}

/// ID of the system notification for a new RSS feed item on iOS.
pub fn feed_item_local_notification_id(url: &str) -> u32 {
    local_notification_id(&format!("feed-item:{url}"))
}

/// Kinds of comment notification the app announces itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentKind {
    Reply,
    Heart,
    Like,
}

impl CommentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            CommentKind::Reply => "comment-reply",
            CommentKind::Heart => "comment-heart",
            CommentKind::Like => "comment-like",
        }
    }

    pub fn from_name(name: &str) -> Option<CommentKind> {
        match name {
            "comment-reply" => Some(CommentKind::Reply),
            "comment-heart" => Some(CommentKind::Heart),
            "comment-like" => Some(CommentKind::Like),
            _ => None,
        }
    }
}

/// ID of the system notification for a comment reply, heart, or like
/// milestone. `likes` is the milestone of a like notification.
pub fn comment_local_notification_id(
    kind: CommentKind,
    comment_id: &str,
    likes: Option<&str>,
) -> u32 {
    match likes {
        Some(likes) => local_notification_id(&format!("{}:{comment_id}:{likes}", kind.as_str())),
        None => local_notification_id(&format!("{}:{comment_id}", kind.as_str())),
    }
}

/// A notification target as the caller parsed it from a history entry or a
/// dismissal key. Empty strings mirror missing query values, which the
/// original treats as absent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Target {
    pub kind: String,
    pub path: String,
    pub comment_id: Option<String>,
    pub likes: Option<String>,
    pub url: Option<String>,
    pub stream: Option<String>,
    /// Twitch channel login parsed from `url`, when it is one.
    pub twitch_login: Option<String>,
    pub created_at: f64,
}

impl Target {
    fn present(value: &Option<String>) -> Option<&str> {
        value.as_deref().filter(|text| !text.is_empty())
    }

    fn comment_id(&self) -> Option<&str> {
        if CommentKind::from_name(&self.kind).is_some() {
            Target::present(&self.comment_id)
        } else {
            None
        }
    }

    fn last_path_segment(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or("")
    }
}

/// The notification Android shows for a target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AndroidNotification {
    pub feed_type: String,
    pub id: String,
}

/// The Android notification for a target, or `None` for other news. Uploads,
/// Twitch broadcasts, comment replies/hearts/likes, and RSS feed items are
/// announced alike.
pub fn android_notification(target: &Target) -> Option<AndroidNotification> {
    let id = target.last_path_segment();
    if let Some(comment_id) = target.comment_id() {
        let full_id = if target.kind == "comment-like" {
            // A missing milestone interpolates as `undefined`, as in the original.
            format!(
                "{id}/{comment_id}/{}",
                target.likes.as_deref().unwrap_or("undefined")
            )
        } else {
            format!("{id}/{comment_id}")
        };
        return Some(AndroidNotification {
            feed_type: target.kind.clone(),
            id: full_id,
        });
    }
    if target.path == "/external-media" {
        if let (Some(login), Some(stream)) = (
            Target::present(&target.twitch_login),
            Target::present(&target.stream),
        ) {
            return Some(AndroidNotification {
                feed_type: "twitch".to_string(),
                id: format!("{login}/{stream}"),
            });
        }
    }
    if target.kind == "feed-item" {
        if let Some(url) = Target::present(&target.url) {
            return Some(AndroidNotification {
                feed_type: "rss".to_string(),
                id: url.to_string(),
            });
        }
    }
    let feed_type = match target.kind.as_str() {
        "video" => "videos",
        "live" => "live",
        "short" => "shorts",
        "post" => "posts",
        _ => return None,
    };
    Some(AndroidNotification {
        feed_type: feed_type.to_string(),
        id: id.to_string(),
    })
}

/// What Android is told to suppress after dismissals: the dismissed
/// notifications and the time through which everything was read or cleared.
#[derive(Clone, Debug, PartialEq)]
pub struct Suppression {
    pub dismissed: Vec<AndroidNotification>,
    pub dismissed_through: f64,
}

/// Suppression for parsed dismissal targets, or `None` off Android.
/// Targets that map to no Android notification are left out.
pub fn suppression(
    is_android: bool,
    read_through: f64,
    cleared_through: f64,
    targets: &[Option<Target>],
) -> Option<Suppression> {
    if !is_android {
        return None;
    }
    Some(Suppression {
        dismissed: targets
            .iter()
            .filter_map(|target| target.as_ref().and_then(android_notification))
            .collect(),
        dismissed_through: read_through.max(cleared_through),
    })
}

/// A reminder close deferred while the app was closed.
#[derive(Clone, Debug, PartialEq)]
pub struct DeferredReminder {
    pub kind: String,
    pub path: String,
    pub created_at: f64,
}

/// The deferred queue after adding the reminder entries of a close request,
/// keeping only the newest [`DEFERRED_REMINDER_LIMIT`]. `None` when the
/// entries hold no reminder, so nothing is written.
pub fn defer_reminder_closes(
    stored: &[DeferredReminder],
    entries: &[Target],
) -> Option<Vec<DeferredReminder>> {
    let reminders: Vec<DeferredReminder> = entries
        .iter()
        .filter(|entry| entry.kind == "live-reminder")
        .map(|entry| DeferredReminder {
            kind: entry.kind.clone(),
            path: entry.path.clone(),
            created_at: entry.created_at,
        })
        .collect();
    if reminders.is_empty() {
        return None;
    }
    let mut queue: Vec<DeferredReminder> = stored.to_vec();
    queue.extend(reminders);
    let excess = queue.len().saturating_sub(DEFERRED_REMINDER_LIMIT);
    queue.drain(..excess);
    Some(queue)
}

/// What remains stored after closing `closed_count` deferred reminders:
/// entries deferred meanwhile stay, and an empty remainder removes the key.
#[derive(Clone, Debug, PartialEq)]
pub enum DeferredRemainder {
    /// Closing failed or there was nothing to close; keep the queue.
    Keep,
    /// Store these remaining reminders.
    Store(Vec<DeferredReminder>),
    /// Nothing remains; remove the storage key.
    Remove,
}

pub fn deferred_remainder(
    stored_now: &[DeferredReminder],
    closed_count: usize,
    close_succeeded: bool,
) -> DeferredRemainder {
    if closed_count == 0 || !close_succeeded {
        return DeferredRemainder::Keep;
    }
    let remaining: Vec<DeferredReminder> = stored_now.iter().skip(closed_count).cloned().collect();
    if remaining.is_empty() {
        DeferredRemainder::Remove
    } else {
        DeferredRemainder::Store(remaining)
    }
}

/// A shown or scheduled system notification, as the plugin lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct ListedNotification {
    pub id: u32,
    pub video_id: Option<String>,
    /// Scheduled time in milliseconds; `None` mirrors a missing or
    /// unparseable schedule, which the original reads as `NaN`.
    pub schedule_at: Option<f64>,
}

/// Which listed reminders to remove as delivered and which overdue alarms
/// to cancel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReminderClose {
    pub remove_ids: Vec<u32>,
    pub cancel_ids: Vec<u32>,
}

/// Reminder selection: a listed notification belongs to a closed reminder
/// when its video matches and its schedule is missing or no later than the
/// reminder's due time plus the early allowance, so a later premiere of the
/// same video stays. Overdue ones also have their alarm cancelled.
pub fn reminder_close(
    listed: &[ListedNotification],
    due_times: &[(String, f64)],
    now: f64,
) -> ReminderClose {
    let mut close = ReminderClose::default();
    for notification in listed {
        let due = notification
            .video_id
            .as_ref()
            .and_then(|video_id| due_times.iter().find(|(id, _)| id == video_id))
            .map(|(_, due)| *due);
        let Some(due) = due else {
            continue;
        };
        let at = notification.schedule_at.unwrap_or(f64::NAN);
        if at.is_nan() || at <= due + REMINDER_EARLY_MS {
            close.remove_ids.push(notification.id);
            if at <= now {
                close.cancel_ids.push(notification.id);
            }
        }
    }
    close
}

/// How a request to close entries' system notifications is routed.
#[derive(Clone, Debug, PartialEq)]
pub enum ClosePlan {
    /// Not a Capacitor build: nothing to do, reported as success.
    Noop,
    /// The hidden Android renderer lacks the plugins: defer the reminders
    /// and let Android handle the rest through the dismissals.
    Defer,
    /// Close each group through its own plugin call.
    Execute {
        /// Reminder due times by video ID, last entry per video winning.
        reminders: Vec<(String, f64)>,
        uploads: Vec<AndroidNotification>,
        /// iOS local notification IDs.
        local_ids: Vec<u32>,
    },
}

/// Routing of a close request. On iOS, comment, Twitch, and feed-item
/// entries close by their local ID; everything else that maps to an Android
/// notification is cancelled as an upload.
pub fn close_plan(
    is_capacitor: bool,
    is_android_background_renderer: bool,
    is_ios: bool,
    entries: &[Target],
) -> ClosePlan {
    if !is_capacitor {
        return ClosePlan::Noop;
    }
    if is_android_background_renderer {
        return ClosePlan::Defer;
    }
    let mut reminders: Vec<(String, f64)> = Vec::new();
    let mut uploads = Vec::new();
    let mut local_ids = Vec::new();
    for entry in entries {
        let comment_id = entry.comment_id();
        let twitch = entry.path == "/external-media"
            && Target::present(&entry.twitch_login).is_some()
            && Target::present(&entry.stream).is_some();
        if entry.kind == "live-reminder" {
            let video_id = entry.last_path_segment().to_string();
            match reminders.iter_mut().find(|(id, _)| *id == video_id) {
                Some(slot) => slot.1 = entry.created_at,
                None => reminders.push((video_id, entry.created_at)),
            }
        } else if is_ios && comment_id.is_some() {
            let kind = CommentKind::from_name(&entry.kind).unwrap_or(CommentKind::Reply);
            local_ids.push(comment_local_notification_id(
                kind,
                comment_id.unwrap_or(""),
                entry.likes.as_deref(),
            ));
        } else if is_ios && twitch {
            local_ids.push(twitch_local_notification_id(
                Target::present(&entry.stream).unwrap_or(""),
            ));
        } else if is_ios && entry.kind == "feed-item" && Target::present(&entry.url).is_some() {
            local_ids.push(feed_item_local_notification_id(
                Target::present(&entry.url).unwrap_or(""),
            ));
        } else if let Some(notification) = android_notification(entry) {
            uploads.push(notification);
        }
    }
    ClosePlan::Execute {
        reminders,
        uploads,
        local_ids,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(kind: &str, path: &str) -> Target {
        Target {
            kind: kind.to_string(),
            path: path.to_string(),
            ..Target::default()
        }
    }

    #[test]
    fn local_ids_match_the_original_hash() {
        assert_eq!(twitch_local_notification_id("12345"), 1_683_880_213);
        assert_eq!(
            feed_item_local_notification_id("https://example.com/a"),
            1_096_622_926
        );
        assert_eq!(
            comment_local_notification_id(CommentKind::Reply, "thread1.reply1", None),
            188_720_979
        );
        assert_eq!(
            comment_local_notification_id(CommentKind::Like, "c1", Some("10")),
            1_166_648_711
        );
        assert_ne!(
            comment_local_notification_id(CommentKind::Like, "c1", None),
            comment_local_notification_id(CommentKind::Like, "c1", Some("10"))
        );
    }

    #[test]
    fn android_notification_maps_each_kind() {
        assert_eq!(
            android_notification(&target("video", "/watch/abc")),
            Some(AndroidNotification {
                feed_type: "videos".to_string(),
                id: "abc".to_string()
            })
        );
        assert_eq!(
            android_notification(&target("short", "/shorts/xyz")).map(|n| n.feed_type),
            Some("shorts".to_string())
        );
        assert_eq!(
            android_notification(&target("live-reminder", "/watch/abc")),
            None
        );
        assert_eq!(android_notification(&target("unknown", "/watch/abc")), None);
    }

    #[test]
    fn comment_and_twitch_and_feed_targets_win_over_uploads() {
        let mut comment = target("comment-like", "/watch/abc");
        comment.comment_id = Some("c1".to_string());
        comment.likes = Some("10".to_string());
        assert_eq!(
            android_notification(&comment),
            Some(AndroidNotification {
                feed_type: "comment-like".to_string(),
                id: "abc/c1/10".to_string()
            })
        );
        comment.likes = None;
        assert_eq!(
            android_notification(&comment).map(|n| n.id),
            Some("abc/c1/undefined".to_string())
        );
        // An empty comment ID is absent, so the upload mapping applies.
        comment.comment_id = Some(String::new());
        assert_eq!(android_notification(&comment), None);

        let mut twitch = target("live", "/external-media");
        twitch.twitch_login = Some("streamer".to_string());
        twitch.stream = Some("12345".to_string());
        assert_eq!(
            android_notification(&twitch),
            Some(AndroidNotification {
                feed_type: "twitch".to_string(),
                id: "streamer/12345".to_string()
            })
        );
        twitch.stream = None;
        assert_eq!(
            android_notification(&twitch).map(|n| n.feed_type),
            Some("live".to_string())
        );

        let mut feed = target("feed-item", "/feed");
        feed.url = Some("https://example.com/a".to_string());
        assert_eq!(
            android_notification(&feed).map(|n| (n.feed_type, n.id)),
            Some(("rss".to_string(), "https://example.com/a".to_string()))
        );
    }

    #[test]
    fn suppression_skips_unmapped_and_other_platforms() {
        let targets = vec![
            Some(target("video", "/watch/a")),
            None,
            Some(target("live-reminder", "/watch/b")),
        ];
        let plan = suppression(true, 10.0, 25.0, &targets).expect("android");
        assert_eq!(plan.dismissed.len(), 1);
        assert_eq!(plan.dismissed_through, 25.0);
        assert_eq!(suppression(false, 10.0, 25.0, &targets), None);
    }

    #[test]
    fn deferred_queue_keeps_only_reminders_and_the_newest() {
        let entries = vec![
            target("video", "/watch/a"),
            target("live-reminder", "/watch/b"),
        ];
        let queue = defer_reminder_closes(&[], &entries).expect("one reminder");
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].path, "/watch/b");
        assert_eq!(defer_reminder_closes(&queue, &entries[..1]), None);

        let stored: Vec<DeferredReminder> = (0..DEFERRED_REMINDER_LIMIT)
            .map(|index| DeferredReminder {
                kind: "live-reminder".to_string(),
                path: format!("/watch/{index}"),
                created_at: index as f64,
            })
            .collect();
        let queue = defer_reminder_closes(&stored, &entries[1..]).expect("capped");
        assert_eq!(queue.len(), DEFERRED_REMINDER_LIMIT);
        assert_eq!(queue[0].path, "/watch/1");
        assert_eq!(queue[DEFERRED_REMINDER_LIMIT - 1].path, "/watch/b");
    }

    #[test]
    fn deferred_remainder_keeps_new_arrivals_and_failures() {
        let stored = vec![
            DeferredReminder {
                kind: "live-reminder".to_string(),
                path: "/watch/a".to_string(),
                created_at: 1.0,
            },
            DeferredReminder {
                kind: "live-reminder".to_string(),
                path: "/watch/b".to_string(),
                created_at: 2.0,
            },
        ];
        assert_eq!(
            deferred_remainder(&stored, 0, true),
            DeferredRemainder::Keep
        );
        assert_eq!(
            deferred_remainder(&stored, 1, false),
            DeferredRemainder::Keep
        );
        assert_eq!(
            deferred_remainder(&stored, 1, true),
            DeferredRemainder::Store(stored[1..].to_vec())
        );
        assert_eq!(
            deferred_remainder(&stored, 2, true),
            DeferredRemainder::Remove
        );
    }

    #[test]
    fn reminder_close_matches_the_js_test() {
        // Mirrors tests/unit/capacitor-live-reminders.test.mjs with now = 0.
        let listed = vec![
            ListedNotification {
                id: 7,
                video_id: Some("premiere00a".to_string()),
                schedule_at: Some(-60_000.0),
            },
            ListedNotification {
                id: 8,
                video_id: Some("premiere00b".to_string()),
                schedule_at: Some(-7_200_000.0),
            },
            ListedNotification {
                id: 10,
                video_id: Some("premiere00b".to_string()),
                schedule_at: Some(3_600_000.0),
            },
            ListedNotification {
                id: 11,
                video_id: Some("premiere00d".to_string()),
                schedule_at: None,
            },
            ListedNotification {
                id: 9,
                video_id: Some("premiere00c".to_string()),
                schedule_at: Some(-60_000.0),
            },
        ];
        let due = vec![
            ("premiere00a".to_string(), -63_000.0),
            ("premiere00b".to_string(), -7_000_000.0),
            ("premiere00d".to_string(), -60_000.0),
        ];
        let close = reminder_close(&listed, &due, 0.0);
        assert_eq!(close.remove_ids, vec![7, 8, 11]);
        assert_eq!(close.cancel_ids, vec![7, 8]);
    }

    #[test]
    fn close_plan_routes_by_platform() {
        let mut twitch = target("live", "/external-media");
        twitch.twitch_login = Some("streamer".to_string());
        twitch.stream = Some("12345".to_string());
        let mut reply = target("comment-reply", "/watch/video1");
        reply.comment_id = Some("thread1.reply1".to_string());
        let entries = vec![twitch, reply];

        assert_eq!(close_plan(false, false, true, &entries), ClosePlan::Noop);
        assert_eq!(close_plan(true, true, false, &entries), ClosePlan::Defer);
        match close_plan(true, false, true, &entries) {
            ClosePlan::Execute {
                reminders,
                uploads,
                local_ids,
            } => {
                assert!(reminders.is_empty());
                assert!(uploads.is_empty());
                assert_eq!(
                    local_ids,
                    vec![
                        twitch_local_notification_id("12345"),
                        comment_local_notification_id(CommentKind::Reply, "thread1.reply1", None),
                    ]
                );
            }
            other => panic!("expected execute, got {other:?}"),
        }
        // Off iOS the same entries cancel as Android notifications.
        match close_plan(true, false, false, &entries) {
            ClosePlan::Execute {
                uploads, local_ids, ..
            } => {
                assert_eq!(uploads.len(), 2);
                assert!(local_ids.is_empty());
            }
            other => panic!("expected execute, got {other:?}"),
        }
    }

    #[test]
    fn close_plan_reminder_due_time_last_entry_wins() {
        let mut first = target("live-reminder", "/watch/a");
        first.created_at = 1.0;
        let mut second = target("live-reminder", "/watch/a");
        second.created_at = 2.0;
        match close_plan(true, false, false, &[first, second]) {
            ClosePlan::Execute { reminders, .. } => {
                assert_eq!(reminders, vec![("a".to_string(), 2.0)]);
            }
            other => panic!("expected execute, got {other:?}"),
        }
    }
}
