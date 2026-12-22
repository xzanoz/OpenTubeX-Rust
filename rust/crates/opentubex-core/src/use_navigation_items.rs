//! Port of `src/renderer/composables/useNavigationItems.js`.
//! Caller boundary: Vue/i18n/store stay with the caller. It supplies the
//! definitions (`NAVIGATION_ITEM_DEFINITIONS`), a translator, and the ids
//! already filtered by `filterAvailableNavigationItems`
//! (`src/navigationAvailability.js`, ported separately); this module builds
//! the labelled catalog and drops ids the catalog does not know.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationDefinition<'a> {
    pub id: &'a str,
    pub label_key: &'a str,
    pub icon: [&'a str; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationItem<'a> {
    pub id: &'a str,
    pub label_key: &'a str,
    pub icon: [&'a str; 2],
    pub label: String,
    pub short_label: String,
}

/// JS `new Map(definitions.map(...))`: a repeated id keeps its first
/// position but takes the last definition's values.
pub fn build_navigation_catalog<'a>(
    definitions: &[NavigationDefinition<'a>],
    translate: impl Fn(&str) -> String,
) -> Vec<NavigationItem<'a>> {
    let mut catalog: Vec<NavigationItem<'a>> = Vec::new();
    for definition in definitions {
        let item = NavigationItem {
            id: definition.id,
            label_key: definition.label_key,
            icon: definition.icon,
            label: translate(definition.label_key),
            short_label: translate(&format!("Mobile Navigation.{}", definition.id)),
        };
        match catalog.iter_mut().find(|entry| entry.id == definition.id) {
            Some(existing) => *existing = item,
            None => catalog.push(item),
        }
    }
    catalog
}

/// `.map(id => catalog.get(id)).filter(item => item != null)`, preserving
/// the filtered order, including any repeated id.
pub fn select_navigation_items<'a>(
    filtered_ids: &[&str],
    catalog: &[NavigationItem<'a>],
) -> Vec<NavigationItem<'a>> {
    filtered_ids
        .iter()
        .filter_map(|id| catalog.iter().find(|item| item.id == *id).cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definitions() -> Vec<NavigationDefinition<'static>> {
        vec![
            NavigationDefinition {
                id: "home",
                label_key: "Home Page.Home",
                icon: ["fas", "house"],
            },
            NavigationDefinition {
                id: "history",
                label_key: "History.History",
                icon: ["fas", "clock-rotate-left"],
            },
        ]
    }

    #[test]
    fn catalog_translates_label_and_mobile_short_label() {
        let catalog = build_navigation_catalog(&definitions(), |key| format!("[{key}]"));
        assert_eq!(catalog[0].label, "[Home Page.Home]");
        assert_eq!(catalog[0].short_label, "[Mobile Navigation.home]");
        assert_eq!(catalog[1].icon, ["fas", "clock-rotate-left"]);
    }

    #[test]
    fn selection_preserves_order_repeats_and_drops_unknown_ids() {
        let catalog = build_navigation_catalog(&definitions(), |key| key.to_string());
        let selected = select_navigation_items(&["history", "nope", "home", "history"], &catalog);
        let ids: Vec<_> = selected.iter().map(|item| item.id).collect();
        assert_eq!(ids, ["history", "home", "history"]);
    }

    #[test]
    fn duplicate_definition_keeps_first_position_with_last_values() {
        let mut defs = definitions();
        defs.push(NavigationDefinition {
            id: "home",
            label_key: "New Home",
            icon: ["far", "star"],
        });
        let catalog = build_navigation_catalog(&defs, |key| key.to_string());
        assert_eq!(catalog.len(), 2);
        assert_eq!(catalog[0].id, "home");
        assert_eq!(catalog[0].label, "New Home");
        assert_eq!(catalog[0].icon, ["far", "star"]);
    }

    #[test]
    fn empty_inputs_stay_empty() {
        let catalog = build_navigation_catalog(&[], |key| key.to_string());
        assert!(catalog.is_empty());
        assert!(select_navigation_items(&["home"], &catalog).is_empty());
        let catalog = build_navigation_catalog(&definitions(), |key| key.to_string());
        assert!(select_navigation_items(&[], &catalog).is_empty());
    }
}
