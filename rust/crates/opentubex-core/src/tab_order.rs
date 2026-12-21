//! Port of `src/main/tabs/tabOrder.js`.
//! The unit tests below mirror `tests/unit/tab-order.test.mjs`.
//!
//! JS `Map<string, tab>` becomes an ordered `Vec<(String, Tab)>`. Non-string
//! and sparse (hole) tab IDs cannot be represented, so those two JS
//! rejections have no Rust counterpart; every other check is identical.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tab {
    pub is_pinned: bool,
    pub placement_opener_tab_id: Option<String>,
    pub group_id: Option<String>,
}

pub type Tabs = Vec<(String, Tab)>;

/// Validate and build a complete tab order. Pinned tabs must come first.
pub fn build_reordered_tab_map(tabs: &Tabs, tab_ids: &[String]) -> Option<Tabs> {
    let mut seen: Vec<&String> = Vec::new();
    if tab_ids.len() != tabs.len()
        || tab_ids.iter().any(|id| {
            if seen.contains(&id) {
                true
            } else {
                seen.push(id);
                false
            }
        })
        || !tab_ids
            .iter()
            .all(|id| tabs.iter().any(|(tab_id, _)| tab_id == id))
    {
        return None;
    }

    let mut found_unpinned_tab = false;
    for tab_id in tab_ids {
        let tab = &tabs.iter().find(|(id, _)| id == tab_id).unwrap().1;
        if tab.is_pinned {
            if found_unpinned_tab {
                return None;
            }
        } else {
            found_unpinned_tab = true;
        }
    }

    Some(
        tab_ids
            .iter()
            .map(|tab_id| {
                let tab = tabs.iter().find(|(id, _)| id == tab_id).unwrap().1.clone();
                (tab_id.clone(), tab)
            })
            .collect(),
    )
}

/// Start a new opened-order chain after the user manually rearranges tabs.
pub fn reset_tab_placement_openers(tabs: &mut Tabs) {
    for (_, tab) in tabs.iter_mut() {
        tab.placement_opener_tab_id = None;
    }
}

