//! Port of `collectNotificationHistory` and `openNotificationEntry` from
//! `src/renderer/helpers/notificationHistory.js`, with `getUploadTarget`
//! (upload kinds) from `src/notificationHistory.js` and
//! `showsInAppNotifications` from `src/notificationModes.js` inlined.
//! The unit tests below mirror `tests/unit/notification-collection.test.mjs`.
//!
//! Android's queued uploads, the Capacitor history store, reminders,
//! toasts, and store dispatch/commit stay with the caller, which runs one
//! collection pass between [`NotificationCollector::request`] and
//! [`NotificationCollector::finish_pass`] and performs the
//! [`OpenNotificationEffect`]s. Twitch, RSS, and comment feed targets are
//! resolved by their own helpers in JavaScript and are not covered here;
//! they yield no target.

/// Where an upload notification leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadTarget {
    pub kind: String,
    pub path: String,
    pub query: Vec<(String, String)>,
}

/// The target of an Android upload notification, or `None` for an ID that
/// cannot be one (`/^[\w-]+$/`).
pub fn get_upload_target(feed_type: &str, id: &str, live: bool) -> Option<UploadTarget> {
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    Some(match feed_type {
        "posts" => UploadTarget {
            kind: "post".to_string(),
            path: format!("/post/{id}"),
            query: Vec::new(),
        },
        "shorts" => UploadTarget {
            kind: "short".to_string(),
            path: format!("/watch/{id}"),
            query: vec![("short".to_string(), "true".to_string())],
        },
        _ => UploadTarget {
            kind: if live { "live" } else { "video" }.to_string(),
            path: format!("/watch/{id}"),
            query: Vec::new(),
        },
    })
}

/// Whether the notification mode shows in-app notifications.
pub fn shows_in_app_notifications(mode: &str) -> bool {
    mode == "both" || mode == "inApp"
}

/// An upload Android queued while the app was closed or visible.
#[derive(Clone, Debug, PartialEq)]
pub struct QueuedUpload {
    pub feed_type: String,
    pub id: String,
    pub live: bool,
    pub title: Option<String>,
    pub body: Option<String>,
    pub created_at: Option<f64>,
    pub in_app: bool,
    pub thumbnail: Option<String>,
}

/// An upload the user opened or dismissed in Android.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DismissedUpload {
    pub feed_type: String,
    pub id: String,
    pub live: bool,
}

/// A history entry addition, as handed to the Capacitor store.
#[derive(Clone, Debug, PartialEq)]
pub struct NotificationAddition {
    pub title: String,
    pub body: String,
    pub created_at: f64,
    pub kind: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub thumbnail: Option<String>,
    pub in_app: bool,
}

/// A stored history entry.
#[derive(Clone, Debug, PartialEq)]
pub struct NotificationEntry {
    pub id: String,
    pub read: bool,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub created_at: f64,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub thumbnail: Option<String>,
}

impl NotificationEntry {
    fn query_value(&self, key: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }
}

