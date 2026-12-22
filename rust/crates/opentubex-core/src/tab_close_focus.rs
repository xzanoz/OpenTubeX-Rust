//! Port of `src/tabCloseFocus.js`.
//!
//! Caller boundary: `src/main/tabs/TabManager.js` and
//! `src/renderer/tabs/CapacitorTabService.js` own the live tab objects,
//! activation history, and the selectability/closing predicates; this module
//! only decides which tab ID should take focus when a tab closes.
//! No JS unit test imports this module directly, so the tests below are
//! derived from the branches of the source.

/// The two tab fields the decision reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: String,
    pub placement_opener_tab_id: Option<String>,
}

/// Like browsers, closing a tab that the user reached from the page that
/// opened it, or from another tab that page opened, goes on to the next tab
/// that page opened, and back to the page after the last one.
///
/// Tabs that closed since are skipped in the activation history, so a tab
/// selected because another one closed continues from where that one came
/// from. Returns `None` when the closing tab was not reached from its
/// opener's tabs, or none of them is left.
pub fn find_opener_tab_replacement_id(
    tabs: &[Tab],
    tab_id: &str,
    activation_history: &[String],
    is_selectable: impl Fn(&Tab) -> bool,
    is_closing: impl Fn(&str) -> bool,
) -> Option<String> {
    let tab_index = tabs.iter().position(|tab| tab.id == tab_id)?;
    let opener_tab_id = tabs[tab_index].placement_opener_tab_id.as_deref()?;

    // JS builds a `Map` keyed by ID, so a later duplicate wins the lookup.
    let by_id = |id: &str| tabs.iter().rev().find(|tab| tab.id == id);

    let previous_tab = activation_history
        .iter()
        .filter(|id| id.as_str() != tab_id && !is_closing(id))
        .find_map(|id| by_id(id))?;
    if previous_tab.id != opener_tab_id
        && previous_tab.placement_opener_tab_id.as_deref() != Some(opener_tab_id)
    {
        return None;
    }

    let is_sibling = |tab: &Tab| {
        tab.id != tab_id
            && tab.placement_opener_tab_id.as_deref() == Some(opener_tab_id)
            && is_selectable(tab)
    };
    if let Some(sibling) = tabs[tab_index + 1..]
        .iter()
        .find(|tab| is_sibling(tab))
        .or_else(|| tabs[..tab_index].iter().rev().find(|tab| is_sibling(tab)))
    {
        return Some(sibling.id.clone());
    }

    let opener = by_id(opener_tab_id)?;
    (opener.id != tab_id && is_selectable(opener)).then(|| opener.id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: &str, opener: Option<&str>) -> Tab {
        Tab {
            id: id.to_string(),
            placement_opener_tab_id: opener.map(str::to_string),
        }
    }

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    fn find(tabs: &[Tab], closing: &str, history: &[&str]) -> Option<String> {
        find_opener_tab_replacement_id(tabs, closing, &ids(history), |_| true, |_| false)
    }

    #[test]
    fn moves_to_the_next_sibling_then_wraps_to_the_preceding_one() {
        let tabs = [
            tab("opener", None),
            tab("first", Some("opener")),
            tab("closing", Some("opener")),
            tab("next", Some("opener")),
        ];
        assert_eq!(
            find(&tabs, "closing", &["closing", "opener"]).as_deref(),
            Some("next")
        );
        // Closing the last sibling wraps to the nearest one before it,
        // matching the JS `findLast` over the tabs before it.
        assert_eq!(
            find(&tabs, "next", &["next", "first"]).as_deref(),
            Some("closing")
        );
    }

    #[test]
    fn falls_back_to_the_opener_after_the_last_sibling() {
        let tabs = [tab("opener", None), tab("closing", Some("opener"))];
        assert_eq!(
            find(&tabs, "closing", &["closing", "opener"]).as_deref(),
            Some("opener")
        );
    }

    #[test]
    fn requires_reaching_the_tab_from_the_opener_or_a_sibling() {
        let tabs = [
            tab("opener", None),
            tab("closing", Some("opener")),
            tab("unrelated", None),
            tab("next", Some("opener")),
        ];
        assert_eq!(find(&tabs, "closing", &["closing", "unrelated"]), None);
        assert_eq!(find(&tabs, "closing", &["closing"]), None);
        assert_eq!(find(&tabs, "closing", &[]), None);
        // A sibling as the previous tab also continues the chain.
        assert_eq!(
            find(&tabs, "closing", &["closing", "next"]).as_deref(),
            Some("next")
        );
    }

    #[test]
    fn skips_closed_and_unknown_tabs_in_the_history() {
        let tabs = [
            tab("opener", None),
            tab("closing", Some("opener")),
            tab("next", Some("opener")),
        ];
        let result = find_opener_tab_replacement_id(
            &tabs,
            "closing",
            &ids(&["closing", "gone", "also-closing", "opener"]),
            |_| true,
            |id| id == "also-closing",
        );
        assert_eq!(result.as_deref(), Some("next"));
    }

    #[test]
    fn unselectable_siblings_and_opener_are_not_chosen() {
        let tabs = [
            tab("opener", None),
            tab("closing", Some("opener")),
            tab("next", Some("opener")),
        ];
        let result = find_opener_tab_replacement_id(
            &tabs,
            "closing",
            &ids(&["closing", "opener"]),
            |tab| tab.id == "closing",
            |_| false,
        );
        assert_eq!(result, None);
    }

    #[test]
    fn missing_tab_or_opener_link_gives_no_replacement() {
        let tabs = [tab("plain", None), tab("orphan", Some("missing"))];
        assert_eq!(find(&tabs, "absent", &["plain"]), None);
        assert_eq!(find(&tabs, "plain", &["plain"]), None);
        // The opener itself is gone, so there is nothing to fall back to.
        assert_eq!(find(&tabs, "orphan", &["orphan", "plain"]), None);
    }
}
