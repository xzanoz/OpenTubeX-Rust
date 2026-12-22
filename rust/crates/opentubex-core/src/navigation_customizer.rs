//! The pure logic of `NavigationCustomizer.vue`
//! (`src/renderer/components/NavigationCustomizer/NavigationCustomizer.vue`)
//! beyond `updateItems`, whose persistence flow is already ported in
//! `navigation_customizer_persistence`: the catalog filter, selected and
//! available items, add/remove/move/reset planning, the item picker's
//! open/focus decisions, and the fixed options each layout shows.
//!
//! Caller boundary: Vue rendering, i18n translation of the label keys, the
//! store getters/dispatch, pointer-drag reordering
//! (`useOrderedItemReorder`), `moveItemByVisibleOffset` (ported in
//! `ordered_items`), overlay scroll clamping, and actual focus calls stay
//! with the caller, which supplies definitions with translated labels and
//! executes the plans. Available items sort by label with the locale
//! collation the caller provides; the default here is plain label order.
//! There is no direct JavaScript unit test for this component (the
//! persistence test covers `updateItems`), so the tests below follow the
//! branches of the source instead.

/// Inlined from `src/navigationItems.js` (ported in `navigation_items`).
pub const DEFAULT_NAVIGATION_ITEMS: [&str; 10] = [
    "home",
    "subscriptions",
    "userplaylists",
    "history",
    "subscribedchannels",
    "trending",
    "popular",
    "stats",
    "twitch",
    "notes",
];

/// One catalog entry, with its label already translated by the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogItem {
    pub id: String,
    pub label: String,
    pub requires_local_api: bool,
    pub requires_yt_dlp: bool,
}

/// What the catalog filter reads from the build and settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CatalogAvailability {
    pub supports_local_api: bool,
    pub supports_yt_dlp: bool,
    pub twitch_page_enabled: bool,
    pub timestamp_notes_enabled: bool,
}

/// Turned off, the Twitch page (or notes) can't be added either.
pub fn catalog(items: &[CatalogItem], availability: CatalogAvailability) -> Vec<CatalogItem> {
    items
        .iter()
        .filter(|item| !item.requires_local_api || availability.supports_local_api)
        .filter(|item| !item.requires_yt_dlp || availability.supports_yt_dlp)
        .filter(|item| item.id != "twitch" || availability.twitch_page_enabled)
        .filter(|item| item.id != "notes" || availability.timestamp_notes_enabled)
        .cloned()
        .collect()
}

pub fn is_default_navigation(items: &[String]) -> bool {
    items.len() == DEFAULT_NAVIGATION_ITEMS.len()
        && items
            .iter()
            .zip(DEFAULT_NAVIGATION_ITEMS)
            .all(|(id, default)| id == default)
}

/// The selected rows: saved ids resolved through the catalog, dropping
/// ids the catalog no longer offers.
pub fn selected_items<'a>(items: &[String], catalog: &'a [CatalogItem]) -> Vec<&'a CatalogItem> {
    items
        .iter()
        .filter_map(|id| catalog.iter().find(|item| &item.id == id))
        .collect()
}

/// What the picker offers: catalog items not already selected, by label.
pub fn available_items<'a>(items: &[String], catalog: &'a [CatalogItem]) -> Vec<&'a CatalogItem> {
    let mut available: Vec<&CatalogItem> = catalog
        .iter()
        .filter(|item| !items.contains(&item.id))
        .collect();
    available.sort_by(|left, right| left.label.cmp(&right.label));
    available
}

/// The Add button is disabled when nothing can be added; Reset when the
/// selection already is the default.
pub fn add_disabled(available_count: usize) -> bool {
    available_count == 0
}

pub fn reset_disabled(items: &[String]) -> bool {
    is_default_navigation(items)
}

/// Move-up is disabled on the first row, move-down on the last.
pub fn move_disabled(index: usize, count: usize, offset: i32) -> bool {
    if offset < 0 {
        index == 0
    } else {
        index + 1 >= count
    }
}

/// Adding appends, and only an available item can be added. `None` is the
/// no-op. After the write, focus goes to the next picker option, or the
/// picker closes and focus returns to the Add button when none is left.
pub fn add_item(
    items: &[String],
    available: &[&CatalogItem],
    item_id: &str,
) -> Option<Vec<String>> {
    if !available.iter().any(|item| item.id == item_id) {
        return None;
    }
    let mut next = items.to_vec();
    next.push(item_id.to_string());
    Some(next)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterAdd {
    FocusNextOption,
    CloseAndRestoreFocus,
}

pub fn after_add(has_next_option: bool) -> AfterAdd {
    if has_next_option {
        AfterAdd::FocusNextOption
    } else {
        AfterAdd::CloseAndRestoreFocus
    }
}

pub fn remove_item(items: &[String], item_id: &str) -> Vec<String> {
    items.iter().filter(|id| *id != item_id).cloned().collect()
}

pub fn reset_items() -> Vec<String> {
    DEFAULT_NAVIGATION_ITEMS
        .iter()
        .map(|id| id.to_string())
        .collect()
}

/// A planned move: the reordered list to save and the announcement
/// position (0-based visible index) and total. `None` when the reorder
/// changed nothing, as when moving past either end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovePlan {
    pub items: Vec<String>,
    pub announce_position: usize,
    pub announce_total: usize,
}

