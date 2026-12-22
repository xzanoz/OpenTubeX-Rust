//! Port of `src/disabledPlatforms.js`.
//!
//! Caller boundary: the original takes `unknown` setting values. The caller
//! maps a saved value to [`SettingValue`]: only the literal JS `false` is
//! [`SettingValue::False`], an array is [`SettingValue::Array`] with `None`
//! for each non-string element, and everything else (missing, `null`, other
//! types) is [`SettingValue::Other`]. That is all the original distinguishes.

/// A saved setting value, reduced to what this module checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingValue<'a> {
    /// The literal JS `false`.
    False,
    /// Anything that is neither `false` nor an array.
    Other,
    /// An array; `None` elements are the non-string entries.
    Array(&'a [Option<&'a str>]),
}

/// The platforms besides YouTube that the user doesn't use, by ID, from the
/// saved `disabledPlatforms` setting.
pub fn normalize_disabled_platforms<'a>(value: &SettingValue<'a>) -> Vec<&'a str> {
    match value {
        SettingValue::Array(ids) => ids.iter().filter_map(|id| *id).collect(),
        _ => Vec::new(),
    }
}

/// The Twitch page shows while it's turned on and Twitch is used.
pub fn is_twitch_page_enabled(
    enable_twitch_page: &SettingValue,
    disabled_platforms: &SettingValue,
) -> bool {
    *enable_twitch_page != SettingValue::False
        && !normalize_disabled_platforms(disabled_platforms).contains(&"twitch")
}

#[cfg(test)]
mod tests {
    use super::*;

    // No direct unit test imports this module; these follow the branches of
    // the source functions.
    #[test]
    fn keeps_only_the_string_ids_of_an_array() {
        let value = SettingValue::Array(&[Some("twitch"), None, Some("bilibili")]);
        assert_eq!(normalize_disabled_platforms(&value), ["twitch", "bilibili"]);
    }

    #[test]
    fn a_non_array_setting_disables_nothing() {
        for value in [SettingValue::False, SettingValue::Other] {
            assert!(normalize_disabled_platforms(&value).is_empty());
        }
    }

    #[test]
    fn twitch_page_needs_it_on_and_twitch_used() {
        let none_disabled = SettingValue::Array(&[]);
        let twitch_disabled = SettingValue::Array(&[Some("twitch")]);
        // Only the literal `false` turns it off; a missing setting does not.
        assert!(is_twitch_page_enabled(&SettingValue::Other, &none_disabled));
        assert!(!is_twitch_page_enabled(
            &SettingValue::False,
            &none_disabled
        ));
        assert!(!is_twitch_page_enabled(
            &SettingValue::Other,
            &twitch_disabled
        ));
        // A non-array disabled list cannot contain Twitch.
        assert!(is_twitch_page_enabled(
            &SettingValue::Other,
            &SettingValue::Other
        ));
    }
}
