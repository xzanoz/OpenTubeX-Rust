//! Port of `src/renderer/constants/tabColors.js`. There is no JS unit test
//! for this module; the tests below cover the branches of the source
//! function.
//!
//! The caller supplies the stored tab color name, or `None` for a missing
//! or non-string value, and applies the returned accent color. Unlike the
//! JS object lookup, prototype keys such as `toString` are unknown names
//! here and return `None`, as any other unlisted color does.

pub const TAB_COLOR_ACCENTS: [(&str, &str); 7] = [
    ("red", "#d84f4f"),
    ("orange", "#d9822b"),
    ("yellow", "#c7a72e"),
    ("green", "#3e9b62"),
    ("blue", "#3f7fd6"),
    ("purple", "#8b64d8"),
    ("pink", "#d65b96"),
];

pub fn get_tab_accent_color(color: Option<&str>) -> Option<&'static str> {
    color.and_then(|color| {
        TAB_COLOR_ACCENTS
            .iter()
            .find(|(name, _)| *name == color)
            .map(|(_, accent)| *accent)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_colors_use_their_accent() {
        for (name, accent) in TAB_COLOR_ACCENTS {
            assert_eq!(get_tab_accent_color(Some(name)), Some(accent));
        }
        assert_eq!(get_tab_accent_color(Some("red")), Some("#d84f4f"));
        assert_eq!(get_tab_accent_color(Some("pink")), Some("#d65b96"));
    }

    #[test]
    fn unknown_colors_have_no_accent() {
        assert_eq!(get_tab_accent_color(Some("teal")), None);
        assert_eq!(get_tab_accent_color(Some("")), None);
        assert_eq!(get_tab_accent_color(Some("toString")), None);
        assert_eq!(get_tab_accent_color(None), None);
    }
}