pub fn move_plan(
    items: &[String],
    visible_ids: &[String],
    item_id: &str,
    offset: i32,
    reordered: Vec<String>,
) -> Option<MovePlan> {
    if reordered == items {
        return None;
    }
    let visible_index = visible_ids.iter().position(|id| id == item_id)?;
    let target = visible_index as i32 + offset;
    Some(MovePlan {
        items: reordered,
        announce_position: target.max(0) as usize,
        announce_total: items.len(),
    })
}

/// The picker's DOM id: Vue's `useId` with its colons stripped.
pub fn item_picker_id(use_id: &str) -> String {
    format!("navigation-item-picker-{}", use_id.replace(':', ""))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerToggle {
    /// The settings overlay is not active: nothing happens.
    Ignore,
    Close,
    /// Open, then focus the first option (rechecked after the tick).
    OpenAndFocusFirst,
}

pub fn toggle_picker(overlay_active: bool, open: bool) -> PickerToggle {
    if !overlay_active {
        PickerToggle::Ignore
    } else if open {
        PickerToggle::Close
    } else {
        PickerToggle::OpenAndFocusFirst
    }
}

/// After opening, focus only lands if the overlay and picker are still up.
pub fn focus_first_option(overlay_active: bool, open: bool) -> bool {
    overlay_active && open
}

/// Closing restores focus to the Add button only when asked and the
/// overlay is still active.
pub fn restore_focus_on_close(restore: bool, overlay_active: bool) -> bool {
    restore && overlay_active
}

/// Arrow keys move through picker options, wrapping at both ends. `None`
/// when the focused element is not an option or there are none.
pub fn adjacent_option(current: Option<usize>, offset: i32, count: usize) -> Option<usize> {
    let current = current?;
    if count == 0 {
        return None;
    }
    Some((current as i32 + offset).rem_euclid(count as i32) as usize)
}

/// A press outside closes the picker; inside the anchor it does not.
pub fn close_on_outside_press(open: bool, inside_anchor: bool) -> bool {
    open && !inside_anchor
}

/// Which layout's fixed options show; the component's prop validator
/// admits only these two, defaulting to desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Desktop,
    Mobile,
}

pub fn layout(value: Option<&str>) -> Option<Layout> {
    match value {
        None | Some("desktop") => Some(Layout::Desktop),
        Some("mobile") => Some(Layout::Mobile),
        Some(_) => None,
    }
}

pub const NAVIGATION_BAR_LABEL_VALUES: [&str; 3] = ["all", "active", "none"];
pub const NAVIGATION_BAR_LABEL_KEYS: [&str; 3] = [
    "Settings.General Settings.Navigation.All Labels",
    "Settings.General Settings.Navigation.Current Page Label",
    "Settings.General Settings.Navigation.No Labels",
];
pub const PHONE_HISTORY_BUTTON_VALUES: [&str; 3] = ["none", "forward", "both"];
pub const PHONE_HISTORY_BUTTON_KEYS: [&str; 3] = [
    "Settings.General Settings.Navigation.Phone History Buttons.Hidden",
    "Settings.General Settings.Navigation.Phone History Buttons.Forward Only",
    "Settings.General Settings.Navigation.Phone History Buttons.Back and Forward",
];

/// The phone layout hides the history arrows to save space, since the
/// system Back gesture goes back. Tablets and desktop windows always show
/// them, so only the phone layout offers the choice.
pub fn show_phone_history_buttons(
    is_capacitor: bool,
    tv_layout: bool,
    capacitor_tablet_layout: bool,
) -> bool {
    is_capacitor && !tv_layout && !capacitor_tablet_layout
}

