//! Port of `src/main/liveReminderIpc.js`.
//! The unit tests below mirror `tests/unit/live-reminder-ipc.test.mjs`.
//!
//! Electron IPC becomes [`handle_live_reminder_request`]: the caller passes
//! whether the sender is a trusted OpenTubeX page (the `handleTrusted`
//! check) and whether native notifications are supported, and performs the
//! returned outcome on its reminder store through [`LiveReminderManager`].

pub const LIVE_REMINDER_GET: &str = "live-reminder-get";
pub const LIVE_REMINDER_LIST: &str = "live-reminder-list";
pub const LIVE_REMINDER_SCHEDULE: &str = "live-reminder-schedule";
pub const LIVE_REMINDER_CANCEL: &str = "live-reminder-cancel";

/// A YouTube video ID, without anything around it (`/^[\w-]{11}$/`).
pub fn is_video_id(value: Option<&str>) -> bool {
    value.is_some_and(|value| {
        value.len() == 11
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    })
}

/// An http(s) thumbnail URL (`isThumbnailUrl` in `src/notificationHistory.js`).
pub fn is_thumbnail_url(value: Option<&str>) -> bool {
    let Some(url) = value else { return false };
    if url.len() > 2048 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let lower = url.to_ascii_lowercase();
    ["https:", "http:"].iter().any(|scheme| {
        lower
            .strip_prefix(scheme)
            .is_some_and(|rest| !rest.is_empty())
    })
}

/// Untrusted renderer input. A field that is missing or not a string is
/// `None`; `thumbnail` is `None` when absent and `Some(None)` when present
/// but not a string.
#[derive(Debug, Clone, PartialEq)]
pub struct RawLiveReminder {
    pub video_id: Option<String>,
    pub start_timestamp: f64,
    pub notification_title: Option<String>,
    pub notification_body: Option<String>,
    pub thumbnail: Option<Option<String>>,
}

/// A validated reminder, with only the known fields the store saves.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveReminder {
    pub video_id: String,
    pub start_timestamp: f64,
    pub notification_title: String,
    pub notification_body: String,
    pub thumbnail: Option<String>,
}

fn is_notification_text(text: Option<&str>, max_length: usize) -> bool {
    // JavaScript string length counts UTF-16 code units.
    text.is_some_and(|text| {
        let length = text.encode_utf16().count();
        length > 0 && length <= max_length
    })
}

/// Accepts only complete reminders for future streams.
pub fn is_valid_live_reminder(reminder: Option<&RawLiveReminder>, now: f64) -> bool {
    let Some(reminder) = reminder else {
        return false;
    };
    is_video_id(reminder.video_id.as_deref())
        && reminder.start_timestamp.is_finite()
        && reminder.start_timestamp > now
        && is_notification_text(reminder.notification_title.as_deref(), 200)
        && is_notification_text(reminder.notification_body.as_deref(), 500)
        && match &reminder.thumbnail {
            None => true,
            Some(thumbnail) => is_thumbnail_url(thumbnail.as_deref()),
        }
}

fn to_live_reminder(reminder: &RawLiveReminder) -> LiveReminder {
    LiveReminder {
        video_id: reminder.video_id.clone().unwrap_or_default(),
        start_timestamp: reminder.start_timestamp,
        notification_title: reminder.notification_title.clone().unwrap_or_default(),
        notification_body: reminder.notification_body.clone().unwrap_or_default(),
        // The JavaScript spreads the thumbnail in only when truthy.
        thumbnail: reminder
            .thumbnail
            .clone()
            .flatten()
            .filter(|thumbnail| !thumbnail.is_empty()),
    }
}

/// The reminder store the IPC handlers forward to. `Reminder` is whatever
/// `get` returns for a video and `list` returns for all of them.
pub trait LiveReminderManager {
    type Reminder;
    fn get(&mut self, video_id: &str) -> Self::Reminder;
    fn list(&mut self) -> Vec<Self::Reminder>;
    fn schedule(&mut self, reminder: LiveReminder) -> bool;
    fn cancel(&mut self, video_id: &str) -> bool;
}