/// One collection pass: adds the notifications the mobile system showed
/// without the app, shows the uploads Android left to the app because it
/// was visible, and marks the ones the user opened or dismissed in the
/// system read. `notification_mode` is read after the uploads are added,
/// as the mode may have changed while Android handed them over.
pub fn collect_once(
    notifications: &[QueuedUpload],
    dismissed: &[DismissedUpload],
    notification_mode: &str,
    collect_reminders: &mut dyn FnMut(),
    add: &mut dyn FnMut(&[NotificationAddition]) -> Vec<NotificationEntry>,
    mark_targets_read: &mut dyn FnMut(&[UploadTarget]),
    show_toast: &mut dyn FnMut(&NotificationEntry),
) {
    collect_reminders();
    let additions: Vec<NotificationAddition> = notifications
        .iter()
        .filter_map(|upload| {
            let target = get_upload_target(&upload.feed_type, &upload.id, upload.live)?;
            let title = upload.title.clone()?;
            let body = upload.body.clone()?;
            let created_at = upload.created_at.filter(|at| at.is_finite())?;
            Some(NotificationAddition {
                title,
                body,
                created_at,
                kind: target.kind,
                path: target.path,
                query: target.query,
                thumbnail: upload.thumbnail.clone(),
                in_app: upload.in_app,
            })
        })
        .collect();
    let in_app: Vec<String> = additions
        .iter()
        .filter(|addition| addition.in_app)
        .map(|addition| format!("{} {}", addition.path, addition.created_at))
        .collect();
    let entries = add(&additions);
    // Android records system notifications the user opened or dismissed
    // after showing them, so their entries exist by now.
    let handled: Vec<UploadTarget> = dismissed
        .iter()
        .filter_map(|upload| get_upload_target(&upload.feed_type, &upload.id, upload.live))
        .collect();
    if !handled.is_empty() {
        mark_targets_read(&handled);
    }
    // Notifications may have changed mode while Android handed the uploads over.
    if !shows_in_app_notifications(notification_mode) {
        return;
    }
    for entry in &entries {
        // Read entries were dismissed on another device.
        if !entry.read && in_app.contains(&format!("{} {}", entry.path, entry.created_at)) {
            show_toast(entry);
        }
    }
}

/// The coalescing state of `collectNotificationHistory`: a collection
/// requested while one runs runs again afterwards, taking what Android
/// queued meanwhile, instead of being dropped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NotificationCollector {
    collecting: bool,
    collect_again: bool,
}

impl NotificationCollector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Requests a collection. `true` when the caller starts the pass loop;
    /// `false` when a running pass will repeat for this request. On
    /// non-Capacitor platforms JavaScript resolves without collecting;
    /// the caller gates on that before requesting.
    pub fn request(&mut self) -> bool {
        if self.collecting {
            // Android may have queued more since the running pass took its queue.
            self.collect_again = true;
            return false;
        }
        self.collecting = true;
        true
    }

    /// Ends one pass; `true` when another pass runs for a request that
    /// arrived meanwhile. Call [`NotificationCollector::finish`] after
    /// the last pass (also on error, as JavaScript's `finally` does).
    pub fn finish_pass(&mut self) -> bool {
        let again = self.collect_again;
        self.collect_again = false;
        again
    }

    pub fn finish(&mut self) {
        self.collecting = false;
        self.collect_again = false;
    }
}

// These notifications show the title of what they lead to as their body.
const BODY_IS_TITLE_KINDS: [&str; 4] = ["video", "short", "live", "feed-item"];

/// The title for a tab opened from the entry, which keeps it while unloaded.
pub fn get_notification_tab_title(entry: &NotificationEntry) -> Option<String> {
    if BODY_IS_TITLE_KINDS.contains(&entry.kind.as_str()) && !entry.body.is_empty() {
        Some(entry.body.clone())
    } else {
        None
    }
}

/// What opening an entry asks the caller to do, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenNotificationEffect {
    MarkRead(String),
    /// `store.dispatch('showSettingsWindow', section)`.
    ShowSettingsWindow(Option<String>),
    /// `store.commit('setSettingsWindowSection', value)`.
    SetSettingsWindowSection(SettingsSection),
    /// The update handler, with the entry's version.
    ShowUpdate(Option<String>),
    /// `store.dispatch('hideSettingsWindow')`.
    HideSettingsWindow,
    /// `openInternalPath` in a new tab.
    OpenInternalPath {
        path: String,
        query: Vec<(String, String)>,
        title: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    Section(Option<String>),
    SectionSubpage { section: String, subpage: String },
}

