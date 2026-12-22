//! Port of the pure decisions in
//! `src/renderer/components/TabBar/useCapacitorTabActions.js`, the
//! shared phone and tablet tab actions.
//!
//! Caller boundary: Vue reactivity, the Capacitor tab service, i18n,
//! clipboard, toasts, tab links (`getTabLink`), media playback state,
//! and the confirmation dialog stay with the caller. This module
//! carries selection bookkeeping, related-tab sets, which selected
//! actions are available, confirmation thresholds, and the close /
//! unload landing decisions. There is no JavaScript unit test for this
//! composable; tests follow the source branches.

use std::collections::BTreeSet;

/// Closing/loading/unloading at least this many tabs asks first
/// (`MULTIPLE_TABS_CONFIRM_THRESHOLD` in `src/constants.js`).
pub const MULTIPLE_TABS_CONFIRM_THRESHOLD: usize = 5;

/// A tab reduced to the fields the actions read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub id: String,
    pub content_title: String,
    pub title: String,
    pub route_full_path: String,
    pub is_pinned: bool,
    pub is_incognito: bool,
    pub is_playing: bool,
    pub is_unloaded: bool,
    pub automatically_unloaded: bool,
    pub is_active: bool,
    /// `mounting`, `unloading`, `unloaded`, or anything else (loaded).
    pub load_state: String,
}

impl Tab {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_string(),
            content_title: String::new(),
            title: String::new(),
            route_full_path: String::new(),
            is_pinned: false,
            is_incognito: false,
            is_playing: false,
            is_unloaded: false,
            automatically_unloaded: false,
            is_active: false,
            load_state: "loaded".to_string(),
        }
    }
}

/// `tabTitle`: content title, else title, else the route path; empty
/// strings fall through (JS `||`).
pub fn tab_title(tab: &Tab) -> &str {
    if !tab.content_title.is_empty() {
        &tab.content_title
    } else if !tab.title.is_empty() {
        &tab.title
    } else {
        &tab.route_full_path
    }
}

/// `isTabPlaying`: the tab flag or the media coordinator's state.
pub fn is_tab_playing(tab: &Tab, coordinator_playing: bool) -> bool {
    tab.is_playing || coordinator_playing
}

/// Translated labels `tabAriaLabel` joins, supplied by the caller.
#[derive(Clone, Copy, Debug)]
pub struct AriaLabels<'a> {
    pub pinned: &'a str,
    pub incognito: &'a str,
    pub playing: &'a str,
    pub automatically_unloaded: &'a str,
    pub unloaded: &'a str,
}

/// `tabAriaLabel`: title, then pinned / incognito / playing / unloaded
/// markers in that order, joined with `, `.
pub fn tab_aria_label(tab: &Tab, coordinator_playing: bool, labels: AriaLabels<'_>) -> String {
    let mut parts = vec![tab_title(tab)];
    if tab.is_pinned {
        parts.push(labels.pinned);
    }
    if tab.is_incognito {
        parts.push(labels.incognito);
    }
    if is_tab_playing(tab, coordinator_playing) {
        parts.push(labels.playing);
    }
    if tab.is_unloaded {
        parts.push(if tab.automatically_unloaded {
            labels.automatically_unloaded
        } else {
            labels.unloaded
        });
    }
    parts.join(", ")
}

/// Whether `confirmMultipleTabsAction` must ask: at or over the
/// threshold and a confirmation provider is present.
pub fn needs_multiple_tabs_confirmation(count: usize, has_confirmation: bool) -> bool {
    count >= MULTIPLE_TABS_CONFIRM_THRESHOLD && has_confirmation
}

/// The watcher pruning the selection to tabs that still exist.
pub fn prune_selection(selected: &BTreeSet<String>, tabs: &[Tab]) -> BTreeSet<String> {
    selected
        .iter()
        .filter(|id| tabs.iter().any(|tab| &tab.id == *id))
        .cloned()
        .collect()
}

/// `toggleTabSelection`.
pub fn toggle_selection(selected: &BTreeSet<String>, tab_id: &str) -> BTreeSet<String> {
    let mut ids = selected.clone();
    if !ids.remove(tab_id) {
        ids.insert(tab_id.to_string());
    }
    ids
}

/// `relatedTabIds`: unpinned tabs before, after, and other than the
/// action tab. An unknown action tab gives three empty lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RelatedTabIds {
    pub before: Vec<String>,
    pub after: Vec<String>,
    pub other: Vec<String>,
}

