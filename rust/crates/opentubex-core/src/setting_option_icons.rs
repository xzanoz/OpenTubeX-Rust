//! Icons for the options of settings selects, ported from
//! `src/renderer/helpers/settingOptionIcons.js`.
//!
//! Caller boundary: the settings pages and quick settings own the option
//! values and render the icons; a value with no icon maps to `None`,
//! matching the JavaScript `null`. No JavaScript unit test covers this
//! module, so the tests below are derived from the source.

/// Icons for the options of settings selects that the settings pages and
/// the quick settings both offer, by option value.
pub const VISIBILITY_MODE_ICONS: &[(&str, &[&str])] = &[
    ("hide", &["fas", "eye-slash"]),
    ("collapsed", &["fas", "angle-right"]),
    ("expanded", &["fas", "angle-down"]),
];

pub const BLOCKED_ITEMS_MODE_ICONS: &[(&str, &[&str])] = &[
    ("hide", &["fas", "eye-slash"]),
    ("blur", &["fas", "blur"]),
    ("show", &["fas", "eye"]),
];

pub const MEDIA_FORMAT_ICONS: &[(&str, &[&str])] = &[
    ("dash", &["fas", "film"]),
    ("legacy", &["fas", "file-video"]),
    ("audio", &["fas", "headphones"]),
];

/// The option icons of a select, in the order of its values.
pub fn get_option_icons<'a>(
    values: &[&str],
    icons: &[(&str, &'a [&'a str])],
) -> Vec<Option<&'a [&'a str]>> {
    values
        .iter()
        .map(|value| {
            icons
                .iter()
                .find(|(name, _)| name == value)
                .map(|(_, icon)| *icon)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_follow_the_order_of_the_values() {
        assert_eq!(
            get_option_icons(&["expanded", "hide", "collapsed"], VISIBILITY_MODE_ICONS),
            vec![
                Some(&["fas", "angle-down"][..]),
                Some(&["fas", "eye-slash"][..]),
                Some(&["fas", "angle-right"][..]),
            ]
        );
        assert_eq!(
            get_option_icons(&["show", "blur", "hide"], BLOCKED_ITEMS_MODE_ICONS),
            vec![
                Some(&["fas", "eye"][..]),
                Some(&["fas", "blur"][..]),
                Some(&["fas", "eye-slash"][..]),
            ]
        );
        assert_eq!(
            get_option_icons(&["audio", "dash", "legacy"], MEDIA_FORMAT_ICONS),
            vec![
                Some(&["fas", "headphones"][..]),
                Some(&["fas", "film"][..]),
                Some(&["fas", "file-video"][..]),
            ]
        );
    }

    #[test]
    fn unknown_values_have_no_icon() {
        assert_eq!(
            get_option_icons(&["hide", "unknown"], VISIBILITY_MODE_ICONS),
            vec![Some(&["fas", "eye-slash"][..]), None]
        );
        assert!(get_option_icons(&[], VISIBILITY_MODE_ICONS).is_empty());
    }
}
