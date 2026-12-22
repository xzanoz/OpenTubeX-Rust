//! Accessible names of the tab group icons, ported from
//! `getTabGroupIconLabels` in `src/renderer/helpers/tabGroupIconLabels.js`.
//! There is no JavaScript unit test; the tests cover the source branches.
//!
//! The caller supplies the translation function; this module owns the icon
//! names, their order, and the translation key behind each label.

/// Icon name and translation key pairs, in the JavaScript object's order.
pub const TAB_GROUP_ICON_LABEL_KEYS: [(&str, &str); 42] = [
    ("layer-group", "Tab Organizer.Title"),
    ("folder-open", "Tab Organizer.Icon Labels.Folder"),
    ("bookmark", "Tab Organizer.Icon Labels.Bookmark"),
    ("heart", "Tab Organizer.Icon Labels.Favorites"),
    ("film", "Tab Organizer.Icon Labels.Videos"),
    ("gamepad", "Tab Organizer.Icon Labels.Gaming"),
    ("flask", "Tab Organizer.Icon Labels.Research"),
    ("palette", "Tab Organizer.Icon Labels.Art"),
    ("globe", "Tab Organizer.Icon Labels.Travel"),
    ("podcast", "Tab Organizer.Icon Labels.Podcast"),
    ("clock", "Tab Organizer.Icon Labels.Clock"),
    ("puzzle-piece", "Tab Organizer.Icon Labels.Puzzle Piece"),
    ("users", "Tab Organizer.Icon Labels.People"),
    ("chart-line", "Tab Organizer.Icon Labels.Chart"),
    ("calendar-days", "Tab Organizer.Icon Labels.Calendar"),
    ("images", "Tab Organizer.Icon Labels.Images"),
    ("headphones", "Tab Organizer.Icon Labels.Music"),
    ("newspaper", "Tab Organizer.Icon Labels.News"),
    ("graduation-cap", "Tab Organizer.Icon Labels.Education"),
    ("book-open", "Tab Organizer.Icon Labels.Books"),
    ("lightbulb", "Tab Organizer.Icon Labels.Ideas"),
    ("code", "Tab Organizer.Icon Labels.Programming"),
    ("smartphone", "Tab Organizer.Icon Labels.Tech"),
    ("rocket", "Tab Organizer.Icon Labels.Space"),
    ("landmark", "Tab Organizer.Icon Labels.History"),
    ("language", "Tab Organizer.Icon Labels.Languages"),
    ("futbol", "Tab Organizer.Icon Labels.Sports"),
    ("person-running", "Tab Organizer.Icon Labels.Fitness"),
    ("heart-pulse", "Tab Organizer.Icon Labels.Health"),
    ("utensils", "Tab Organizer.Icon Labels.Food"),
    ("leaf", "Tab Organizer.Icon Labels.Nature"),
    ("car", "Tab Organizer.Icon Labels.Cars"),
    ("house", "Tab Organizer.Icon Labels.Home"),
    ("wrench", "Tab Organizer.Icon Labels.DIY"),
    ("camera", "Tab Organizer.Icon Labels.Photography"),
    ("tv", "Tab Organizer.Icon Labels.TV"),
    ("face-smile", "Tab Organizer.Icon Labels.Comedy"),
    ("skull", "Tab Organizer.Icon Labels.Horror"),
    ("fire", "Tab Organizer.Icon Labels.Trending"),
    ("shirt", "Tab Organizer.Icon Labels.Fashion"),
    ("cart-shopping", "Tab Organizer.Icon Labels.Shopping"),
    ("money-check-dollar", "Tab Organizer.Icon Labels.Finance"),
];

pub fn get_tab_group_icon_labels(translate: impl Fn(&str) -> String) -> Vec<(String, String)> {
    TAB_GROUP_ICON_LABEL_KEYS
        .iter()
        .map(|(icon, key)| (icon.to_string(), translate(key)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_gets_its_translated_label_in_source_order() {
        let labels = get_tab_group_icon_labels(|key| format!("<{key}>"));
        assert_eq!(labels.len(), 42);
        assert_eq!(
            labels[0],
            (
                "layer-group".to_string(),
                "<Tab Organizer.Title>".to_string()
            )
        );
        assert_eq!(
            labels[41],
            (
                "money-check-dollar".to_string(),
                "<Tab Organizer.Icon Labels.Finance>".to_string()
            )
        );
        let icons: Vec<&str> = labels.iter().map(|(icon, _)| icon.as_str()).collect();
        let mut unique = icons.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), icons.len());
    }
}
