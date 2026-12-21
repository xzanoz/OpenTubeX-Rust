//! Port of `src/renderer/tabs/tabPages.js`.
//! The unit tests below mirror `tests/unit/tab-pages.test.mjs`.

#[derive(Clone, Debug, PartialEq)]
pub struct TabPageRoute {
    pub full_path: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TabPage {
    pub key: i64,
    pub index: i64,
    pub route: TabPageRoute,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TabPageTarget {
    pub index: i64,
    pub route: TabPageRoute,
}

/// Lists the page instances a tab keeps mounted after showing a history entry.
/// Pages are ordered by history index with the shown page last, so a retained
/// page never moves in the DOM and always paints below the shown page.
///
/// Replacing the shown entry keeps its instance. Leaving an entry for a later
/// one retains its instance (up to `limit`) so Back can show it without reloading.
///
/// `target.index` is -1 when the entry is not in history; `get_entry_path`
/// returns the full path of the history entry at an index.
pub fn show_tab_page(
    mut pages: Vec<TabPage>,
    target: &TabPageTarget,
    get_entry_path: impl Fn(i64) -> Option<String>,
    mut create_key: impl FnMut() -> i64,
    limit: i64,
) -> Vec<TabPage> {
    // At the history limit, a push drops the oldest entry and keeps the index,
    // so the shown page moved down one entry instead of being replaced.
    if let Some(shown) = pages.last() {
        if get_entry_path(shown.index).as_deref() != Some(shown.route.full_path.as_str())
            && get_entry_path(shown.index - 1).as_deref() == Some(shown.route.full_path.as_str())
        {
            for page in pages.iter_mut() {
                page.index -= 1;
            }
        }
    }
    if let Some(current) = pages.last() {
        if current.index == target.index {
            if current.route.full_path == target.route.full_path {
                return pages;
            }
            let mut next = pages[..pages.len() - 1].to_vec();
            next.push(TabPage {
                route: target.route.clone(),
                ..current.clone()
            });
            return next;
        }
    }

    let current_index = pages.len().checked_sub(1);
    let reused = pages.iter().enumerate().position(|(position, page)| {
        Some(position) != current_index
            && page.index == target.index
            && page.route.full_path == target.route.full_path
    });
    let mut kept: Vec<TabPage> = if limit > 0 {
        pages
            .iter()
            .enumerate()
            .filter(|(position, page)| {
                Some(*position) != reused
                    && page.index >= 0
                    && page.index < target.index
                    && get_entry_path(page.index).as_deref() == Some(page.route.full_path.as_str())
            })
            .map(|(_, page)| page.clone())
            .collect()
    } else {
        Vec::new()
    };
    if limit > 0 && kept.len() > limit as usize {
        kept.drain(..kept.len() - limit as usize);
    }
    kept.push(match reused {
        Some(position) => TabPage {
            route: target.route.clone(),
            ..pages[position].clone()
        },
        None => TabPage {
            key: create_key(),
            index: target.index,
            route: target.route.clone(),
        },
    });
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(full_path: &str) -> TabPageRoute {
        TabPageRoute {
            full_path: full_path.to_string(),
            path: full_path.split('?').next().unwrap().to_string(),
        }
    }

    struct Tab {
        key: i64,
        history: Vec<TabPageRoute>,
        pages: Vec<TabPage>,
    }

    impl Tab {
        fn new(paths: &[&str]) -> Self {
            Tab {
                key: 0,
                history: paths.iter().map(|path| route(path)).collect(),
                pages: Vec::new(),
            }
        }

        fn show(&mut self, index: i64) -> Vec<String> {
            self.show_with_limit(index, 1)
        }

        fn show_with_limit(&mut self, index: i64, limit: i64) -> Vec<String> {
            let history: Vec<String> = self
                .history
                .iter()
                .map(|entry| entry.full_path.clone())
                .collect();
            let target = TabPageTarget {
                index,
                route: self.history[index as usize].clone(),
            };
            let pages = std::mem::take(&mut self.pages);
            let mut key = self.key;
            self.pages = show_tab_page(
                pages,
                &target,
                |i| history.get(i as usize).cloned(),
                || {
                    key += 1;
                    key
                },
                limit,
            );
            self.key = key;
            self.pages
                .iter()
                .map(|page| format!("{}:{}", page.key, page.route.full_path))
                .collect()
        }
    }

    #[test]
    fn back_returns_to_the_page_instance_the_tab_left() {
        let mut pages = Tab::new(&["/channel/a", "/search/a", "/search/b"]);
        pages.show(0);
        pages.show(1);
        assert_eq!(
            pages.show(2),
            ["2:/search/a", "3:/search/b"],
            "keep only the latest page left"
        );
        assert_eq!(pages.show(1), ["2:/search/a"], "reuse the kept instance");
        assert_eq!(
            pages.show(0),
            ["4:/channel/a"],
            "mount pages that were not kept"
        );
    }

    #[test]
    fn at_the_history_limit_a_push_still_keeps_the_page_the_tab_left() {
        let mut pages = Tab::new(&["/subscriptions", "/history", "/trending"]);
        pages.show(1);
        pages.show(2);
        // The navigation service drops the oldest entry, so the index stays the same.
        pages.history.remove(0);
        pages.history.push(route("/userplaylists"));
        assert_eq!(pages.show(2), ["2:/trending", "3:/userplaylists"]);
        assert_eq!(
            pages.show(1),
            ["2:/trending"],
            "Back reuses the kept instance"
        );
    }

    #[test]
    fn replacing_the_shown_entry_keeps_its_instance() {
        let mut pages = Tab::new(&["/subscriptions", "/channel/a"]);
        pages.show(0);
        pages.show(1);
        pages.history[1] = route("/channel/a/shorts");
        assert_eq!(pages.show(1), ["1:/subscriptions", "2:/channel/a/shorts"]);
    }

    #[test]
    fn a_kept_page_that_no_longer_matches_its_history_entry_is_dropped() {
        let mut pages = Tab::new(&["/subscriptions", "/history"]);
        pages.show(0);
        pages.history[0] = route("/trending");
        assert_eq!(
            pages.show(1),
            ["2:/history"],
            "never show another page for an entry"
        );
    }
}