/// The fixed switches store the opposite of what they show: "Hide
/// Navigation Bar On Scroll" is `!alwaysShowNavigationBar`, and "Show
/// Active Subscriptions" is `!hideActiveSubscriptions`. Both directions
/// are the same negation.
pub fn inverted_switch(stored: bool) -> bool {
    !stored
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, label: &str) -> CatalogItem {
        CatalogItem {
            id: id.to_string(),
            label: label.to_string(),
            requires_local_api: false,
            requires_yt_dlp: false,
        }
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn the_catalog_hides_unavailable_and_turned_off_pages() {
        let mut trending = item("trending", "Trending");
        trending.requires_local_api = true;
        let mut twitch = item("twitch", "Twitch");
        twitch.requires_yt_dlp = true;
        let items = vec![
            item("home", "Home"),
            trending,
            twitch,
            item("notes", "Notes"),
        ];
        let none = CatalogAvailability::default();
        assert_eq!(
            catalog(&items, none)
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            ["home"]
        );
        let all = CatalogAvailability {
            supports_local_api: true,
            supports_yt_dlp: true,
            twitch_page_enabled: true,
            timestamp_notes_enabled: true,
        };
        assert_eq!(catalog(&items, all).len(), 4);
        // yt-dlp present but the page turned off still hides Twitch.
        let off = CatalogAvailability {
            twitch_page_enabled: false,
            ..all
        };
        assert!(!catalog(&items, off).iter().any(|i| i.id == "twitch"));
    }

    #[test]
    fn selected_resolves_and_available_sorts_by_label() {
        let catalog = vec![
            item("home", "Home"),
            item("stats", "Stats"),
            item("history", "History"),
        ];
        let items = ids(&["stats", "gone", "home"]);
        assert_eq!(
            selected_items(&items, &catalog)
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            ["stats", "home"]
        );
        assert_eq!(
            available_items(&items, &catalog)
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            ["history"]
        );
        let available = available_items(&ids(&["home"]), &catalog);
        assert_eq!(
            available
                .iter()
                .map(|i| i.label.as_str())
                .collect::<Vec<_>>(),
            ["History", "Stats"]
        );
    }

    #[test]
    fn default_detection_and_button_states() {
        assert!(is_default_navigation(&reset_items()));
        assert!(!is_default_navigation(&ids(&["home"])));
        let mut swapped = reset_items();
        swapped.swap(0, 1);
        assert!(!is_default_navigation(&swapped));
        assert!(reset_disabled(&reset_items()));
        assert!(add_disabled(0) && !add_disabled(2));
        assert!(move_disabled(0, 3, -1) && !move_disabled(1, 3, -1));
        assert!(move_disabled(2, 3, 1) && !move_disabled(1, 3, 1));
    }

    #[test]
    fn add_remove_reset_and_move_plans() {
        let catalog = vec![item("home", "Home"), item("stats", "Stats")];
        let items = ids(&["home"]);
        let available = available_items(&items, &catalog);
        assert_eq!(
            add_item(&items, &available, "stats"),
            Some(ids(&["home", "stats"]))
        );
        assert_eq!(add_item(&items, &available, "home"), None);
        assert_eq!(after_add(true), AfterAdd::FocusNextOption);
        assert_eq!(after_add(false), AfterAdd::CloseAndRestoreFocus);
        assert_eq!(
            remove_item(&ids(&["home", "stats"]), "home"),
            ids(&["stats"])
        );

        let items = ids(&["home", "stats", "history"]);
        let plan = move_plan(
            &items,
            &items,
            "stats",
            -1,
            ids(&["stats", "home", "history"]),
        )
        .unwrap();
        assert_eq!(plan.announce_position, 0);
        assert_eq!(plan.announce_total, 3);
        // An unchanged reorder is no move at all.
        assert_eq!(move_plan(&items, &items, "home", -1, items.clone()), None);
    }

    #[test]
    fn picker_open_focus_and_outside_press() {
        assert_eq!(item_picker_id(":r0:"), "navigation-item-picker-r0");
        assert_eq!(toggle_picker(false, false), PickerToggle::Ignore);
        assert_eq!(toggle_picker(true, true), PickerToggle::Close);
        assert_eq!(toggle_picker(true, false), PickerToggle::OpenAndFocusFirst);
        assert!(focus_first_option(true, true));
        assert!(!focus_first_option(false, true));
        assert!(!focus_first_option(true, false));
        assert!(restore_focus_on_close(true, true));
        assert!(!restore_focus_on_close(true, false));
        assert!(!restore_focus_on_close(false, true));
        assert_eq!(adjacent_option(Some(0), -1, 3), Some(2));
        assert_eq!(adjacent_option(Some(2), 1, 3), Some(0));
        assert_eq!(adjacent_option(Some(1), 1, 3), Some(2));
        assert_eq!(adjacent_option(None, 1, 3), None);
        assert_eq!(adjacent_option(Some(0), 1, 0), None);
        assert!(close_on_outside_press(true, false));
        assert!(!close_on_outside_press(true, true));
        assert!(!close_on_outside_press(false, false));
    }

    #[test]
    fn layouts_and_fixed_options() {
        assert_eq!(layout(None), Some(Layout::Desktop));
        assert_eq!(layout(Some("mobile")), Some(Layout::Mobile));
        assert_eq!(layout(Some("tv")), None);
        assert!(show_phone_history_buttons(true, false, false));
        assert!(!show_phone_history_buttons(false, false, false));
        assert!(!show_phone_history_buttons(true, true, false));
        assert!(!show_phone_history_buttons(true, false, true));
        assert!(inverted_switch(false) && !inverted_switch(true));
        assert_eq!(
            NAVIGATION_BAR_LABEL_VALUES.len(),
            NAVIGATION_BAR_LABEL_KEYS.len()
        );
        assert_eq!(
            PHONE_HISTORY_BUTTON_VALUES.len(),
            PHONE_HISTORY_BUTTON_KEYS.len()
        );
    }
}
