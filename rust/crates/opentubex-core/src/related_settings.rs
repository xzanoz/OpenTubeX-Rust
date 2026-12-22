//! Related-settings links, ported from
//! `src/renderer/helpers/relatedSettings.js`.
//!
//! Caller boundary: this module only carries the link table. Resolving a
//! link's locale key to a label and opening the setting it names (settings
//! search) stays with the caller, as in the JavaScript original, which
//! exports the table and nothing else. The JavaScript test
//! (`tests/unit/settings-search-config.test.mjs`) checks that every key
//! resolves in the locale and opens one setting; that half needs the locale
//! and the search index, so the tests below cover the table itself.

/// One related-setting link: the locale key of the setting's label as
/// settings search lists it. `setting_key` picks its control when it shares
/// the label with another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelatedSetting {
    pub key: &'static str,
    pub setting_key: Option<&'static str>,
}

const fn link(key: &'static str) -> RelatedSetting {
    RelatedSetting {
        key,
        setting_key: None,
    }
}

const fn link_with_setting(key: &'static str, setting_key: &'static str) -> RelatedSetting {
    RelatedSetting {
        key,
        setting_key: Some(setting_key),
    }
}

/// Settings that belong to one topic but live in different categories, so
/// each place links to the others, as `(topic, links)` pairs in the
/// JavaScript object's order.
pub const RELATED_SETTINGS: &[(&str, &[RelatedSetting])] = &[
    (
        "history",
        &[
            link_with_setting(
                "Settings.Privacy Settings.Cache Video Metadata",
                "enableVideoMetadataCache",
            ),
            link("Settings.Privacy Settings.Remove Watch History"),
            link("Settings.YouTube Account Settings.YouTube Watch History"),
            link("Settings.Theme Settings.Visible Search Suggestions"),
        ],
    ),
    (
        "notifications",
        &[
            link("Settings.Subscription Settings.Track Removed Videos"),
            link(
                "Settings.Distraction Free Settings.Digital Wellbeing.Silence Upload Notifications at Bedtime",
            ),
        ],
    ),
    (
        "subscriptionFeed",
        &[
            link("Settings.Subscription Settings.Notify About New Uploads"),
            link_with_setting(
                "Settings.Privacy Settings.Cache Video Metadata",
                "enableVideoMetadataCache",
            ),
            link("Channel.Subscription settings"),
            link("Settings.Channel Settings.Enable Channel Playback Settings"),
            link("Settings.Download Settings.Automatic Downloads"),
        ],
    ),
    (
        "channels",
        &[link("Settings.Download Settings.Automatic Downloads")],
    ),
    (
        "translation",
        &[
            link("Settings.Player Settings.Auto Select Dubs"),
            link(
                "Settings.Player Settings.Caption Appearance.Auto-select Translated Captions",
            ),
            link("Settings.Player Settings.Voice-over Translation.Enable"),
        ],
    ),
    (
        "tabs",
        &[
            link("Settings.General Settings.Startup Behavior.Startup Behavior"),
            link("Settings.General Settings.Remember Tab Navigation History"),
        ],
    ),
    (
        "videoListDisplay",
        &[
            link(
                "Settings.Distraction Free Settings.Display Titles Without Excessive Capitalisation",
            ),
            link("Settings.Distraction Free Settings.Shorten View Counts"),
            link("Settings.Distraction Free Settings.Show Watch Dates"),
        ],
    ),
];

/// The links for one topic, or `None` for a topic the table does not name
/// (JavaScript `RELATED_SETTINGS[topic]` is `undefined` there).
pub fn related_settings(topic: &str) -> Option<&'static [RelatedSetting]> {
    RELATED_SETTINGS
        .iter()
        .find(|(name, _)| *name == topic)
        .map(|(_, links)| *links)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topics_keep_their_order_and_link_counts() {
        let topics: Vec<(&str, usize)> = RELATED_SETTINGS
            .iter()
            .map(|(topic, links)| (*topic, links.len()))
            .collect();
        assert_eq!(
            topics,
            [
                ("history", 4),
                ("notifications", 2),
                ("subscriptionFeed", 5),
                ("channels", 1),
                ("translation", 3),
                ("tabs", 2),
                ("videoListDisplay", 3),
            ]
        );
    }

    #[test]
    fn only_the_shared_label_links_name_a_setting() {
        // The cache-video-metadata label is shared, so both links to it pick
        // the control by setting key; every other link relies on its label.
        let with_setting: Vec<(&str, &str)> = RELATED_SETTINGS
            .iter()
            .flat_map(|(_, links)| links.iter())
            .filter_map(|link| link.setting_key.map(|setting| (link.key, setting)))
            .collect();
        assert_eq!(
            with_setting,
            [
                (
                    "Settings.Privacy Settings.Cache Video Metadata",
                    "enableVideoMetadataCache"
                ),
                (
                    "Settings.Privacy Settings.Cache Video Metadata",
                    "enableVideoMetadataCache"
                ),
            ]
        );
    }

    #[test]
    fn lookup_returns_the_topics_links() {
        assert_eq!(
            related_settings("channels"),
            Some([link("Settings.Download Settings.Automatic Downloads")].as_slice())
        );
        assert_eq!(related_settings("unknown"), None);
        assert_eq!(related_settings(""), None);
    }
}