/// Opens the entry's view, or its page in a new tab, so it does not
/// replace the page in use.
pub fn open_notification_entry(entry: &NotificationEntry) -> Vec<OpenNotificationEffect> {
    let mut effects = Vec::new();
    if !entry.read {
        effects.push(OpenNotificationEffect::MarkRead(entry.id.clone()));
    }
    match entry.path.as_str() {
        "/downloads" => {
            effects.push(OpenNotificationEffect::ShowSettingsWindow(Some(
                "downloads".to_string(),
            )));
        }
        "/settings" => {
            let section = entry.query_value("section").map(str::to_string);
            let value = match (&section, entry.query_value("subpage")) {
                (Some(section), Some(subpage)) => SettingsSection::SectionSubpage {
                    section: section.clone(),
                    subpage: subpage.to_string(),
                },
                _ => SettingsSection::Section(section),
            };
            effects.push(OpenNotificationEffect::SetSettingsWindowSection(value));
            effects.push(OpenNotificationEffect::ShowSettingsWindow(None));
        }
        "/update" => {
            effects.push(OpenNotificationEffect::ShowUpdate(
                entry.query_value("version").map(str::to_string),
            ));
        }
        _ => {
            // A toast can be opened while settings cover the page it navigates.
            effects.push(OpenNotificationEffect::HideSettingsWindow);
            effects.push(OpenNotificationEffect::OpenInternalPath {
                path: entry.path.clone(),
                query: entry.query.clone(),
                title: get_notification_tab_title(entry),
            });
        }
    }
    effects
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upload(id: &str) -> QueuedUpload {
        QueuedUpload {
            feed_type: "videos".to_string(),
            id: id.to_string(),
            live: false,
            title: Some("New video".to_string()),
            body: Some(id.to_string()),
            created_at: Some(1.0),
            in_app: true,
            thumbnail: None,
        }
    }

    /// The stubbed Capacitor store of the JS test.
    struct Store {
        added: Vec<NotificationAddition>,
        marked_read: Vec<UploadTarget>,
        read_elsewhere: Vec<String>,
        toasts: Vec<String>,
    }

    impl Store {
        fn new() -> Self {
            Self {
                added: Vec::new(),
                marked_read: Vec::new(),
                read_elsewhere: Vec::new(),
                toasts: Vec::new(),
            }
        }

        fn collect(
            &mut self,
            notifications: &[QueuedUpload],
            dismissed: &[DismissedUpload],
            mode: &str,
        ) {
            let read_elsewhere = self.read_elsewhere.clone();
            let mut added = Vec::new();
            let mut marked = Vec::new();
            let mut toasts = Vec::new();
            collect_once(
                notifications,
                dismissed,
                mode,
                &mut || {},
                &mut |additions| {
                    added.extend(additions.iter().cloned());
                    additions
                        .iter()
                        .enumerate()
                        .map(|(index, addition)| NotificationEntry {
                            id: index.to_string(),
                            read: read_elsewhere.contains(&addition.body),
                            kind: addition.kind.clone(),
                            title: addition.title.clone(),
                            body: addition.body.clone(),
                            created_at: addition.created_at,
                            path: addition.path.clone(),
                            query: addition.query.clone(),
                            thumbnail: addition.thumbnail.clone(),
                        })
                        .collect()
                },
                &mut |targets| marked.extend(targets.iter().cloned()),
                &mut |entry| toasts.push(entry.body.clone()),
            );
            self.added.extend(added);
            self.marked_read.extend(marked);
            self.toasts.extend(toasts);
        }
    }

    #[test]
    fn a_collection_requested_while_one_runs_also_takes_what_android_queued_meanwhile() {
        let mut collector = NotificationCollector::new();
        let mut store = Store::new();
        assert!(collector.request());
        // The running pass already took the queue when Android adds the next upload.
        assert!(!collector.request());
        store.collect(&[upload("first")], &[], "both");
        assert!(
            collector.finish_pass(),
            "the queued request runs another pass"
        );
        store.collect(&[upload("second")], &[], "both");
        assert!(!collector.finish_pass());
        collector.finish();
        let bodies: Vec<&str> = store.added.iter().map(|a| a.body.as_str()).collect();
        assert_eq!(bodies, vec!["first", "second"]);
    }

    #[test]
    fn uploads_left_to_the_app_show_no_toast_once_notifications_are_off() {
        let mut store = Store::new();
        // The user turns notifications off while the pass waits for Android;
        // the mode is read after the additions, so "off" suppresses toasts.
        store.collect(&[upload("third")], &[], "off");
        assert!(store.toasts.is_empty());
        assert_eq!(store.added.len(), 1);
    }

    #[test]
    fn opening_a_notification_from_settings_closes_them_unless_it_leads_there() {
        let entry = |path: &str, query: Vec<(String, String)>| NotificationEntry {
            id: "1".to_string(),
            read: true,
            kind: "video".to_string(),
            title: String::new(),
            body: String::new(),
            created_at: 1.0,
            path: path.to_string(),
            query,
            thumbnail: None,
        };
        assert_eq!(
            open_notification_entry(&entry("/watch/abc", Vec::new())),
            vec![
                OpenNotificationEffect::HideSettingsWindow,
                OpenNotificationEffect::OpenInternalPath {
                    path: "/watch/abc".to_string(),
                    query: Vec::new(),
                    title: None,
                },
            ]
        );
        assert_eq!(
            open_notification_entry(&entry("/downloads", Vec::new())),
            vec![OpenNotificationEffect::ShowSettingsWindow(Some(
                "downloads".to_string()
            ))]
        );
        assert_eq!(
            open_notification_entry(&entry(
                "/settings",
                vec![("section".to_string(), "sync".to_string())]
            )),
            vec![
                OpenNotificationEffect::SetSettingsWindowSection(SettingsSection::Section(Some(
                    "sync".to_string()
                ))),
                OpenNotificationEffect::ShowSettingsWindow(None),
            ]
        );
    }

    #[test]
    fn uploads_opened_or_dismissed_in_android_are_marked_read_after_adding() {
        let mut store = Store::new();
        let dismissed = vec![
            DismissedUpload {
                feed_type: "videos".into(),
                id: "fourth".into(),
                live: false,
            },
            DismissedUpload {
                feed_type: "shorts".into(),
                id: "fifth".into(),
                live: false,
            },
            DismissedUpload {
                feed_type: "videos".into(),
                id: "../invalid".into(),
                live: false,
            },
        ];
        store.collect(&[upload("fourth")], &dismissed, "both");
        let bodies: Vec<&str> = store.added.iter().map(|a| a.body.as_str()).collect();
        assert_eq!(bodies, vec!["fourth"]);
        assert_eq!(
            store.marked_read,
            vec![
                UploadTarget {
                    kind: "video".into(),
                    path: "/watch/fourth".into(),
                    query: Vec::new()
                },
                UploadTarget {
                    kind: "short".into(),
                    path: "/watch/fifth".into(),
                    query: vec![("short".into(), "true".into())],
                },
            ]
        );
    }

    #[test]
    fn uploads_another_device_already_dismissed_show_no_toast() {
        let mut store = Store::new();
        store.read_elsewhere.push("sixth".to_string());
        store.collect(&[upload("sixth"), upload("seventh")], &[], "both");
        // One toast, for the seventh upload only.
        assert_eq!(store.toasts, vec!["seventh".to_string()]);
    }

    #[test]
    fn unread_entries_are_marked_read_on_open() {
        let entry = NotificationEntry {
            id: "9".to_string(),
            read: false,
            kind: "video".to_string(),
            title: "New video".to_string(),
            body: "A title".to_string(),
            created_at: 1.0,
            path: "/watch/abc".to_string(),
            query: Vec::new(),
            thumbnail: None,
        };
        let effects = open_notification_entry(&entry);
        assert_eq!(
            effects[0],
            OpenNotificationEffect::MarkRead("9".to_string())
        );
        assert_eq!(
            get_notification_tab_title(&entry),
            Some("A title".to_string())
        );
    }
}