pub fn related_tab_ids(tabs: &[Tab], action_tab_id: Option<&str>) -> RelatedTabIds {
    let Some(index) = action_tab_id.and_then(|id| tabs.iter().position(|tab| tab.id == id)) else {
        return RelatedTabIds::default();
    };
    let ids = |slice: &[Tab]| {
        slice
            .iter()
            .filter(|tab| !tab.is_pinned)
            .map(|tab| tab.id.clone())
            .collect::<Vec<_>>()
    };
    RelatedTabIds {
        before: ids(&tabs[..index]),
        after: ids(&tabs[index + 1..]),
        other: tabs
            .iter()
            .filter(|tab| Some(tab.id.as_str()) != action_tab_id && !tab.is_pinned)
            .map(|tab| tab.id.clone())
            .collect(),
    }
}

/// `canToggleActionTabLoaded`: not while mounting/unloading; loading
/// an unloaded tab always works, unloading needs another tab.
pub fn can_toggle_action_tab_loaded(tab: Option<&Tab>, tab_count: usize) -> bool {
    let Some(tab) = tab else {
        return false;
    };
    if tab.load_state == "mounting" || tab.load_state == "unloading" {
        return false;
    }
    tab.load_state == "unloaded" || tab_count > 1
}

/// `canUnloadTab`: more than one tab, not already unloaded or in
/// transition, and not the presented-but-inactive tab.
pub fn can_unload_tab(tab: &Tab, tab_count: usize, presented_tab_id: Option<&str>) -> bool {
    tab_count > 1
        && !matches!(
            tab.load_state.as_str(),
            "unloaded" | "unloading" | "mounting"
        )
        && (tab.is_active || presented_tab_id != Some(tab.id.as_str()))
}

/// Which bulk actions the selection offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelectedActions {
    pub can_pin: bool,
    pub can_unpin: bool,
    pub can_load: bool,
    pub can_unload: bool,
}

/// `canPin/Unpin/Load/UnloadSelectedTabs` over the selected tabs.
pub fn selected_actions(
    tabs: &[Tab],
    selected: &BTreeSet<String>,
    presented_tab_id: Option<&str>,
) -> SelectedActions {
    let chosen: Vec<&Tab> = tabs
        .iter()
        .filter(|tab| selected.contains(&tab.id))
        .collect();
    SelectedActions {
        can_pin: chosen.iter().any(|tab| !tab.is_pinned),
        can_unpin: chosen.iter().any(|tab| tab.is_pinned),
        can_load: chosen.iter().any(|tab| tab.load_state == "unloaded"),
        can_unload: chosen
            .iter()
            .any(|tab| can_unload_tab(tab, tabs.len(), presented_tab_id)),
    }
}

/// One selected tab's share link, as `getTabLink` returns it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabLink {
    pub url: String,
    pub is_youtube: bool,
}

/// `canCopySelectedTabLinks`: at least one link and every tab has one.
pub fn can_copy_selected_tab_links(links: &[Option<TabLink>]) -> bool {
    !links.is_empty() && links.iter().all(Option::is_some)
}

/// The clipboard text and whether the YouTube-specific success message
/// applies (every link is a YouTube link).
pub fn copy_links_payload(links: &[TabLink]) -> (String, bool) {
    (
        links
            .iter()
            .map(|link| link.url.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        links.iter().all(|link| link.is_youtube),
    )
}

/// How many selected tabs a load/unload confirmation counts: only the
/// tabs the action would actually change.
pub fn load_unload_count(
    tabs: &[Tab],
    selected: &BTreeSet<String>,
    unload: bool,
    presented_tab_id: Option<&str>,
) -> usize {
    tabs.iter()
        .filter(|tab| selected.contains(&tab.id))
        .filter(|tab| {
            if unload {
                can_unload_tab(tab, tabs.len(), presented_tab_id)
            } else {
                tab.load_state == "unloaded"
            }
        })
        .count()
}

/// The landing-tab step before closing or unloading every tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    /// A landing tab must be created first, so each closed tab enters
    /// history / the unload has somewhere to go.
    CreateTab,
    /// Activate this replacement tab first.
    ActivateReplacement,
    /// Nothing needed.
    Ready,
}