#[derive(Debug, Clone, PartialEq)]
pub enum LiveReminderRequest {
    Get(Option<String>),
    List,
    Schedule(Option<RawLiveReminder>),
    Cancel(Option<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum LiveReminderResponse<R> {
    Reminder(Option<R>),
    List(Vec<R>),
    Bool(bool),
}

/// Handles one live-reminder IPC request. Untrusted senders get the empty
/// result for the channel; without notification support reminders are
/// hidden and cannot be added, but cancelling still works. `now` is the
/// current time in milliseconds, for validating scheduled reminders.
pub fn handle_live_reminder_request<M: LiveReminderManager>(
    manager: &mut M,
    trusted_sender: bool,
    notifications_supported: bool,
    now: f64,
    request: LiveReminderRequest,
) -> LiveReminderResponse<M::Reminder> {
    match request {
        LiveReminderRequest::Get(video_id) => LiveReminderResponse::Reminder(
            if trusted_sender && notifications_supported && is_video_id(video_id.as_deref()) {
                Some(manager.get(video_id.as_deref().unwrap()))
            } else {
                None
            },
        ),
        LiveReminderRequest::List => {
            LiveReminderResponse::List(if trusted_sender && notifications_supported {
                manager.list()
            } else {
                Vec::new()
            })
        }
        LiveReminderRequest::Schedule(reminder) => LiveReminderResponse::Bool(
            trusted_sender
                && notifications_supported
                && is_valid_live_reminder(reminder.as_ref(), now)
                && manager.schedule(to_live_reminder(reminder.as_ref().unwrap())),
        ),
        LiveReminderRequest::Cancel(video_id) => LiveReminderResponse::Bool(
            trusted_sender
                && is_video_id(video_id.as_deref())
                && manager.cancel(video_id.as_deref().unwrap()),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 1_000_000.0;

    fn reminder() -> RawLiveReminder {
        RawLiveReminder {
            video_id: Some("dQw4w9WgXcQ".to_string()),
            start_timestamp: NOW + 1.0,
            notification_title: Some("Live soon".to_string()),
            notification_body: Some("Channel".to_string()),
            thumbnail: None,
        }
    }

    #[derive(Default)]
    struct Manager {
        calls: Vec<String>,
        scheduled: Vec<LiveReminder>,
    }

    impl LiveReminderManager for Manager {
        type Reminder = String;
        fn get(&mut self, video_id: &str) -> String {
            self.calls.push(format!("get {video_id}"));
            video_id.to_string()
        }
        fn list(&mut self) -> Vec<String> {
            self.calls.push("list".to_string());
            vec!["reminder".to_string()]
        }
        fn schedule(&mut self, reminder: LiveReminder) -> bool {
            self.calls.push(format!("schedule {}", reminder.video_id));
            self.scheduled.push(reminder);
            true
        }
        fn cancel(&mut self, video_id: &str) -> bool {
            self.calls.push(format!("cancel {video_id}"));
            true
        }
    }

    fn handle(
        manager: &mut Manager,
        trusted: bool,
        supported: bool,
        request: LiveReminderRequest,
    ) -> LiveReminderResponse<String> {
        handle_live_reminder_request(manager, trusted, supported, NOW, request)
    }

    #[test]
    fn accepts_only_complete_reminders_for_future_streams() {
        assert!(is_valid_live_reminder(Some(&reminder()), NOW));
        let with_thumbnail = RawLiveReminder {
            thumbnail: Some(Some(
                "https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg".to_string(),
            )),
            ..reminder()
        };
        assert!(is_valid_live_reminder(Some(&with_thumbnail), NOW));
        let invalid = [
            None,
            Some(RawLiveReminder {
                video_id: Some("short".to_string()),
                ..reminder()
            }),
            Some(RawLiveReminder {
                video_id: Some("../../etc/pa".to_string()),
                ..reminder()
            }),
            Some(RawLiveReminder {
                start_timestamp: NOW,
                ..reminder()
            }),
            Some(RawLiveReminder {
                start_timestamp: f64::NAN,
                ..reminder()
            }),
            Some(RawLiveReminder {
                notification_title: Some(String::new()),
                ..reminder()
            }),
            Some(RawLiveReminder {
                notification_title: Some("x".repeat(201)),
                ..reminder()
            }),
            Some(RawLiveReminder {
                notification_body: Some("x".repeat(501)),
                ..reminder()
            }),
            Some(RawLiveReminder {
                notification_body: None,
                ..reminder()
            }),
            Some(RawLiveReminder {
                thumbnail: Some(Some("file:///etc/passwd".to_string())),
                ..reminder()
            }),
            Some(RawLiveReminder {
                thumbnail: Some(None),
                ..reminder()
            }),
        ];
        for reminder in &invalid {
            assert!(
                !is_valid_live_reminder(reminder.as_ref(), NOW),
                "{reminder:?}"
            );
        }
    }

    #[test]
    fn forwards_valid_requests_from_opentubex_pages() {
        let mut manager = Manager::default();
        assert_eq!(
            handle(
                &mut manager,
                true,
                true,
                LiveReminderRequest::Get(Some("dQw4w9WgXcQ".to_string()))
            ),
            LiveReminderResponse::Reminder(Some("dQw4w9WgXcQ".to_string()))
        );
        assert_eq!(
            handle(&mut manager, true, true, LiveReminderRequest::List),
            LiveReminderResponse::List(vec!["reminder".to_string()])
        );
        // The store saves reminders as they are, so it receives only the
        // known fields.
        let future = RawLiveReminder {
            start_timestamp: NOW + 60_000.0,
            thumbnail: Some(Some("https://i.ytimg.com/vi/x/mqdefault.jpg".to_string())),
            ..reminder()
        };
        assert_eq!(
            handle(
                &mut manager,
                true,
                true,
                LiveReminderRequest::Schedule(Some(future))
            ),
            LiveReminderResponse::Bool(true)
        );
        assert_eq!(
            handle(
                &mut manager,
                true,
                true,
                LiveReminderRequest::Cancel(Some("dQw4w9WgXcQ".to_string()))
            ),
            LiveReminderResponse::Bool(true)
        );
        assert_eq!(
            manager.calls,
            [
                "get dQw4w9WgXcQ",
                "list",
                "schedule dQw4w9WgXcQ",
                "cancel dQw4w9WgXcQ"
            ]
        );
        assert_eq!(
            manager.scheduled,
            [LiveReminder {
                video_id: "dQw4w9WgXcQ".to_string(),
                start_timestamp: NOW + 60_000.0,
                notification_title: "Live soon".to_string(),
                notification_body: "Channel".to_string(),
                thumbnail: Some("https://i.ytimg.com/vi/x/mqdefault.jpg".to_string()),
            }]
        );
    }

    #[test]
    fn ignores_other_senders_and_invalid_video_ids() {
        let mut manager = Manager::default();
        // An example.com sender and a destroyed frame are both untrusted.
        for _ in 0..2 {
            assert_eq!(
                handle(
                    &mut manager,
                    false,
                    true,
                    LiveReminderRequest::Get(Some("dQw4w9WgXcQ".to_string()))
                ),
                LiveReminderResponse::Reminder(None)
            );
            assert_eq!(
                handle(&mut manager, false, true, LiveReminderRequest::List),
                LiveReminderResponse::List(vec![])
            );
            assert_eq!(
                handle(
                    &mut manager,
                    false,
                    true,
                    LiveReminderRequest::Schedule(Some(reminder()))
                ),
                LiveReminderResponse::Bool(false)
            );
            assert_eq!(
                handle(
                    &mut manager,
                    false,
                    true,
                    LiveReminderRequest::Cancel(Some("dQw4w9WgXcQ".to_string()))
                ),
                LiveReminderResponse::Bool(false)
            );
        }
        // A non-string video ID is not coerced.
        assert_eq!(
            handle(&mut manager, true, true, LiveReminderRequest::Get(None)),
            LiveReminderResponse::Reminder(None)
        );
        assert_eq!(
            handle(
                &mut manager,
                true,
                true,
                LiveReminderRequest::Cancel(Some("invalid".to_string()))
            ),
            LiveReminderResponse::Bool(false)
        );
        assert!(manager.calls.is_empty());
    }

    #[test]
    fn hides_reminders_without_notification_support_but_still_allows_cancelling_them() {
        let mut manager = Manager::default();
        assert_eq!(
            handle(
                &mut manager,
                true,
                false,
                LiveReminderRequest::Get(Some("dQw4w9WgXcQ".to_string()))
            ),
            LiveReminderResponse::Reminder(None)
        );
        assert_eq!(
            handle(&mut manager, true, false, LiveReminderRequest::List),
            LiveReminderResponse::List(vec![])
        );
        let future = RawLiveReminder {
            start_timestamp: NOW + 60_000.0,
            ..reminder()
        };
        assert_eq!(
            handle(
                &mut manager,
                true,
                false,
                LiveReminderRequest::Schedule(Some(future))
            ),
            LiveReminderResponse::Bool(false)
        );
        assert_eq!(
            handle(
                &mut manager,
                true,
                false,
                LiveReminderRequest::Cancel(Some("dQw4w9WgXcQ".to_string()))
            ),
            LiveReminderResponse::Bool(true)
        );
        assert_eq!(manager.calls, ["cancel dQw4w9WgXcQ"]);
    }
}