/// Find the end of the contiguous group created from an opener. Tabs moved out
/// of that group do not become its new insertion point.
pub fn get_grouped_tab_insert_index(
    tabs: &Tabs,
    opener_tab_id: &str,
    is_pinned: bool,
) -> Option<usize> {
    let opener_index = tabs
        .iter()
        .position(|(tab_id, _)| tab_id == opener_tab_id)?;
    let pinned_count = tabs.iter().filter(|(_, tab)| tab.is_pinned).count();
    let opener_is_pinned = tabs[opener_index].1.is_pinned;
    let mut insert_index = if opener_is_pinned && !is_pinned {
        pinned_count
    } else {
        opener_index + 1
    };
    while insert_index < tabs.len()
        && tabs[insert_index].1.placement_opener_tab_id.as_deref() == Some(opener_tab_id)
    {
        insert_index += 1;
    }
    Some(insert_index)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedTab {
    pub id: Option<String>,
    pub placement_opener_tab_id: Option<String>,
}

/// Restore opener relationships after every saved tab exists, including links
/// to openers that appeared later in the saved order.
pub fn restore_tab_placement_openers(tabs: &mut Tabs, saved_tabs: &[SavedTab]) {
    // A later saved entry with the same ID overwrites an earlier one, as in a Map.
    let saved_opener = |tab_id: &str| {
        saved_tabs
            .iter()
            .rev()
            .find(|saved| saved.id.as_deref() == Some(tab_id))
            .and_then(|saved| saved.placement_opener_tab_id.clone())
    };
    let known: Vec<String> = tabs.iter().map(|(id, _)| id.clone()).collect();
    for (tab_id, tab) in tabs.iter_mut() {
        tab.placement_opener_tab_id =
            saved_opener(tab_id).filter(|opener| opener != tab_id && known.contains(opener));
    }
}

/// Order tabs so each group's tabs follow one another from where the group's
/// first tab is. Tabs between them move after the group. `None` when the
/// order already holds (or there are no groups).
pub fn get_contiguous_group_order(tabs: &Tabs) -> Option<Vec<String>> {
    let mut tab_ids_by_group: Vec<(String, Vec<String>)> = Vec::new();
    for (tab_id, tab) in tabs {
        let Some(group_id) = &tab.group_id else {
            continue;
        };
        match tab_ids_by_group.iter_mut().find(|(id, _)| id == group_id) {
            Some((_, ids)) => ids.push(tab_id.clone()),
            None => tab_ids_by_group.push((group_id.clone(), vec![tab_id.clone()])),
        }
    }
    if tab_ids_by_group.is_empty() {
        return None;
    }

    let mut order = Vec::new();
    for (tab_id, tab) in tabs {
        match &tab.group_id {
            None => order.push(tab_id.clone()),
            Some(group_id) => {
                let ids = &tab_ids_by_group
                    .iter()
                    .find(|(id, _)| id == group_id)
                    .unwrap()
                    .1;
                if ids[0] == *tab_id {
                    order.extend(ids.iter().cloned());
                }
            }
        }
    }
    if tabs.iter().map(|(id, _)| id).eq(order.iter()) {
        None
    } else {
        Some(order)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(is_pinned: bool) -> Tab {
        Tab {
            is_pinned,
            ..Default::default()
        }
    }

    fn create_tabs() -> Tabs {
        vec![
            ("pinned".into(), tab(true)),
            ("first".into(), tab(false)),
            ("second".into(), tab(false)),
        ]
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn rejects_incomplete_duplicate_unknown_and_interleaved_tab_orders() {
        let tabs = create_tabs();
        assert_eq!(
            build_reordered_tab_map(&tabs, &ids(&["pinned", "first"])),
            None
        );
        assert_eq!(
            build_reordered_tab_map(&tabs, &ids(&["pinned", "first", "first"])),
            None
        );
        assert_eq!(
            build_reordered_tab_map(&tabs, &ids(&["pinned", "first", "unknown"])),
            None
        );
        assert_eq!(
            build_reordered_tab_map(&tabs, &ids(&["first", "pinned", "second"])),
            None
        );
        // Non-string and sparse IDs are unrepresentable in the Rust signature.
        let reordered =
            build_reordered_tab_map(&tabs, &ids(&["pinned", "second", "first"])).unwrap();
        assert_eq!(
            reordered
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>(),
            ["pinned", "second", "first"]
        );
    }

    #[test]
    fn resets_opened_order_chains_after_a_manual_reorder() {
        let opener = |id: Option<&str>| Tab {
            placement_opener_tab_id: id.map(str::to_string),
            ..Default::default()
        };
        let mut tabs: Tabs = vec![
            ("subscriptions".into(), opener(None)),
            ("first-video".into(), opener(Some("subscriptions"))),
            ("second-video".into(), opener(Some("subscriptions"))),
        ];
        reset_tab_placement_openers(&mut tabs);
        assert!(tabs
            .iter()
            .all(|(_, tab)| tab.placement_opener_tab_id.is_none()));
    }

    #[test]
    fn appends_new_tabs_to_the_contiguous_group_created_from_their_opener() {
        let grouped = |opener: Option<&str>| Tab {
            placement_opener_tab_id: opener.map(str::to_string),
            ..Default::default()
        };
        let tabs: Tabs = vec![
            ("subscriptions".into(), grouped(None)),
            ("first-video".into(), grouped(Some("subscriptions"))),
            ("second-video".into(), grouped(Some("subscriptions"))),
            ("existing".into(), grouped(None)),
        ];
        assert_eq!(
            get_grouped_tab_insert_index(&tabs, "subscriptions", false),
            Some(3)
        );
        assert_eq!(get_grouped_tab_insert_index(&tabs, "missing", false), None);
    }

    #[test]
    fn starts_an_unpinned_group_after_all_pinned_tabs() {
        let tabs: Tabs = vec![
            ("subscriptions".into(), tab(true)),
            ("other-pinned".into(), tab(true)),
            ("existing".into(), tab(false)),
        ];
        assert_eq!(
            get_grouped_tab_insert_index(&tabs, "subscriptions", false),
            Some(2)
        );
    }

    #[test]
    fn restores_forward_opener_links_after_every_saved_tab_exists() {
        let mut tabs: Tabs = ["moved-video", "subscriptions", "invalid", "self-linked"]
            .into_iter()
            .map(|id| (id.into(), Tab::default()))
            .collect();
        let saved = vec![
            SavedTab {
                id: Some("moved-video".into()),
                placement_opener_tab_id: Some("subscriptions".into()),
            },
            SavedTab {
                id: Some("subscriptions".into()),
                placement_opener_tab_id: None,
            },
            SavedTab {
                id: Some("invalid".into()),
                placement_opener_tab_id: Some("missing".into()),
            },
            SavedTab {
                id: Some("self-linked".into()),
                placement_opener_tab_id: Some("self-linked".into()),
            },
        ];
        restore_tab_placement_openers(&mut tabs, &saved);
        let opener = |id: &str| {
            tabs.iter()
                .find(|(tab_id, _)| tab_id == id)
                .unwrap()
                .1
                .placement_opener_tab_id
                .clone()
        };
        assert_eq!(opener("moved-video").as_deref(), Some("subscriptions"));
        assert_eq!(opener("invalid"), None);
        assert_eq!(opener("self-linked"), None);
    }

    #[test]
    fn gathers_each_group_after_its_first_tab() {
        let grouped = |group: Option<&str>| Tab {
            group_id: group.map(str::to_string),
            ..Default::default()
        };
        let tabs: Tabs = vec![
            (
                "pinned".into(),
                Tab {
                    is_pinned: true,
                    ..grouped(None)
                },
            ),
            ("first".into(), grouped(Some("research"))),
            ("loose".into(), grouped(None)),
            ("second".into(), grouped(Some("research"))),
            ("other".into(), grouped(Some("music"))),
            ("third".into(), grouped(Some("research"))),
        ];
        let order = get_contiguous_group_order(&tabs).unwrap();
        assert_eq!(
            order,
            ids(&["pinned", "first", "second", "third", "loose", "other"])
        );
        let reordered: Tabs = order
            .iter()
            .map(|id| {
                (
                    id.clone(),
                    tabs.iter()
                        .find(|(tab_id, _)| tab_id == id)
                        .unwrap()
                        .1
                        .clone(),
                )
            })
            .collect();
        assert_eq!(get_contiguous_group_order(&reordered), None);
    }
}
