//! The row metadata of `NotificationSettings.vue`
//! (`src/renderer/components/Settings/General/NotificationSettings.vue`)
//! that `notification_settings` left in the template: each section's
//! title and icon, each row's title, tooltip or description, icon,
//! control kind, and setting key, plus the details buttons under two
//! rows and the watched-comments prompt. Which sections and rows
//! render is `notification_settings::visibility`; the option values
//! and name keys are there too.
//!
//! Caller boundary: Vue rendering, i18n translation of the keys, the
//! store getters and dispatch, the toast itself, and the Capacitor
//! permission request stay with the caller, which supplies the
//! visibility flags. `None` is an attribute the template does not
//! set on that row. There is no direct JavaScript unit test for this
//! component, so the tests follow the template branches.

/// Class on the rows container inside every section.
pub const ROWS_CLASS: &str = "settingsRows";
/// Class on a button in a row's details slot, below the row's text.
pub const DETAILS_BUTTON_CLASS: &str = "rowDetailsButton";
/// Topic of the related-settings link closing the notify-about
/// section.
pub const RELATED_TOPIC: &str = "notifications";

/// One settings section, in template order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub title_key: &'static str,
    pub icon: [&'static str; 2],
}

/// The system notifications section, Electron and Capacitor only.
pub const SYSTEM_SECTION: Section = Section {
    title_key: "Settings.General Settings.Sections.System Notifications",
    icon: ["fas", "display"],
};
/// The in-app notifications section, always shown.
pub const IN_APP_SECTION: Section = Section {
    title_key: "Settings.General Settings.Sections.In-App Notifications",
    icon: ["fas", "message"],
};
/// The notify-about section, shown when any of its rows shows.
pub const NOTIFY_ABOUT_SECTION: Section = Section {
    title_key: "Settings.General Settings.Sections.Notify About",
    icon: ["fas", "bell"],
};

/// What control a row carries. A switch row is the shared
/// `FtSettingSwitchRow`, which needs only its setting; the others
/// spell their control out in the template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowControl {
    Select,
    Switch,
    SwitchRow,
}

/// One settings row, in template order within its section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub section: &'static str,
    pub title_key: &'static str,
    pub tooltip_key: Option<&'static str>,
    pub description_key: Option<&'static str>,
    pub icon: [&'static str; 2],
    pub control: RowControl,
    /// The setting the control writes; the toast position select
    /// dispatches through its own handler instead.
    pub setting_key: Option<&'static str>,
    /// The store action a change dispatches, when the template names
    /// one directly rather than through the setting key.
    pub dispatch: Option<&'static str>,
}

