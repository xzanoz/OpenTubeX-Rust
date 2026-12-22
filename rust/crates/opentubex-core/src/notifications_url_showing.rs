//! Showing URL notifications in `src/main/notifications.js`:
//! `showUrlNotification`, `showSystemUrlNotification`, and
//! `markBackgroundTabNotificationsRead`. The history, targets,
//! truncation, and active-notification set are already ported in
//! `notifications`; that module names neither `showUrlNotification`
//! nor `showSystemUrlNotification`, so this showing sequence was not
//! yet ported.
//!
//! Caller boundary: Electron windows and `Notification`, IPC, image
//! loading, and the history files stay with the caller, which
//! performs each step these plans name. Notifications are opaque IDs.
//! There is no direct JavaScript unit test for this module, so the
//! tests below follow the branches of the source.

/// The log line when recording or showing a URL notification fails.
/// The failure is swallowed after logging, so callers never see it.
pub const SHOW_FAILED_LOG: &str = "Failed to show a notification";
/// The log line when marking a background tab's news read fails,
/// likewise swallowed.
pub const MARK_READ_FAILED_LOG: &str = "Failed to mark the news of a background tab read";

/// One URL notification as `showUrlNotification` receives it. The
/// title and body arrive already truncated by the IPC handlers;
/// `silent` defaults to false, and the thumbnail and creation time
/// are optional.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UrlNotification<'a> {
    pub title: &'a str,
    pub body: &'a str,
    pub url: &'a str,
    pub silent: bool,
    pub thumbnail: Option<&'a str>,
    pub created_at: Option<i64>,
}

/// What `showUrlNotification` hands the notifier: the history fields,
/// plus a system-notification callback that carries only the display
/// fields and the URL, not the history target or creation time. The
/// callback is only invoked with whether the notification is still
/// wanted once its thumbnail has loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemNotificationRequest<'a> {
    pub title: &'a str,
    pub body: &'a str,
    pub url: &'a str,
    pub silent: bool,
    pub thumbnail: Option<&'a str>,
}

pub fn system_request<'a>(notification: &UrlNotification<'a>) -> SystemNotificationRequest<'a> {
    SystemNotificationRequest {
        title: notification.title,
        body: notification.body,
        url: notification.url,
        silent: notification.silent,
        thumbnail: notification.thumbnail,
    }
}

/// The `showSystemUrlNotification` sequence. Native support is
/// checked before anything loads, so an unsupported platform never
/// fetches the thumbnail. The icon loads next, and only then is
/// `isWanted` asked, as notifications may have been turned off while
/// it loaded. The notification is built with the icon only when one
/// loaded, tracked as active, given once-only close and click
/// handlers, and shown last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowStep {
    CheckNativeSupport,
    LoadIcon,
    CheckStillWanted,
    BuildNotification,
    TrackActive,
    RegisterOnceHandlers,
    Show,
}

pub const SHOW_STEPS: [ShowStep; 7] = [
    ShowStep::CheckNativeSupport,
    ShowStep::LoadIcon,
    ShowStep::CheckStillWanted,
    ShowStep::BuildNotification,
    ShowStep::TrackActive,
    ShowStep::RegisterOnceHandlers,
    ShowStep::Show,
];

/// Whether the sequence proceeds past each gate, and whether the
/// built notification carries an icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShowPlan {
    pub loads_icon: bool,
    pub builds_notification: bool,
    pub includes_icon: bool,
    pub shows: bool,
}

pub fn show_plan(supports_native: bool, icon_loaded: bool, still_wanted: bool) -> ShowPlan {
    if !supports_native {
        return ShowPlan {
            loads_icon: false,
            builds_notification: false,
            includes_icon: false,
            shows: false,
        };
    }
    let builds = still_wanted;
    ShowPlan {
        loads_icon: true,
        builds_notification: builds,
        includes_icon: builds && icon_loaded,
        shows: builds,
    }
}

/// What the once-only handlers do. Both forget the notification;
/// only a click also opens its URL. Because the handlers are
/// once-only, a click after a close (or the reverse) does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandlerEffect {
    pub forget_active: bool,
    pub open_url: bool,
}

