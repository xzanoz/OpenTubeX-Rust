//! Port of the pure prop decisions in
//! `src/renderer/components/Settings/Data/StorageItem.vue`.
//!
//! The caller owns rendering and the `setting`/default slots; this module
//! models the props (with their JS defaults) and which parts of the card
//! show.

/// Icon shown next to a directory location: `['fas', 'folder-open']`.
pub const DIRECTORY_LOCATION_ICON: [&str; 2] = ["fas", "folder-open"];

/// Icon shown next to a file location: `['fas', 'file-lines']`.
pub const FILE_LOCATION_ICON: [&str; 2] = ["fas", "file-lines"];

/// Class added to the card when the `setting` slot is filled.
pub const HAS_SETTING_CLASS: &str = "hasSetting";

/// Component props. `icon`, `title`, `size` and `description` are
/// required in JS; `location` defaults to `''` and
/// `location_is_directory` to `false`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageItem {
    pub icon: Vec<String>,
    pub title: String,
    pub size: String,
    pub description: String,
    pub location: String,
    pub location_is_directory: bool,
}

impl StorageItem {
    pub fn new(
        icon: Vec<String>,
        title: impl Into<String>,
        size: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self {
            icon,
            title: title.into(),
            size: size.into(),
            description: description.into(),
            location: String::new(),
            location_is_directory: false,
        }
    }

    /// `v-if="location"`: only the empty string hides the location row.
    /// A whitespace-only location is truthy in JS and still shows.
    pub fn show_location(&self) -> bool {
        !self.location.is_empty()
    }

    /// Icon for the location row, chosen by `locationIsDirectory`.
    pub fn location_icon(&self) -> [&'static str; 2] {
        if self.location_is_directory {
            DIRECTORY_LOCATION_ICON
        } else {
            FILE_LOCATION_ICON
        }
    }
}

/// `:class="{ hasSetting: !!$slots.setting }"`.
pub fn card_has_setting_class(has_setting_slot: bool) -> bool {
    has_setting_slot
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> StorageItem {
        StorageItem::new(
            vec!["fas".to_owned(), "database".to_owned()],
            "Watch history",
            "1.2 MB",
            "Videos you have watched",
        )
    }

    #[test]
    fn defaults_hide_location_and_use_file_icon() {
        let item = item();
        assert_eq!(item.location, "");
        assert!(!item.location_is_directory);
        assert!(!item.show_location());
        assert_eq!(item.location_icon(), ["fas", "file-lines"]);
    }

    #[test]
    fn location_shows_when_non_empty() {
        let mut item = item();
        item.location = "/home/user/.config/FreeTube".to_owned();
        assert!(item.show_location());
    }

    #[test]
    fn whitespace_location_still_shows() {
        // JS truthiness: ' ' is truthy, only '' hides the row.
        let mut item = item();
        item.location = " ".to_owned();
        assert!(item.show_location());
    }

    #[test]
    fn directory_location_uses_folder_icon() {
        let mut item = item();
        item.location = "/data".to_owned();
        item.location_is_directory = true;
        assert_eq!(item.location_icon(), ["fas", "folder-open"]);
        item.location_is_directory = false;
        assert_eq!(item.location_icon(), FILE_LOCATION_ICON);
    }

    #[test]
    fn required_props_pass_through() {
        let item = item();
        assert_eq!(item.icon, ["fas", "database"]);
        assert_eq!(item.title, "Watch history");
        assert_eq!(item.size, "1.2 MB");
        assert_eq!(item.description, "Videos you have watched");
    }

    #[test]
    fn has_setting_class_follows_slot() {
        assert!(card_has_setting_class(true));
        assert!(!card_has_setting_class(false));
        assert_eq!(HAS_SETTING_CLASS, "hasSetting");
    }
}
