//! Pure logic of `NotificationSettings.vue`
//! (`src/renderer/components/Settings/General/NotificationSettings.vue`):
//! which notification sections and rows each platform and mode shows, the
//! option values and label keys, and when turning a notification kind on
//! also asks for the Capacitor notification permission.
//!
//! The component has no direct JavaScript unit test, so the tests below
//! follow the branches of the source. Caller boundary: Vue rendering, i18n
//! translation (including the locale-formatted inactivity period names),
//! the store getters/dispatch, the toast itself, and the Capacitor
//! permission request stay with the caller. `NOTIFICATION_MODES` is inlined
//! from `src/notificationModes.js` (ported in `notification_modes`), the
//! toast positions from `src/renderer/constants/toastPosition.js`, and the
//! inactivity periods from `src/renderer/helpers/lastUploads.js` (ported
//! in `last_uploads`); `supportsNotificationHistory` is the caller's
//! `IS_NATIVE` fact.

/// The notification mode select's values, in display order.
pub const NOTIFICATION_MODE_VALUES: [&str; 4] = ["both", "inApp", "system", "off"];
/// Their label keys, in the same order.
pub const NOTIFICATION_MODE_NAME_KEYS: [&str; 4] = [
    "Settings.General Settings.Notifications.System and In-App",
    "Settings.General Settings.Notifications.In-App Only",
    "Settings.General Settings.Notifications.System Only",
    "Settings.General Settings.Notifications.Off",
];

/// The toast position select's values, in display order.
pub const TOAST_POSITION_VALUES: [&str; 6] = [
    "bottom-left",
    "bottom-center",
    "bottom-right",
    "top-left",
    "top-center",
    "top-right",
];
/// Their label keys, in the same order.
pub const TOAST_POSITION_NAME_KEYS: [&str; 6] = [
    "Settings.Theme Settings.Toast Position.Bottom Left",
    "Settings.Theme Settings.Toast Position.Bottom Center",
    "Settings.Theme Settings.Toast Position.Bottom Right",
    "Settings.Theme Settings.Toast Position.Top Left",
    "Settings.Theme Settings.Toast Position.Top Center",
    "Settings.Theme Settings.Toast Position.Top Right",
];
/// The option icon of each toast position, in the same order.
pub const TOAST_POSITION_ICONS: [[&str; 2]; 6] = [
    ["fas", "arrow-down-left"],
    ["fas", "arrow-down"],
    ["fas", "arrow-down-right"],
    ["fas", "arrow-up-left"],
    ["fas", "arrow-up"],
    ["fas", "arrow-up-right"],
];

/// A stored toast position the select can show; anything else falls back
/// to bottom center, as `normalizeToastPosition` does.
pub fn normalize_toast_position(position: &str) -> &str {
    if TOAST_POSITION_VALUES.contains(&position) {
        position
    } else {
        "bottom-center"
    }
}

/// The inactive-channel select's values: off, then the inactivity periods
/// in days, as strings.
pub const INACTIVE_CHANNEL_NOTIFICATION_VALUES: [&str; 6] = ["0", "30", "90", "180", "365", "730"];

/// How an inactivity period is named before locale formatting: whole years
/// for multiples of 365 days, otherwise rounded months, as
/// `formatInactivityPeriod` computes. The caller formats `(value, unit)`
/// with `Intl.NumberFormat` in the user's locale.
pub fn inactivity_period_name(days: u32) -> (u32, &'static str) {
    if days % 365 == 0 {
        (days / 365, "year")
    } else {
        ((days as f64 / 30.0).round() as u32, "month")
    }
}

/// The facts the section and row visibility reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NotificationSettingsInputs {
    pub using_electron: bool,
    pub is_capacitor: bool,
    pub is_ios: bool,
    /// The stored notification mode is `'off'`.
    pub notifications_off: bool,
    /// Some enabled platform is Twitch.
    pub twitch_enabled: bool,
    /// The build keeps a notification history (`IS_NATIVE`).
    pub supports_notification_history: bool,
    pub only_show_important_toasts: bool,
}

/// Which sections and rows render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotificationSettingsVisibility {
    /// The system notifications section (Electron or Capacitor).
    pub system_section: bool,
    /// The notify-about section, when any of its rows shows.
    pub notify_about_section: bool,
    pub upload_row: bool,
    pub live_row: bool,
    pub inactive_channel_row: bool,
    pub reply_row: bool,
    /// The show-progress-as-notification switch, inside the in-app section.
    pub progress_row: bool,
}

pub fn visibility(inputs: NotificationSettingsInputs) -> NotificationSettingsVisibility {
    // Upload notifications need the desktop main process or the Android
    // background worker, so iOS Capacitor does not show the row.
    let upload_row = ((inputs.is_capacitor && !inputs.is_ios) || inputs.using_electron)
        && !inputs.notifications_off;
    // Like the other upload notifications, hidden while notifications are off.
    let live_row = inputs.twitch_enabled && !inputs.notifications_off;
    // The web build has no notification mode and shows these in the app.
    let inactive_channel_row =
        !(inputs.using_electron || inputs.is_capacitor) || !inputs.notifications_off;
    let reply_row = inputs.supports_notification_history && !inputs.notifications_off;
    NotificationSettingsVisibility {
        system_section: inputs.using_electron || inputs.is_capacitor,
        notify_about_section: reply_row || upload_row || inactive_channel_row || live_row,
        upload_row,
        live_row,
        inactive_channel_row,
        reply_row,
        progress_row: !inputs.is_capacitor && !inputs.only_show_important_toasts,
    }
}

