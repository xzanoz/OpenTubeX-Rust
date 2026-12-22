//! Port of `src/renderer/components/FtSettingsMenu/FtSettingsMenu.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the menu and icons, reading the UI
//! density from the store, clamping the overlay scrollbar after a
//! density change, and focusing the DOM button stay with the caller;
//! it feeds the section groups, types, and heights in. A section
//! without a `group` is `None`, matching a JS `undefined` group, and
//! the missing neighbor past either end of the list is also `None`.
//! There is no JavaScript unit test for this component; the tests
//! below follow the source branches.

pub const DEFAULT_ITEM_ATTRIBUTE: &str = "section";
pub const NAVIGATE_EVENT: &str = "navigate-to-section";
pub const HUE_CUSTOM_PROPERTY: &str = "--settings-icon-hue";

/// `groupStart`: the section's group differs from the previous
/// section's, so the first section starts a group unless its own
/// group is missing too.
pub fn is_group_start(groups: &[Option<&str>], index: usize) -> bool {
    let previous = index.checked_sub(1).and_then(|i| groups.get(i)).copied();
    groups.get(index).copied().flatten() != previous.flatten()
}

/// `groupEnd`: the section's group differs from the next section's.
pub fn is_group_end(groups: &[Option<&str>], index: usize) -> bool {
    let next = index.checked_add(1).and_then(|i| groups.get(i)).copied();
    groups.get(index).copied().flatten() != next.flatten()
}

/// The `<li>` classes in template order: `titleItem`, then whichever
/// of `groupStart` and `groupEnd` apply.
pub fn item_classes(groups: &[Option<&str>], index: usize) -> Vec<&'static str> {
    let mut classes = vec!["titleItem"];
    if is_group_start(groups, index) {
        classes.push("groupStart");
    }
    if is_group_end(groups, index) {
        classes.push("groupEnd");
    }
    classes
}

/// The button is `active` only for the active section; the
/// `activeSection` prop defaults to `null`, which matches nothing.
pub fn is_active(active_section: Option<&str>, section_type: &str) -> bool {
    active_section == Some(section_type)
}

pub fn title_classes(active_section: Option<&str>, section_type: &str) -> Vec<&'static str> {
    let mut classes = vec!["title"];
    if is_active(active_section, section_type) {
        classes.push("active");
    }
    classes
}

/// The data attribute holding each item's type, so lists of
/// categories and of their tabs stay apart: `data-${itemAttribute}`.
pub fn data_attribute_name(item_attribute: &str) -> String {
    format!("data-{item_attribute}")
}

/// `focusLink(name)`: the first rendered link whose data attribute
/// equals `name`. The caller passes each link's attribute value
/// (`None` when absent); a missing link list focuses nothing.
pub fn focus_link_index(link_values: Option<&[Option<&str>]>, name: &str) -> Option<usize> {
    link_values?.iter().position(|value| *value == Some(name))
}

/// The density watcher clamps the scroll position only when the menu
/// exists and has a height: `if (menu?.offsetHeight)`, so a zero
/// height is skipped like a missing menu.
pub fn should_clamp_scroll(menu_offset_height: Option<f64>) -> bool {
    matches!(menu_offset_height, Some(height) if height != 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_section_starts_and_ends_its_group() {
        let groups = [Some("main")];
        assert!(is_group_start(&groups, 0));
        assert!(is_group_end(&groups, 0));
        assert_eq!(
            item_classes(&groups, 0),
            ["titleItem", "groupStart", "groupEnd"]
        );
    }

    #[test]
    fn group_boundaries_follow_group_changes() {
        let groups = [Some("a"), Some("a"), Some("b"), Some("b"), Some("a")];
        assert_eq!(item_classes(&groups, 0), ["titleItem", "groupStart"]);
        assert_eq!(item_classes(&groups, 1), ["titleItem", "groupEnd"]);
        assert_eq!(item_classes(&groups, 2), ["titleItem", "groupStart"]);
        assert_eq!(item_classes(&groups, 3), ["titleItem", "groupEnd"]);
        assert_eq!(
            item_classes(&groups, 4),
            ["titleItem", "groupStart", "groupEnd"]
        );
    }

    #[test]
    fn missing_groups_compare_as_undefined() {
        // A first section with no group does not start one, matching
        // `undefined !== undefined` being false in the source.
        let groups = [None, None, Some("a")];
        assert!(!is_group_start(&groups, 0));
        assert!(!is_group_end(&groups, 0));
        assert!(is_group_end(&groups, 1));
        assert!(is_group_start(&groups, 2));
        assert!(is_group_end(&groups, 2));
        assert!(item_classes(&[], 0).contains(&"titleItem"));
    }

    #[test]
    fn active_matches_only_the_active_section() {
        assert!(is_active(Some("general"), "general"));
        assert!(!is_active(Some("general"), "player"));
        assert!(!is_active(None, "general"));
        assert_eq!(
            title_classes(Some("general"), "general"),
            ["title", "active"]
        );
        assert_eq!(title_classes(None, "general"), ["title"]);
    }

    #[test]
    fn data_attribute_name_prefixes_the_item_attribute() {
        assert_eq!(
            data_attribute_name(std::hint::black_box(DEFAULT_ITEM_ATTRIBUTE)),
            "data-section"
        );
        assert_eq!(data_attribute_name("tab"), "data-tab");
        assert_eq!(data_attribute_name(""), "data-");
    }

    #[test]
    fn focus_link_finds_the_first_match() {
        let links = [Some("general"), None, Some("player"), Some("player")];
        assert_eq!(focus_link_index(Some(&links), "player"), Some(2));
        assert_eq!(focus_link_index(Some(&links), "general"), Some(0));
        assert_eq!(focus_link_index(Some(&links), "missing"), None);
        assert_eq!(focus_link_index(Some(&[]), "general"), None);
        assert_eq!(focus_link_index(None, "general"), None);
    }

    #[test]
    fn scroll_clamp_needs_a_nonzero_height() {
        assert!(should_clamp_scroll(Some(320.0)));
        assert!(!should_clamp_scroll(Some(0.0)));
        assert!(!should_clamp_scroll(None));
    }
}
