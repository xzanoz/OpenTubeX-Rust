//! Port of the pure logic in
//! `src/renderer/views/ExternalCategory/ExternalCategory.vue`: category
//! tabs and their keyboard movement, header metadata visibility, the
//! description toggle, and the loading/error/empty view states.
//!
//! Caller boundary: Vue, the router, i18n, the store, platform fetching,
//! abort controllers, `ResizeObserver`, and DOM focus stay with the caller.
//! It passes route query values and load flags in; `None` mirrors a JS
//! `null`/`undefined` where noted, and an empty tag slice inside `Some`
//! mirrors a JS empty array, which is truthy.

/// A category tab, as the original's string values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CategoryTab {
    Live,
    Videos,
    Clips,
}

impl CategoryTab {
    pub fn as_str(self) -> &'static str {
        match self {
            CategoryTab::Live => "live",
            CategoryTab::Videos => "videos",
            CategoryTab::Clips => "clips",
        }
    }

    /// The `TAB_ICONS` entry: Font Awesome prefix and icon name.
    pub fn icon(self) -> [&'static str; 2] {
        match self {
            CategoryTab::Live => ["fas", "tower-broadcast"],
            CategoryTab::Videos => ["fas", "video"],
            CategoryTab::Clips => ["fas", "film"],
        }
    }

    /// The i18n key of the tab's label.
    pub fn label_key(self) -> &'static str {
        match self {
            CategoryTab::Live => "Global.Live",
            CategoryTab::Videos => "Global.Videos",
            CategoryTab::Clips => "Subscriptions.Platforms.Clips",
        }
    }

    pub fn parse(value: &str) -> Option<CategoryTab> {
        match value {
            "live" => Some(CategoryTab::Live),
            "videos" => Some(CategoryTab::Videos),
            "clips" => Some(CategoryTab::Clips),
            _ => None,
        }
    }
}

/// `Object.keys(platform?.categoryTabs ?? { live: null })`: without a
/// platform tab map the only tab is live. Unknown keys are dropped here;
/// the caller passes the platform's own keys, which are all known tabs.
pub fn category_tabs(tab_keys: Option<&[&str]>) -> Vec<CategoryTab> {
    match tab_keys {
        None => vec![CategoryTab::Live],
        Some(keys) => keys
            .iter()
            .filter_map(|key| CategoryTab::parse(key))
            .collect(),
    }
}

/// The tab stays in the address, so back and reload return to it; an absent
/// or unknown `tab` query falls back to the first tab. `None` only for an
/// empty tab list, where the original reads `tabs[0]` as `undefined`.
pub fn current_tab(tabs: &[CategoryTab], query_tab: Option<&str>) -> Option<CategoryTab> {
    query_tab
        .and_then(CategoryTab::parse)
        .filter(|tab| tabs.contains(tab))
        .or_else(|| tabs.first().copied())
}

/// The query update `changeTab` sends: the first tab is left out of the
/// address, and the per-tab filters are always cleared (the languages,
/// which apply to every tab, are not part of this update).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabQueryUpdate {
    pub tab: Option<CategoryTab>,
    pub clear_sort: bool,
    pub clear_type: bool,
    pub clear_tag: bool,
}

/// `None` when the clicked tab already is the current one.
pub fn change_tab(
    tabs: &[CategoryTab],
    current: CategoryTab,
    next: CategoryTab,
) -> Option<TabQueryUpdate> {
    if next == current {
        return None;
    }
    Some(TabQueryUpdate {
        tab: if tabs.first() == Some(&next) {
            None
        } else {
            Some(next)
        },
        clear_sort: true,
        clear_type: true,
        clear_tag: true,
    })
}

/// Arrow-key movement wraps around both ends; any key other than
/// ArrowLeft moves right, as in the original.
pub fn focus_next_tab(
    tabs: &[CategoryTab],
    tab: CategoryTab,
    arrow_left: bool,
) -> Option<CategoryTab> {
    let index = tabs.iter().position(|candidate| *candidate == tab)?;
    let len = tabs.len();
    let step = if arrow_left { len - 1 } else { 1 };
    tabs.get((index + step) % len).copied()
}

/// `typeof route.query.id === 'string' ? route.query.id : ''`.
pub fn category_id(query_id: Option<&str>) -> &str {
    query_id.unwrap_or("")
}

/// `` `${platform?.id}:${categoryId}` ``, so a missing platform stringifies
/// as `undefined`, exactly like the template literal.
pub fn loaded_key(platform_id: Option<&str>, category_id: &str) -> String {
    format!("{}:{category_id}", platform_id.unwrap_or("undefined"))
}

/// Other tabs and filters reload the items below the category, which stays.
pub fn is_same_category(has_category: bool, key: &str, previously_loaded_key: &str) -> bool {
    has_category && key == previously_loaded_key
}

/// Without a platform category loader or an id, the page is not found.
pub fn load_is_not_found(has_get_category: bool, category_id: &str) -> bool {
    !has_get_category || category_id.is_empty()
}

