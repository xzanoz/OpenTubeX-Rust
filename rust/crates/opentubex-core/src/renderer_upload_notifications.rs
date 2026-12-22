//! Port of `src/renderer/helpers/uploadNotifications.js`.
//!
//! The `renderer_` prefix distinguishes this from `upload_notifications.rs`,
//! which ports `src/main/uploadNotifications.js`.
//!
//! Caller boundary: the Vuex store, the Electron/Android notification
//! bridges, entry normalization, and notification-history collection stay
//! with the caller. This module keeps the pure slice: platform support,
//! where a configuration or report is sent, which channels a feed fetch
//! must include, and how a reported feed splits into upload/collaboration
//! lists.
//!
//! `tests/unit/upload-notifications.test.mjs` covers the main-process and
//! shared modules, not this renderer helper, so the tests below follow the
//! source branches directly.

/// The desktop main process or the Android background worker shows the
/// notifications.
pub fn supports_upload_notifications(is_electron: bool, is_android: bool) -> bool {
    is_electron || is_android
}

/// Where a configuration or an upload report is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationTarget {
    /// Unsupported platform: configuring resolves without sending.
    Unsupported,
    Electron,
    Android,
}

pub fn configure_target(supports: bool, is_electron: bool) -> NotificationTarget {
    if !supports {
        NotificationTarget::Unsupported
    } else if is_electron {
        NotificationTarget::Electron
    } else {
        NotificationTarget::Android
    }
}

/// Reports go to the same bridge; the Android path additionally collects
/// notification history afterwards.
pub fn observe_target(is_electron: bool) -> NotificationTarget {
    if is_electron {
        NotificationTarget::Electron
    } else {
        NotificationTarget::Android
    }
}

pub fn collects_history_after_observe(target: NotificationTarget) -> bool {
    target == NotificationTarget::Android
}

/// Feed types a channel can notify for, as the original's string values.
pub const FEED_TYPES: [&str; 4] = ["videos", "shorts", "live", "posts"];

/// Gate shared by including channels and reporting uploads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NotificationGate {
    pub supports: bool,
    /// `store.getters.getEnableUploadNotifications`
    pub setting_enabled: bool,
    /// A configuration exists and its `enabled` is true.
    pub configuration_enabled: bool,
}

impl NotificationGate {
    fn open(self) -> bool {
        self.supports && self.setting_enabled && self.configuration_enabled
    }
}

/// Adds channels with notifications for the feed type to the set fetched
/// for a subscription feed, even when the current profile filters those
/// channels out. `configured_feed_types` maps channel ID to its configured
/// feed types. When nothing is missing (or the gate is closed) the
/// subscriptions come back unchanged.
pub fn include_notification_channels(
    subscriptions: &[String],
    all_root_subscriptions: &[String],
    configured_feed_types: &[(String, Vec<String>)],
    feed_type: &str,
    gate: NotificationGate,
) -> Vec<String> {
    if !gate.open() {
        return subscriptions.to_vec();
    }
    let missing: Vec<String> = all_root_subscriptions
        .iter()
        .filter(|channel| !subscriptions.contains(channel))
        .filter(|channel| {
            configured_feed_types
                .iter()
                .find(|(id, _)| id == *channel)
                .is_some_and(|(_, feed_types)| feed_types.iter().any(|kind| kind == feed_type))
        })
        .cloned()
        .collect();
    if missing.is_empty() {
        subscriptions.to_vec()
    } else {
        [subscriptions, &missing].concat()
    }
}

