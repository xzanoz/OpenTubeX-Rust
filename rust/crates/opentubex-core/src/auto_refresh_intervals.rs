//! Port of `src/renderer/helpers/autoRefreshIntervals.js`.
//!
//! Caller boundary: the caller supplies the translation function `t`, as in
//! the original; only the "Disabled" label is translated.

/// The intervals feeds can refresh on their own at, in milliseconds.
pub const AUTO_REFRESH_INTERVAL_VALUES: [&str; 7] = [
    "0", "1800000", "3600000", "7200000", "14400000", "21600000", "28800000",
];

/// The label for each of [`AUTO_REFRESH_INTERVAL_VALUES`], in the same order.
pub fn get_auto_refresh_interval_names(t: impl Fn(&str) -> String) -> [String; 7] {
    [
        t("Settings.General Settings.Avoid translation.Disabled"),
        "30 min".to_string(),
        "1 h".to_string(),
        "2 h".to_string(),
        "4 h".to_string(),
        "6 h".to_string(),
        "8 h".to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    // No direct unit test imports this module; these follow the source.
    #[test]
    fn values_and_names_line_up() {
        let names = get_auto_refresh_interval_names(|key| format!("<{key}>"));
        assert_eq!(names.len(), AUTO_REFRESH_INTERVAL_VALUES.len());
        assert_eq!(
            names[0],
            "<Settings.General Settings.Avoid translation.Disabled>"
        );
        assert_eq!(&names[1..], ["30 min", "1 h", "2 h", "4 h", "6 h", "8 h"]);
        // Each label names its interval: 0 is disabled, the rest are hours
        // or half hours in milliseconds.
        assert_eq!(AUTO_REFRESH_INTERVAL_VALUES[0], "0");
        assert_eq!(AUTO_REFRESH_INTERVAL_VALUES[1], "1800000");
        assert_eq!(AUTO_REFRESH_INTERVAL_VALUES[6], "28800000");
    }
}