/// The watching count shows only when present and not hidden by setting.
pub fn show_viewer_count(viewer_count: Option<f64>, hide_views: bool) -> bool {
    viewer_count.is_some() && !hide_views
}

/// The follower count shows only when present and not hidden by setting.
pub fn show_follower_count(follower_count: Option<f64>, hide_subscriptions: bool) -> bool {
    follower_count.is_some() && !hide_subscriptions
}

/// `v-if="category.tags"`: an empty array is truthy in JS, so `Some(&[])`
/// still renders the (empty) tag list.
pub fn show_tags(tags: Option<&[&str]>) -> bool {
    tags.is_some()
}

/// Only descriptions longer than their collapsed lines can expand; the
/// toggle also stays while expanded so it can collapse again.
pub fn show_description_toggle(expanded: bool, clamped: bool) -> bool {
    expanded || clamped
}

/// The toggle's icon name for its state.
pub fn description_toggle_icon(expanded: bool) -> &'static str {
    if expanded {
        "angle-up"
    } else {
        "angle-down"
    }
}

/// The toggle's i18n label key for its state.
pub fn description_toggle_label_key(expanded: bool) -> &'static str {
    if expanded {
        "Description.Collapse Description"
    } else {
        "Description.Expand Description"
    }
}

/// The tab list, the panel role, and its labelling only exist with more
/// than one tab.
pub fn show_tab_list(tab_count: usize) -> bool {
    tab_count > 1
}

/// Roving tabindex: only the current tab is tabbable.
pub fn tab_index(is_current: bool) -> i32 {
    if is_current {
        0
    } else {
        -1
    }
}

/// `` `${panelId}-${tab}` ``.
pub fn tab_element_id(panel_id: &str, tab: CategoryTab) -> String {
    format!("{panel_id}-{}", tab.as_str())
}

/// Each tab and set of filters mounts its own list.
pub fn result_list_key(tab: CategoryTab, filters_key: &str) -> String {
    format!("{}:{filters_key}", tab.as_str())
}

/// The next-page wrapper additionally remounts per auto-load revision.
pub fn auto_load_key(tab: CategoryTab, filters_key: &str, revision: u64) -> String {
    format!("{}:{filters_key}:{revision}", tab.as_str())
}

/// What the page body shows, in template precedence order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CategoryView {
    Loading,
    Missing,
    Content,
}

pub fn category_view(is_loading: bool, has_category: bool) -> CategoryView {
    if is_loading {
        CategoryView::Loading
    } else if !has_category {
        CategoryView::Missing
    } else {
        CategoryView::Content
    }
}

/// The missing-state message key: not found, or a load error naming the
/// platform.
pub fn missing_message_key(not_found: bool) -> &'static str {
    if not_found {
        "Platforms.Category Not Found"
    } else {
        "Platforms.Load Error"
    }
}

/// What the items card shows, in template precedence order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemsView {
    Loading,
    Error,
    Empty,
    List,
}

pub fn items_view(items_loading: bool, items_error: bool, result_count: usize) -> ItemsView {
    if items_loading {
        ItemsView::Loading
    } else if items_error {
        ItemsView::Error
    } else if result_count == 0 {
        ItemsView::Empty
    } else {
        ItemsView::List
    }
}

/// `loadMore` does nothing while a page loads, after the last page
/// (`continuation === null`), or without a platform loader.
pub fn can_load_more(more_loading: bool, has_continuation: bool, has_get_category: bool) -> bool {
    !more_loading && has_continuation && has_get_category
}