/// `closeTabIds`: closing every open tab creates a landing tab first.
pub fn close_landing(tabs: &[Tab], ids: &[String]) -> Landing {
    if !tabs.is_empty() && tabs.iter().all(|tab| ids.contains(&tab.id)) {
        Landing::CreateTab
    } else {
        Landing::Ready
    }
}

/// The unload landing in `runSelectedTabAction`: unloading everything
/// creates a tab; unloading the active tab activates its loaded
/// replacement when one exists.
pub fn unload_landing(
    tabs: &[Tab],
    selected_ids: &[String],
    presented_tab_id: Option<&str>,
    replacement_tab_id: Option<&str>,
) -> Landing {
    let any_unloadable = tabs
        .iter()
        .filter(|tab| selected_ids.contains(&tab.id))
        .any(|tab| can_unload_tab(tab, tabs.len(), presented_tab_id));
    if !any_unloadable {
        return Landing::Ready;
    }
    if tabs.iter().all(|tab| selected_ids.contains(&tab.id)) {
        return Landing::CreateTab;
    }
    let active_selected = tabs.iter().any(|tab| {
        tab.is_active
            && selected_ids.contains(&tab.id)
            && can_unload_tab(tab, tabs.len(), presented_tab_id)
    });
    if active_selected && replacement_tab_id.is_some() {
        Landing::ActivateReplacement
    } else {
        Landing::Ready
    }
}

/// What `closeTab` does: the last tab asks to exit instead of closing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseTab {
    RequestExit,
    Close,
}

pub fn close_tab_decision(tab_count: usize) -> CloseTab {
    if tab_count == 1 {
        CloseTab::RequestExit
    } else {
        CloseTab::Close
    }
}

/// Whether `closeTabIds` / `runSelectedTabAction` may start: not while
/// another close or selection action runs, and not for no tabs.
pub fn can_start_close(closing_tabs: bool, id_count: usize) -> bool {
    !closing_tabs && id_count > 0
}

pub fn can_start_selection_action(running: bool, closing_tabs: bool) -> bool {
    !running && !closing_tabs
}

/// `handleTabTargetKeydown`: ContextMenu, or Shift+F10, opens actions.
pub fn opens_tab_actions(key: &str, shift_key: bool) -> bool {
    key == "ContextMenu" || (shift_key && key == "F10")
}

/// What activating a tab does while selecting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivateTab {
    ToggleSelection,
    Activate,
}

