//! Port of the pure decisions in
//! `src/renderer/components/Settings/AddOns/DeArrowSettings.vue`.
//!
//! Caller boundary: Vue rendering, i18n, the settings store and writing
//! the cleaned URL back into the input stay with the caller. This
//! module holds the section's rows and how the thumbnail generator URL
//! is cleaned before it is stored.

/// Translation key of the section title.
pub const SECTION_TITLE_KEY: &str = "Settings.SponsorBlock Settings.DeArrow Settings";
/// The section's icon.
pub const SECTION_ICON: (&str, &str) = ("fac", "dearrow");

/// One switch row of the section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchRow {
    /// Settings key the switch binds to.
    pub setting: &'static str,
    pub description_key: &'static str,
    pub title_key: &'static str,
    pub icon: (&'static str, &'static str),
}

/// The section's switch rows, in order.
pub const SWITCH_ROWS: [SwitchRow; 3] = [
    SwitchRow {
        setting: "useDeArrowTitles",
        description_key: "Tooltips.SponsorBlock Settings.UseDeArrowTitles",
        title_key: "Settings.SponsorBlock Settings.UseDeArrowTitles",
        icon: ("fas", "font"),
    },
    SwitchRow {
        setting: "useDeArrowThumbnails",
        description_key: "Tooltips.SponsorBlock Settings.UseDeArrowThumbnails",
        title_key: "Settings.SponsorBlock Settings.UseDeArrowThumbnails",
        icon: ("fas", "images"),
    },
    SwitchRow {
        setting: "showDeArrowBadge",
        description_key: "Tooltips.SponsorBlock Settings.Always Show DeArrow Badge",
        title_key: "Settings.SponsorBlock Settings.Always Show DeArrow Badge",
        icon: ("fac", "dearrow"),
    },
];

/// Settings key of the thumbnail generator URL input.
pub const THUMBNAIL_GENERATOR_URL_SETTING: &str = "deArrowThumbnailGeneratorUrl";
/// The input's placeholder, and the default its supporting text names.
pub const THUMBNAIL_GENERATOR_URL_DEFAULT: &str = "https://dearrow-thumb.ajay.app";
/// Translation key of the input's label.
pub const THUMBNAIL_GENERATOR_URL_LABEL_KEY: &str =
    "Settings.SponsorBlock Settings['DeArrow Thumbnail Generator API Url (Default is https://dearrow-thumb.ajay.app)']";
/// The input's icon.
pub const THUMBNAIL_GENERATOR_URL_ICON: (&str, &str) = ("fas", "link");

/// The URL as stored: trailing slashes removed first, then one trailing
/// `/api`, in that order as in the source's two replacements. Nothing
/// else is trimmed or validated.
pub fn clean_thumbnail_generator_url(value: &str) -> &str {
    let without_slashes = value.trim_end_matches('/');
    without_slashes
        .strip_suffix("/api")
        .unwrap_or(without_slashes)
}

/// The cleaned URL and whether it differs from the input, which is when
/// the caller writes it back into the input field.
pub fn cleaned_thumbnail_generator_url(value: &str) -> (&str, bool) {
    let cleaned = clean_thumbnail_generator_url(value);
    (cleaned, cleaned != value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_bind_the_three_settings_in_order() {
        let settings: Vec<_> = SWITCH_ROWS.iter().map(|row| row.setting).collect();
        assert_eq!(
            settings,
            [
                "useDeArrowTitles",
                "useDeArrowThumbnails",
                "showDeArrowBadge"
            ]
        );
        assert_eq!(SWITCH_ROWS[0].icon, ("fas", "font"));
        assert_eq!(SWITCH_ROWS[1].icon, ("fas", "images"));
        assert_eq!(SWITCH_ROWS[2].icon, SECTION_ICON);
        assert!(SWITCH_ROWS
            .iter()
            .all(|row| row.title_key.starts_with("Settings.SponsorBlock Settings.")));
    }

    #[test]
    fn plain_urls_pass_through_unchanged() {
        for value in [
            THUMBNAIL_GENERATOR_URL_DEFAULT,
            "https://example.com/dearrow",
            "api",
            "",
            "https://example.com/apiary",
        ] {
            assert_eq!(
                cleaned_thumbnail_generator_url(value),
                (value, false),
                "{value}"
            );
        }
    }

    #[test]
    fn trailing_slashes_and_one_api_suffix_are_removed() {
        let cases = [
            ("https://example.com/", "https://example.com"),
            ("https://example.com///", "https://example.com"),
            ("https://example.com/api", "https://example.com"),
            ("https://example.com/api/", "https://example.com"),
            ("https://example.com/api//", "https://example.com"),
            // Only one `/api` goes.
            ("https://example.com/api/api", "https://example.com/api"),
            // Slashes go first, so this keeps its trailing slash.
            ("https://example.com//api", "https://example.com/"),
            ("/api", ""),
            ("///", ""),
        ];
        for (value, expected) in cases {
            assert_eq!(
                cleaned_thumbnail_generator_url(value),
                (expected, true),
                "{value}"
            );
        }
    }
}