/// How a reported feed splits into lists sent to the receiver, as entry
/// indices. `None` when the report is not sent at all: unsupported,
/// disabled, unconfigured, or the channel does not notify for this feed
/// type (the receiver would discard it).
///
/// New entries are the ones before the first known one, and collaborations
/// follow the uploads, so each list is checked on its own; the receiver
/// handles reports in order, so both share one baseline. Entries whose
/// `isCollaboration` is not exactly true count as uploads.
pub fn report_lists(
    is_collaboration: &[bool],
    channel_feed_types: Option<&[String]>,
    feed_type: &str,
    include_collaborations: bool,
    gate: NotificationGate,
) -> Option<Vec<Vec<usize>>> {
    if !gate.supports || !gate.setting_enabled || !gate.configuration_enabled {
        return None;
    }
    let channel_feed_types = channel_feed_types?;
    if !channel_feed_types.iter().any(|kind| kind == feed_type) {
        return None;
    }
    let uploads: Vec<usize> = is_collaboration
        .iter()
        .enumerate()
        .filter(|(_, collaboration)| !**collaboration)
        .map(|(index, _)| index)
        .collect();
    if uploads.len() == is_collaboration.len() {
        return Some(vec![uploads]);
    }
    let mut lists = vec![uploads];
    if include_collaborations {
        lists.push(
            is_collaboration
                .iter()
                .enumerate()
                .filter(|(_, collaboration)| **collaboration)
                .map(|(index, _)| index)
                .collect(),
        );
    }
    Some(lists)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|item| item.to_string()).collect()
    }

    fn open_gate() -> NotificationGate {
        NotificationGate {
            supports: true,
            setting_enabled: true,
            configuration_enabled: true,
        }
    }

    #[test]
    fn support_and_targets_follow_platform() {
        assert!(supports_upload_notifications(true, false));
        assert!(supports_upload_notifications(false, true));
        assert!(!supports_upload_notifications(false, false));
        assert_eq!(
            configure_target(false, true),
            NotificationTarget::Unsupported
        );
        assert_eq!(configure_target(true, true), NotificationTarget::Electron);
        assert_eq!(configure_target(true, false), NotificationTarget::Android);
        assert!(collects_history_after_observe(observe_target(false)));
        assert!(!collects_history_after_observe(observe_target(true)));
    }

    #[test]
    fn missing_notification_channels_are_added() {
        let configured = vec![
            ("UC2".to_string(), strings(&["videos"])),
            ("UC3".to_string(), strings(&["shorts"])),
        ];
        let included = include_notification_channels(
            &strings(&["UC1"]),
            &strings(&["UC1", "UC2", "UC3"]),
            &configured,
            "videos",
            open_gate(),
        );
        assert_eq!(included, strings(&["UC1", "UC2"]));
    }

    #[test]
    fn closed_gate_or_nothing_missing_keeps_subscriptions() {
        let configured = vec![("UC2".to_string(), strings(&["videos"]))];
        for gate in [
            NotificationGate {
                supports: false,
                ..open_gate()
            },
            NotificationGate {
                setting_enabled: false,
                ..open_gate()
            },
            NotificationGate {
                configuration_enabled: false,
                ..open_gate()
            },
        ] {
            assert_eq!(
                include_notification_channels(
                    &strings(&["UC1"]),
                    &strings(&["UC1", "UC2"]),
                    &configured,
                    "videos",
                    gate,
                ),
                strings(&["UC1"])
            );
        }
        // Already included: unchanged, no duplicate.
        assert_eq!(
            include_notification_channels(
                &strings(&["UC1", "UC2"]),
                &strings(&["UC1", "UC2"]),
                &configured,
                "videos",
                open_gate(),
            ),
            strings(&["UC1", "UC2"])
        );
    }

    #[test]
    fn report_splits_collaborations_into_their_own_list() {
        let feed_types = strings(&["videos"]);
        // uploads, then collaborations, newest first
        let entries = [false, false, true, true];
        assert_eq!(
            report_lists(&entries, Some(&feed_types), "videos", true, open_gate()),
            Some(vec![vec![0, 1], vec![2, 3]])
        );
        assert_eq!(
            report_lists(&entries, Some(&feed_types), "videos", false, open_gate()),
            Some(vec![vec![0, 1]])
        );
        // No collaborations: the whole feed is one list.
        assert_eq!(
            report_lists(
                &[false, false],
                Some(&feed_types),
                "videos",
                true,
                open_gate()
            ),
            Some(vec![vec![0, 1]])
        );
    }

    #[test]
    fn unconfigured_or_disabled_reports_are_not_sent() {
        let feed_types = strings(&["shorts"]);
        assert_eq!(
            report_lists(&[false], Some(&feed_types), "videos", true, open_gate()),
            None
        );
        assert_eq!(
            report_lists(&[false], None, "videos", true, open_gate()),
            None
        );
        assert_eq!(
            report_lists(
                &[false],
                Some(&strings(&["videos"])),
                "videos",
                true,
                NotificationGate {
                    setting_enabled: false,
                    ..open_gate()
                },
            ),
            None
        );
    }
}