pub fn activate_tab_decision(selecting: bool) -> ActivateTab {
    if selecting {
        ActivateTab::ToggleSelection
    } else {
        ActivateTab::Activate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabs() -> Vec<Tab> {
        let mut pinned = Tab::new("a");
        pinned.is_pinned = true;
        pinned.content_title = "Pinned".to_string();
        let mut active = Tab::new("b");
        active.is_active = true;
        active.title = "Active".to_string();
        let mut unloaded = Tab::new("c");
        unloaded.load_state = "unloaded".to_string();
        unloaded.is_unloaded = true;
        unloaded.route_full_path = "/watch/x".to_string();
        vec![pinned, active, unloaded]
    }

    #[test]
    fn titles_and_aria_labels() {
        let tabs = tabs();
        assert_eq!(tab_title(&tabs[0]), "Pinned");
        assert_eq!(tab_title(&tabs[1]), "Active");
        assert_eq!(tab_title(&tabs[2]), "/watch/x");
        let labels = AriaLabels {
            pinned: "Pinned",
            incognito: "Incognito Tab",
            playing: "Playing",
            automatically_unloaded: "Automatically unloaded to free memory",
            unloaded: "Unloaded",
        };
        assert_eq!(tab_aria_label(&tabs[0], false, labels), "Pinned, Pinned");
        assert_eq!(tab_aria_label(&tabs[1], true, labels), "Active, Playing");
        assert_eq!(
            tab_aria_label(&tabs[2], false, labels),
            "/watch/x, Unloaded"
        );
        let mut auto = tabs[2].clone();
        auto.automatically_unloaded = true;
        assert!(tab_aria_label(&auto, false, labels).contains("Automatically unloaded"));
    }

    #[test]
    fn selection_bookkeeping() {
        let tabs = tabs();
        let selected: BTreeSet<String> = ["a", "gone"].iter().map(ToString::to_string).collect();
        assert_eq!(prune_selection(&selected, &tabs).len(), 1);
        let toggled = toggle_selection(&selected, "b");
        assert!(toggled.contains("b"));
        assert!(!toggle_selection(&toggled, "b").contains("b"));
        assert!(needs_multiple_tabs_confirmation(5, true));
        assert!(!needs_multiple_tabs_confirmation(4, true));
        assert!(!needs_multiple_tabs_confirmation(9, false));
    }

    #[test]
    fn related_ids_skip_pinned() {
        let tabs = tabs();
        let related = related_tab_ids(&tabs, Some("b"));
        assert_eq!(related.before, Vec::<String>::new());
        assert_eq!(related.after, ["c"]);
        assert_eq!(related.other, ["c"]);
        assert_eq!(
            related_tab_ids(&tabs, Some("gone")),
            RelatedTabIds::default()
        );
        assert_eq!(related_tab_ids(&tabs, None), RelatedTabIds::default());
    }

    #[test]
    fn load_unload_availability() {
        let tabs = tabs();
        assert!(can_toggle_action_tab_loaded(Some(&tabs[2]), 1));
        assert!(can_toggle_action_tab_loaded(Some(&tabs[1]), 3));
        assert!(!can_toggle_action_tab_loaded(Some(&tabs[1]), 1));
        let mut mounting = tabs[1].clone();
        mounting.load_state = "mounting".to_string();
        assert!(!can_toggle_action_tab_loaded(Some(&mounting), 3));
        assert!(!can_toggle_action_tab_loaded(None, 3));

        assert!(can_unload_tab(&tabs[1], 3, None));
        assert!(!can_unload_tab(&tabs[1], 1, None));
        assert!(!can_unload_tab(&tabs[2], 3, None));
        // Presented but inactive cannot unload; the active tab can.
        let mut presented = tabs[0].clone();
        assert!(!can_unload_tab(&presented, 3, Some("a")));
        presented.is_active = true;
        assert!(can_unload_tab(&presented, 3, Some("a")));

        let selected: BTreeSet<String> = ["a", "c"].iter().map(ToString::to_string).collect();
        let actions = selected_actions(&tabs, &selected, None);
        assert!(actions.can_pin && actions.can_unpin && actions.can_load && actions.can_unload);
        assert_eq!(load_unload_count(&tabs, &selected, false, None), 1);
        assert_eq!(load_unload_count(&tabs, &selected, true, None), 1);
    }

    #[test]
    fn links_and_landings() {
        let links = [
            Some(TabLink {
                url: "https://youtu.be/x".to_string(),
                is_youtube: true,
            }),
            Some(TabLink {
                url: "https://example.com".to_string(),
                is_youtube: false,
            }),
        ];
        assert!(can_copy_selected_tab_links(&links));
        assert!(!can_copy_selected_tab_links(&[]));
        assert!(!can_copy_selected_tab_links(&[None]));
        let flat: Vec<TabLink> = links.into_iter().flatten().collect();
        assert_eq!(
            copy_links_payload(&flat),
            ("https://youtu.be/x\nhttps://example.com".to_string(), false)
        );

        let tabs = tabs();
        let all: Vec<String> = tabs.iter().map(|tab| tab.id.clone()).collect();
        assert_eq!(close_landing(&tabs, &all), Landing::CreateTab);
        assert_eq!(close_landing(&tabs, &all[..1]), Landing::Ready);
        assert_eq!(unload_landing(&tabs, &all, None, None), Landing::CreateTab);
        assert_eq!(
            unload_landing(&tabs, &["b".to_string()], None, Some("a")),
            Landing::ActivateReplacement
        );
        assert_eq!(
            unload_landing(&tabs, &["b".to_string()], None, None),
            Landing::Ready
        );
        assert_eq!(
            unload_landing(&tabs, &["c".to_string()], None, Some("a")),
            Landing::Ready
        );
    }

    #[test]
    fn misc_decisions() {
        assert_eq!(close_tab_decision(1), CloseTab::RequestExit);
        assert_eq!(close_tab_decision(2), CloseTab::Close);
        assert!(can_start_close(false, 2));
        assert!(!can_start_close(true, 2));
        assert!(!can_start_close(false, 0));
        assert!(can_start_selection_action(false, false));
        assert!(!can_start_selection_action(true, false));
        assert!(opens_tab_actions("ContextMenu", false));
        assert!(opens_tab_actions("F10", true));
        assert!(!opens_tab_actions("F10", false));
        assert_eq!(activate_tab_decision(true), ActivateTab::ToggleSelection);
        assert_eq!(activate_tab_decision(false), ActivateTab::Activate);
    }
}
