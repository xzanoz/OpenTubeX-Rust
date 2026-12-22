//! Port of the pure decisions in
//! `src/renderer/components/Settings/Privacy/AppLockSettings.vue`.
//! There is no JavaScript unit test for this component, so the tests
//! below follow the branches of the source instead.
//!
//! Caller boundary: Vue rendering, localization, the toast itself,
//! and the native `AppLock` plugin calls (`getState`, `setEnabled`,
//! `setTimeout`) stay with the caller, which passes the loaded and
//! busy verdicts and any error code in.

/// Localization key of the section title.
pub const TITLE_KEY: &str = "App Lock.Title";
/// Icon of the section, as a Font Awesome `[style, name]` pair.
pub const TITLE_ICON: [&str; 2] = ["fas", "fingerprint"];
/// Localization key of the enable row's title and toggle label.
pub const ENABLE_KEY: &str = "App Lock.Enable";
/// Localization key of the enable row's description.
pub const ENABLE_TOOLTIP_KEY: &str = "App Lock.Enable Tooltip";
/// Icon of the enable row.
pub const ENABLE_ICON: [&str; 2] = ["fas", "lock"];
/// Localization key of the lock-after row's title and placeholder.
pub const LOCK_AFTER_KEY: &str = "App Lock.Lock After";
/// Icon of the lock-after row.
pub const LOCK_AFTER_ICON: [&str; 2] = ["fas", "clock"];
/// Icon on the error toast, imported from `src/renderer/helpers/utils.js`.
pub const ERROR_TOAST_ICON: [&str; 2] = ["fas", "circle-exclamation"];

/// The lock-after choices, in seconds, in select order.
pub const TIMEOUT_VALUES: [u32; 5] = [0, 60, 300, 900, 3600];
/// Localization keys naming `TIMEOUT_VALUES`, in the same order.
pub const TIMEOUT_NAME_KEYS: [&str; 5] = [
    "App Lock.Immediately",
    "App Lock.1 Minute",
    "App Lock.5 Minutes",
    "App Lock.15 Minutes",
    "App Lock.1 Hour",
];

/// Whether `seconds` is one of the offered lock-after choices.
pub fn is_timeout_value(seconds: u32) -> bool {
    TIMEOUT_VALUES.contains(&seconds)
}

/// The localization key naming a lock-after choice, or `None` when
/// `seconds` is not one of the offered values.
pub fn timeout_name_key(seconds: u32) -> Option<&'static str> {
    TIMEOUT_VALUES
        .iter()
        .position(|&value| value == seconds)
        .map(|index| TIMEOUT_NAME_KEYS[index])
}

/// Whether the enable toggle is disabled: until the plugin state has
/// loaded, and while an update is in flight.
pub fn enable_toggle_disabled(loaded: bool, busy: bool) -> bool {
    !loaded || busy
}

/// Whether the lock-after select is disabled: while app lock is off,
/// and while an update is in flight.
pub fn timeout_select_disabled(enabled: bool, busy: bool) -> bool {
    !enabled || busy
}

/// Localization key of the toast shown when toggling app lock fails:
/// the unavailable message only for the plugin's `UNAVAILABLE` error
/// code, the generic error otherwise.
pub fn enable_error_key(error_code: Option<&str>) -> &'static str {
    match error_code {
        Some("UNAVAILABLE") => "App Lock.Unavailable",
        _ => "App Lock.Error",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_choices_pair_values_with_names() {
        for (value, key) in TIMEOUT_VALUES.iter().zip(TIMEOUT_NAME_KEYS) {
            assert!(is_timeout_value(*value));
            assert_eq!(timeout_name_key(*value), Some(key));
        }
        assert_eq!(timeout_name_key(0), Some("App Lock.Immediately"));
        assert_eq!(timeout_name_key(3600), Some("App Lock.1 Hour"));
    }

    #[test]
    fn unoffered_timeouts_have_no_name() {
        for seconds in [1, 59, 61, 3599, 3601] {
            assert!(!is_timeout_value(seconds));
            assert_eq!(timeout_name_key(seconds), None);
        }
    }

    #[test]
    fn enable_toggle_waits_for_load_and_idle() {
        assert!(enable_toggle_disabled(false, false));
        assert!(enable_toggle_disabled(false, true));
        assert!(enable_toggle_disabled(true, true));
        assert!(!enable_toggle_disabled(true, false));
    }

    #[test]
    fn timeout_select_needs_lock_on_and_idle() {
        assert!(timeout_select_disabled(false, false));
        assert!(timeout_select_disabled(false, true));
        assert!(timeout_select_disabled(true, true));
        assert!(!timeout_select_disabled(true, false));
    }

    #[test]
    fn only_the_unavailable_code_gets_its_own_message() {
        assert_eq!(
            enable_error_key(Some("UNAVAILABLE")),
            "App Lock.Unavailable"
        );
        // The code match is exact, as in the source.
        assert_eq!(enable_error_key(Some("unavailable")), "App Lock.Error");
        assert_eq!(enable_error_key(Some("")), "App Lock.Error");
        assert_eq!(enable_error_key(None), "App Lock.Error");
    }
}