pub const CLOSE_EFFECT: HandlerEffect = HandlerEffect {
    forget_active: true,
    open_url: false,
};
pub const CLICK_EFFECT: HandlerEffect = HandlerEffect {
    forget_active: true,
    open_url: true,
};

/// A history entry reduced to what
/// `markBackgroundTabNotificationsRead` reads. Whether the entry is
/// about the tab's route is the caller's `isNotificationAboutRoute`
/// fact (ported with the history targets).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackgroundEntry<'a> {
    pub id: &'a str,
    pub read: bool,
    pub about_route: bool,
}

/// The entries a newly shown background tab marks read: its unread
/// news, marked in parallel. Entries already read and news about
/// other routes are left alone; the page itself leaves this for when
/// the tab is selected.
pub fn background_tab_read_ids<'a>(entries: &[BackgroundEntry<'a>]) -> Vec<&'a str> {
    entries
        .iter()
        .filter(|entry| !entry.read && entry.about_route)
        .map(|entry| entry.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notification() -> UrlNotification<'static> {
        UrlNotification {
            title: "Title",
            body: "Body",
            url: "https://example.com/watch?v=abc",
            silent: true,
            thumbnail: Some("https://example.com/thumb.jpg"),
            created_at: Some(1_700_000_000_000),
        }
    }

    #[test]
    fn the_system_request_carries_only_display_fields() {
        let request = system_request(&notification());
        assert_eq!(request.title, "Title");
        assert_eq!(request.url, "https://example.com/watch?v=abc");
        assert!(request.silent);
        assert_eq!(request.thumbnail, Some("https://example.com/thumb.jpg"));
    }

    #[test]
    fn unsupported_native_notifications_never_load_the_icon() {
        let plan = show_plan(false, true, true);
        assert!(!plan.loads_icon);
        assert!(!plan.builds_notification);
        assert!(!plan.shows);
    }

    #[test]
    fn an_unwanted_notification_is_dropped_after_the_icon_loads() {
        let plan = show_plan(true, true, false);
        assert!(plan.loads_icon);
        assert!(!plan.builds_notification);
        assert!(!plan.includes_icon);
        assert!(!plan.shows);
    }

    #[test]
    fn a_wanted_notification_shows_with_or_without_an_icon() {
        let with_icon = show_plan(true, true, true);
        assert!(with_icon.includes_icon);
        assert!(with_icon.shows);
        let without_icon = show_plan(true, false, true);
        assert!(!without_icon.includes_icon);
        assert!(without_icon.shows);
    }

    #[test]
    fn showing_is_the_last_step() {
        assert_eq!(SHOW_STEPS[0], ShowStep::CheckNativeSupport);
        assert_eq!(SHOW_STEPS[SHOW_STEPS.len() - 1], ShowStep::Show);
        let wanted = SHOW_STEPS
            .iter()
            .position(|step| *step == ShowStep::CheckStillWanted)
            .unwrap();
        let load = SHOW_STEPS
            .iter()
            .position(|step| *step == ShowStep::LoadIcon)
            .unwrap();
        assert!(load < wanted);
    }

    #[test]
    fn only_a_click_opens_the_url() {
        assert_eq!(
            CLOSE_EFFECT,
            HandlerEffect {
                forget_active: true,
                open_url: false,
            }
        );
        assert_eq!(
            CLICK_EFFECT,
            HandlerEffect {
                forget_active: true,
                open_url: true,
            }
        );
        assert_eq!(SHOW_FAILED_LOG, "Failed to show a notification");
    }

    #[test]
    fn a_background_tab_marks_only_its_unread_news_read() {
        let entries = vec![
            BackgroundEntry {
                id: "a",
                read: false,
                about_route: true,
            },
            BackgroundEntry {
                id: "b",
                read: true,
                about_route: true,
            },
            BackgroundEntry {
                id: "c",
                read: false,
                about_route: false,
            },
            BackgroundEntry {
                id: "d",
                read: false,
                about_route: true,
            },
        ];
        assert_eq!(background_tab_read_ids(&entries), vec!["a", "d"]);
        assert_eq!(
            MARK_READ_FAILED_LOG,
            "Failed to mark the news of a background tab read"
        );
    }
}
