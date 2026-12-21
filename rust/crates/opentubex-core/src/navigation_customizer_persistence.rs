//! Port of `updateItems` in
//! `src/renderer/components/NavigationCustomizer/NavigationCustomizer.vue`,
//! reduced to the store state it reads after the write and the calls it
//! makes. The unit tests below mirror
//! `tests/unit/navigation-customizer-persistence.test.mjs`.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    /// `store.dispatch('updateNavigationItems', items)`
    UpdateNavigationItems(Vec<String>),
    /// `store.dispatch('redirectHomeTabsToLandingPage')` (Electron)
    RedirectHomeTabsToLandingPage,
    /// `router.replace({ path })` (web)
    ReplaceRoute(String),
}

/// Runs `updateItems`: `saved` is the dispatch result and
/// `navigation_items_after` is `store.getters.getNavigationItems` once it
/// settles (a failed re-add can roll back to a persisted list without
/// Home, which must then redirect away from `/home`).
pub fn update_items(
    items: &[String],
    saved: bool,
    navigation_items_after: &[String],
    is_electron: bool,
    route_path: &str,
    landing_page: &str,
) -> (bool, Vec<Call>) {
    let mut calls = vec![Call::UpdateNavigationItems(items.to_vec())];
    if navigation_items_after.iter().any(|item| item == "home") {
        return (saved, calls);
    }
    if is_electron {
        calls.push(Call::RedirectHomeTabsToLandingPage);
    } else if route_path == "/home" {
        calls.push(Call::ReplaceRoute(format!("/{landing_page}")));
    }
    (saved, calls)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_write_retains_home_or_redirects_persisted_home_removal() {
        for electron in [true, false] {
            for home_retained in [true, false] {
                let after: Vec<String> = if home_retained {
                    vec!["home".into()]
                } else {
                    vec!["subscriptions".into()]
                };
                let items = vec!["home".to_string(), "subscriptions".to_string()];
                let (saved, calls) =
                    update_items(&items, false, &after, electron, "/home", "subscriptions");
                assert!(!saved);
                let expected = if home_retained {
                    vec![Call::UpdateNavigationItems(items.clone())]
                } else if electron {
                    vec![
                        Call::UpdateNavigationItems(items.clone()),
                        Call::RedirectHomeTabsToLandingPage,
                    ]
                } else {
                    vec![
                        Call::UpdateNavigationItems(items.clone()),
                        Call::ReplaceRoute("/subscriptions".into()),
                    ]
                };
                assert_eq!(
                    calls, expected,
                    "electron={electron} home_retained={home_retained}"
                );
            }
        }
    }
}