const fn row(
    section: &'static str,
    title_key: &'static str,
    icon: [&'static str; 2],
    control: RowControl,
    setting_key: Option<&'static str>,
) -> Row {
    Row {
        section,
        title_key,
        tooltip_key: None,
        description_key: None,
        icon,
        control,
        setting_key,
        dispatch: None,
    }
}

/// The notification mode row, the system section's only row.
pub const MODE_ROW: Row = Row {
    tooltip_key: Some("Tooltips.General Settings.Notifications"),
    dispatch: Some("updateNotificationMode"),
    ..row(
        "system",
        "Settings.General Settings.Notifications.Notifications",
        ["fas", "bell"],
        RowControl::Select,
        Some("notificationMode"),
    )
};

/// The toast position row, with the test-toast button in its details.
pub const TOAST_POSITION_ROW: Row = row(
    "in-app",
    "Settings.Theme Settings.Toast Position.Toast Position",
    ["fas", "message"],
    RowControl::Select,
    Some("toastPosition"),
);

/// The toast timeout indicator switch row.
pub const TOAST_TIMEOUT_ROW: Row = row(
    "in-app",
    "Settings.Theme Settings.Show Toast Timeout Indicator",
    ["fas", "clock"],
    RowControl::SwitchRow,
    Some("showToastTimeoutIndicator"),
);

/// The only-important-toasts switch row.
pub const ONLY_IMPORTANT_ROW: Row = Row {
    tooltip_key: Some("Tooltips.Theme Settings.Only Show Important Notifications"),
    ..row(
        "in-app",
        "Settings.Theme Settings.Only Show Important Notifications",
        ["fas", "bell-slash"],
        RowControl::SwitchRow,
        Some("onlyShowImportantToasts"),
    )
};

/// The show-progress switch, hidden on Capacitor and while only
/// important toasts show.
pub const PROGRESS_ROW: Row = Row {
    tooltip_key: Some("Tooltips.Theme Settings.Show Progress as Notification"),
    dispatch: Some("updateShowProgressBarToast"),
    ..row(
        "in-app",
        "Settings.Theme Settings.Show Progress as Notification",
        ["fas", "bars-progress"],
        RowControl::Switch,
        Some("showProgressBarToast"),
    )
};

/// The new-uploads switch row of the notify-about section.
pub const UPLOAD_ROW: Row = Row {
    tooltip_key: Some("Tooltips.Subscription Settings.Notify About New Uploads"),
    ..row(
        "notify-about",
        "Settings.Subscription Settings.Notify About New Uploads",
        ["fas", "bell"],
        RowControl::SwitchRow,
        Some("enableUploadNotifications"),
    )
};

/// The Twitch live switch. Its explanation is a description under
/// the title, not a tooltip, and its change runs the component's
/// own handler so the Capacitor permission can be requested.
pub const LIVE_ROW: Row = Row {
    description_key: Some("Tooltips.Subscription Settings.Twitch Notify When Live"),
    ..row(
        "notify-about",
        "Settings.Subscription Settings.Platforms.Notify When Live",
        ["fab", "twitch"],
        RowControl::Switch,
        Some("twitchLiveNotifications"),
    )
};

/// The inactive-channels select. Its values are strings in the
/// template and are dispatched as a number.
pub const INACTIVE_ROW: Row = Row {
    description_key: Some("Tooltips.Subscription Settings.Notify About Inactive Channels"),
    dispatch: Some("updateInactiveChannelNotificationDays"),
    ..row(
        "notify-about",
        "Settings.Subscription Settings.Notify About Inactive Channels",
        ["fas", "clock"],
        RowControl::Select,
        Some("inactiveChannelNotificationDays"),
    )
};

/// Whether the inactive-channels dispatch converts its string value
/// with `Number(...)` before dispatching, as the template does.
pub const INACTIVE_DISPATCH_AS_NUMBER: bool = true;

/// The reply notifications switch, with the watched-comments button
/// in its details while replies notify.
pub const REPLY_ROW: Row = Row {
    tooltip_key: Some("Tooltips.General Settings.Reply Notifications"),
    ..row(
        "notify-about",
        "Settings.General Settings.Reply Notifications",
        ["fas", "comment"],
        RowControl::Switch,
        Some("commentReplyNotifications"),
    )
};

/// A button in a row's details slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DetailsButton {
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    pub class: &'static str,
}

/// The test-toast button under the toast position row, always shown
/// with that row.
pub const TEST_TOAST_BUTTON: DetailsButton = DetailsButton {
    label_key: "Settings.Theme Settings.Toast Position.Test Toast",
    icon: ["fas", "message"],
    class: DETAILS_BUTTON_CLASS,
};

/// The watched-comments button under the reply row, shown only
/// while comment reply notifications are on; it opens the
/// watched-comments prompt, whose close clears that open flag.
pub const WATCHED_COMMENTS_BUTTON: DetailsButton = DetailsButton {
    label_key: "Settings.General Settings.Watched Comments",
    icon: ["fas", "bell"],
    class: DETAILS_BUTTON_CLASS,
};

/// The visibility flags the template reads, as decided by
/// `notification_settings::visibility`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowVisibility {
    pub system_section: bool,
    pub notify_about_section: bool,
    pub upload_row: bool,
    pub live_row: bool,
    pub inactive_channel_row: bool,
    pub reply_row: bool,
    pub progress_row: bool,
}

/// The sections that render, in template order. The in-app section
/// always renders; the other two follow their flags.
pub fn visible_sections(visibility: &RowVisibility) -> Vec<Section> {
    let mut sections = Vec::new();
    if visibility.system_section {
        sections.push(SYSTEM_SECTION);
    }
    sections.push(IN_APP_SECTION);
    if visibility.notify_about_section {
        sections.push(NOTIFY_ABOUT_SECTION);
    }
    sections
}

/// The rows that render, in template order across all sections.
/// Rows of a hidden section do not render even if their own flag is
/// set, matching the section's `v-if` wrapping them.
pub fn visible_rows(visibility: &RowVisibility) -> Vec<Row> {
    let mut rows = Vec::new();
    if visibility.system_section {
        rows.push(MODE_ROW);
    }
    rows.push(TOAST_POSITION_ROW);
    rows.push(TOAST_TIMEOUT_ROW);
    rows.push(ONLY_IMPORTANT_ROW);
    if visibility.progress_row {
        rows.push(PROGRESS_ROW);
    }
    if visibility.notify_about_section {
        if visibility.upload_row {
            rows.push(UPLOAD_ROW);
        }
        if visibility.live_row {
            rows.push(LIVE_ROW);
        }
        if visibility.inactive_channel_row {
            rows.push(INACTIVE_ROW);
        }
        if visibility.reply_row {
            rows.push(REPLY_ROW);
        }
    }
    rows
}