/// What toggling a notification kind does besides dispatching its setting:
/// whether the Capacitor permission is also requested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToggleEffect {
    pub request_capacitor_permission: bool,
}

/// Turning Twitch live notifications on asks for the permission when a
/// followed channel is on Twitch, like following one with notifications on.
pub fn update_live_notifications(
    is_capacitor: bool,
    value: bool,
    followed_platforms: &[&str],
) -> ToggleEffect {
    ToggleEffect {
        request_capacitor_permission: is_capacitor
            && value
            && followed_platforms.contains(&"twitch"),
    }
}

/// Turning comment reply notifications on asks for the permission.
pub fn update_reply_notifications(is_capacitor: bool, value: bool) -> ToggleEffect {
    ToggleEffect {
        request_capacitor_permission: is_capacitor && value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> NotificationSettingsInputs {
        NotificationSettingsInputs::default()
    }

    #[test]
    fn web_shows_inactive_channels_but_no_system_section() {
        let shown = visibility(inputs());
        assert!(!shown.system_section);
        assert!(shown.inactive_channel_row);
        assert!(shown.notify_about_section);
        assert!(!shown.upload_row);
        assert!(!shown.live_row);
        assert!(!shown.reply_row);
        assert!(shown.progress_row);
    }

    #[test]
    fn electron_shows_system_and_upload_rows() {
        let shown = visibility(NotificationSettingsInputs {
            using_electron: true,
            supports_notification_history: true,
            twitch_enabled: true,
            ..inputs()
        });
        assert!(shown.system_section);
        assert!(shown.upload_row);
        assert!(shown.live_row);
        assert!(shown.inactive_channel_row);
        assert!(shown.reply_row);
        assert!(shown.notify_about_section);
    }

    #[test]
    fn ios_capacitor_hides_the_upload_row() {
        let android = visibility(NotificationSettingsInputs {
            is_capacitor: true,
            ..inputs()
        });
        assert!(android.upload_row);
        assert!(!android.progress_row);

        let ios = visibility(NotificationSettingsInputs {
            is_capacitor: true,
            is_ios: true,
            ..inputs()
        });
        assert!(ios.system_section);
        assert!(!ios.upload_row);
    }

    #[test]
    fn notifications_off_hides_the_notify_about_section() {
        let shown = visibility(NotificationSettingsInputs {
            using_electron: true,
            supports_notification_history: true,
            twitch_enabled: true,
            notifications_off: true,
            ..inputs()
        });
        assert!(shown.system_section);
        assert!(!shown.upload_row);
        assert!(!shown.live_row);
        assert!(!shown.inactive_channel_row);
        assert!(!shown.reply_row);
        assert!(!shown.notify_about_section);
    }

    #[test]
    fn only_important_toasts_hide_the_progress_row() {
        assert!(
            !visibility(NotificationSettingsInputs {
                only_show_important_toasts: true,
                ..inputs()
            })
            .progress_row
        );
    }

    #[test]
    fn toast_position_falls_back_to_bottom_center() {
        assert_eq!(normalize_toast_position("top-right"), "top-right");
        assert_eq!(normalize_toast_position("middle"), "bottom-center");
        assert_eq!(normalize_toast_position(""), "bottom-center");
    }

    #[test]
    fn inactivity_periods_name_months_and_years() {
        assert_eq!(inactivity_period_name(30), (1, "month"));
        assert_eq!(inactivity_period_name(90), (3, "month"));
        assert_eq!(inactivity_period_name(180), (6, "month"));
        assert_eq!(inactivity_period_name(365), (1, "year"));
        assert_eq!(inactivity_period_name(730), (2, "year"));
        assert_eq!(
            INACTIVE_CHANNEL_NOTIFICATION_VALUES,
            ["0", "30", "90", "180", "365", "730"]
        );
    }

    #[test]
    fn live_notifications_ask_permission_only_for_followed_twitch() {
        assert!(
            update_live_notifications(true, true, &["youtube", "twitch"])
                .request_capacitor_permission
        );
        assert!(!update_live_notifications(true, true, &["youtube"]).request_capacitor_permission);
        assert!(!update_live_notifications(true, false, &["twitch"]).request_capacitor_permission);
        assert!(!update_live_notifications(false, true, &["twitch"]).request_capacitor_permission);
    }

    #[test]
    fn reply_notifications_ask_permission_when_turned_on() {
        assert!(update_reply_notifications(true, true).request_capacitor_permission);
        assert!(!update_reply_notifications(true, false).request_capacitor_permission);
        assert!(!update_reply_notifications(false, true).request_capacitor_permission);
    }

    #[test]
    fn option_values_and_keys_line_up() {
        assert_eq!(
            NOTIFICATION_MODE_VALUES.len(),
            NOTIFICATION_MODE_NAME_KEYS.len()
        );
        assert_eq!(TOAST_POSITION_VALUES.len(), TOAST_POSITION_NAME_KEYS.len());
        assert_eq!(TOAST_POSITION_VALUES.len(), TOAST_POSITION_ICONS.len());
        assert_eq!(NOTIFICATION_MODE_VALUES[3], "off");
    }
}