/// A failed or empty next page ends pagination: `result?.continuation ??
/// null`. The caller passes the result's continuation when there is one.
pub fn next_continuation(result_continuation: Option<Option<&str>>) -> Option<&str> {
    result_continuation.flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_default_and_parse() {
        assert_eq!(category_tabs(None), vec![CategoryTab::Live]);
        assert_eq!(
            category_tabs(Some(&["videos", "clips"])),
            vec![CategoryTab::Videos, CategoryTab::Clips]
        );
        // An empty tab map stays empty, like Object.keys({}).
        assert_eq!(category_tabs(Some(&[])), Vec::new());
        assert_eq!(CategoryTab::Live.icon(), ["fas", "tower-broadcast"]);
        assert_eq!(
            CategoryTab::Clips.label_key(),
            "Subscriptions.Platforms.Clips"
        );
    }

    #[test]
    fn current_tab_falls_back() {
        let tabs = [CategoryTab::Live, CategoryTab::Videos];
        assert_eq!(
            current_tab(&tabs, Some("videos")),
            Some(CategoryTab::Videos)
        );
        assert_eq!(current_tab(&tabs, Some("clips")), Some(CategoryTab::Live));
        assert_eq!(current_tab(&tabs, Some("bogus")), Some(CategoryTab::Live));
        assert_eq!(current_tab(&tabs, None), Some(CategoryTab::Live));
        assert_eq!(current_tab(&[], Some("live")), None);
    }

    #[test]
    fn changing_tabs_updates_query() {
        let tabs = [CategoryTab::Live, CategoryTab::Videos, CategoryTab::Clips];
        assert_eq!(
            change_tab(&tabs, CategoryTab::Live, CategoryTab::Live),
            None
        );
        let update = change_tab(&tabs, CategoryTab::Live, CategoryTab::Clips).unwrap();
        assert_eq!(update.tab, Some(CategoryTab::Clips));
        assert!(update.clear_sort && update.clear_type && update.clear_tag);
        // Back to the first tab leaves it out of the address.
        let update = change_tab(&tabs, CategoryTab::Clips, CategoryTab::Live).unwrap();
        assert_eq!(update.tab, None);
    }

    #[test]
    fn arrow_keys_wrap() {
        let tabs = [CategoryTab::Live, CategoryTab::Videos, CategoryTab::Clips];
        assert_eq!(
            focus_next_tab(&tabs, CategoryTab::Clips, false),
            Some(CategoryTab::Live)
        );
        assert_eq!(
            focus_next_tab(&tabs, CategoryTab::Live, true),
            Some(CategoryTab::Clips)
        );
        assert_eq!(
            focus_next_tab(&tabs, CategoryTab::Live, false),
            Some(CategoryTab::Videos)
        );
        assert_eq!(focus_next_tab(&[], CategoryTab::Live, false), None);
        assert_eq!(
            focus_next_tab(&[CategoryTab::Live], CategoryTab::Live, true),
            Some(CategoryTab::Live)
        );
    }

    #[test]
    fn load_keys_and_guards() {
        assert_eq!(category_id(Some("abc")), "abc");
        assert_eq!(category_id(None), "");
        assert_eq!(loaded_key(Some("twitch"), "abc"), "twitch:abc");
        assert_eq!(loaded_key(None, "abc"), "undefined:abc");
        assert!(is_same_category(true, "twitch:abc", "twitch:abc"));
        assert!(!is_same_category(false, "twitch:abc", "twitch:abc"));
        assert!(!is_same_category(true, "twitch:xyz", "twitch:abc"));
        assert!(load_is_not_found(false, "abc"));
        assert!(load_is_not_found(true, ""));
        assert!(!load_is_not_found(true, "abc"));
    }

    #[test]
    fn header_metadata_visibility() {
        assert!(show_viewer_count(Some(0.0), false));
        assert!(!show_viewer_count(None, false));
        assert!(!show_viewer_count(Some(5.0), true));
        assert!(show_follower_count(Some(0.0), false));
        assert!(!show_follower_count(None, false));
        assert!(!show_follower_count(Some(5.0), true));
        // Empty arrays are truthy in JS.
        assert!(show_tags(Some(&[])));
        assert!(show_tags(Some(&["fps"])));
        assert!(!show_tags(None));
    }

    #[test]
    fn description_toggle() {
        assert!(!show_description_toggle(false, false));
        assert!(show_description_toggle(false, true));
        assert!(show_description_toggle(true, false));
        assert_eq!(description_toggle_icon(true), "angle-up");
        assert_eq!(description_toggle_icon(false), "angle-down");
        assert_eq!(
            description_toggle_label_key(false),
            "Description.Expand Description"
        );
    }

    #[test]
    fn tab_list_and_keys() {
        assert!(!show_tab_list(1));
        assert!(show_tab_list(2));
        assert_eq!(tab_index(true), 0);
        assert_eq!(tab_index(false), -1);
        assert_eq!(tab_element_id("panel", CategoryTab::Videos), "panel-videos");
        assert_eq!(
            result_list_key(CategoryTab::Live, "sort=views"),
            "live:sort=views"
        );
        assert_eq!(
            auto_load_key(CategoryTab::Live, "sort=views", 3),
            "live:sort=views:3"
        );
    }

    #[test]
    fn view_precedence() {
        assert_eq!(category_view(true, false), CategoryView::Loading);
        assert_eq!(category_view(false, false), CategoryView::Missing);
        assert_eq!(category_view(false, true), CategoryView::Content);
        assert_eq!(missing_message_key(true), "Platforms.Category Not Found");
        assert_eq!(missing_message_key(false), "Platforms.Load Error");
        assert_eq!(items_view(true, true, 0), ItemsView::Loading);
        assert_eq!(items_view(false, true, 0), ItemsView::Error);
        assert_eq!(items_view(false, false, 0), ItemsView::Empty);
        assert_eq!(items_view(false, false, 2), ItemsView::List);
    }

    #[test]
    fn load_more_guards() {
        assert!(can_load_more(false, true, true));
        assert!(!can_load_more(true, true, true));
        assert!(!can_load_more(false, false, true));
        assert!(!can_load_more(false, true, false));
        assert_eq!(next_continuation(Some(Some("next"))), Some("next"));
        assert_eq!(next_continuation(Some(None)), None);
        assert_eq!(next_continuation(None), None);
    }
}
