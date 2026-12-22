//! Port of `src/notificationModes.js`.
//!
//! Callers pass the stored setting value as `Option<&str>`: `None` stands
//! for a JavaScript value that is not a string (or a missing one), which
//! matches no mode, exactly as the strict equality checks in JavaScript.
//! There is no direct JavaScript unit test for this module;
//! `tests/unit/capacitor-live-reminders.test.mjs` only injects these
//! functions into the module under test. The tests below are written from
//! the branches of the source.

/// How notifications reach the user: `both` shows them in the app while it
/// is in use and as system notifications otherwise, `inApp` only in the
/// app, `system` only as system notifications, and `off` not at all.
pub const NOTIFICATION_MODES: [&str; 4] = ["both", "inApp", "system", "off"];

/// Whether the bell keeps notifications, and the app shows them while it
/// is in use.
pub fn shows_in_app_notifications(mode: Option<&str>) -> bool {
    matches!(mode, Some("both") | Some("inApp"))
}

/// Whether notifications can appear as system notifications.
pub fn shows_system_notifications(mode: Option<&str>) -> bool {
    matches!(mode, Some("both") | Some("system"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_are_listed_in_javascript_order() {
        assert_eq!(NOTIFICATION_MODES, ["both", "inApp", "system", "off"]);
    }

    #[test]
    fn each_mode_shows_where_the_source_says() {
        // (mode, in app, system)
        let cases = [
            (Some("both"), true, true),
            (Some("inApp"), true, false),
            (Some("system"), false, true),
            (Some("off"), false, false),
        ];
        for (mode, in_app, system) in cases {
            assert_eq!(shows_in_app_notifications(mode), in_app, "{mode:?}");
            assert_eq!(shows_system_notifications(mode), system, "{mode:?}");
        }
    }

    #[test]
    fn unknown_and_non_string_modes_show_nowhere() {
        for mode in [None, Some(""), Some("BOTH"), Some("inapp"), Some("on")] {
            assert!(!shows_in_app_notifications(mode), "{mode:?}");
            assert!(!shows_system_notifications(mode), "{mode:?}");
        }
    }
}