/// The details button a row carries, if any. The watched-comments
/// button additionally needs reply notifications on.
pub fn details_button(row: &Row, reply_notifications_on: bool) -> Option<DetailsButton> {
    if row.setting_key == TOAST_POSITION_ROW.setting_key {
        Some(TEST_TOAST_BUTTON)
    } else if row.setting_key == REPLY_ROW.setting_key && reply_notifications_on {
        Some(WATCHED_COMMENTS_BUTTON)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_visible() -> RowVisibility {
        RowVisibility {
            system_section: true,
            notify_about_section: true,
            upload_row: true,
            live_row: true,
            inactive_channel_row: true,
            reply_row: true,
            progress_row: true,
        }
    }

    fn setting_keys(rows: &[Row]) -> Vec<Option<&'static str>> {
        rows.iter().map(|row| row.setting_key).collect()
    }

    #[test]
    fn sections_follow_the_template_order() {
        let titles: Vec<&str> = visible_sections(&all_visible())
            .iter()
            .map(|section| section.title_key)
            .collect();
        assert_eq!(
            titles,
            [
                "Settings.General Settings.Sections.System Notifications",
                "Settings.General Settings.Sections.In-App Notifications",
                "Settings.General Settings.Sections.Notify About",
            ]
        );
        // The web build keeps only the in-app section.
        let web = RowVisibility::default();
        assert_eq!(visible_sections(&web), [IN_APP_SECTION]);
    }

    #[test]
    fn rows_render_in_template_order() {
        assert_eq!(
            setting_keys(&visible_rows(&all_visible())),
            [
                Some("notificationMode"),
                Some("toastPosition"),
                Some("showToastTimeoutIndicator"),
                Some("onlyShowImportantToasts"),
                Some("showProgressBarToast"),
                Some("enableUploadNotifications"),
                Some("twitchLiveNotifications"),
                Some("inactiveChannelNotificationDays"),
                Some("commentReplyNotifications"),
            ]
        );
    }

    #[test]
    fn hidden_sections_hide_their_rows() {
        let mut visibility = all_visible();
        visibility.system_section = false;
        visibility.notify_about_section = false;
        let keys = setting_keys(&visible_rows(&visibility));
        assert!(!keys.contains(&Some("notificationMode")));
        assert!(!keys.contains(&Some("enableUploadNotifications")));
        assert!(keys.contains(&Some("toastPosition")));
    }

    #[test]
    fn progress_row_follows_its_own_flag() {
        let mut visibility = all_visible();
        visibility.progress_row = false;
        assert!(!setting_keys(&visible_rows(&visibility)).contains(&Some("showProgressBarToast")));
    }

    #[test]
    fn switch_rows_need_only_their_setting() {
        for row in [TOAST_TIMEOUT_ROW, ONLY_IMPORTANT_ROW, UPLOAD_ROW] {
            assert_eq!(row.control, RowControl::SwitchRow);
            assert_eq!(row.dispatch, None);
        }
        assert_eq!(ONLY_IMPORTANT_ROW.icon, ["fas", "bell-slash"]);
    }

    #[test]
    fn live_and_inactive_rows_explain_by_description_not_tooltip() {
        assert_eq!(LIVE_ROW.tooltip_key, None);
        assert!(LIVE_ROW.description_key.is_some());
        assert_eq!(LIVE_ROW.icon, ["fab", "twitch"]);
        assert_eq!(INACTIVE_ROW.tooltip_key, None);
        assert!(INACTIVE_ROW.description_key.is_some());
        assert_eq!(
            INACTIVE_ROW.dispatch,
            Some("updateInactiveChannelNotificationDays")
        );
    }

    #[test]
    fn details_buttons_sit_under_their_rows() {
        assert_eq!(
            details_button(&TOAST_POSITION_ROW, false),
            Some(TEST_TOAST_BUTTON)
        );
        assert_eq!(details_button(&REPLY_ROW, false), None);
        assert_eq!(
            details_button(&REPLY_ROW, true),
            Some(WATCHED_COMMENTS_BUTTON)
        );
        assert_eq!(details_button(&MODE_ROW, true), None);
        assert_eq!(TEST_TOAST_BUTTON.class, "rowDetailsButton");
    }

    #[test]
    fn mode_row_dispatches_its_select_change() {
        assert_eq!(MODE_ROW.dispatch, Some("updateNotificationMode"));
        assert_eq!(MODE_ROW.control, RowControl::Select);
        assert_eq!(RELATED_TOPIC, "notifications");
        assert_eq!(ROWS_CLASS, "settingsRows");
    }
}
