//! Port of `src/renderer/components/FtFindBar/FtFindBar.vue` (pure logic).
//!
//! Caller boundary: the DOM input, text-node walking, `CSS.highlights`
//! painting, scrolling, selection/focus, the store, Electron detection, and
//! keyboard-shortcut matching stay with the caller, which passes their
//! results in and acts on the returned actions. There is no JS unit test
//! for this component (only an Electron E2E spec); the tests below follow
//! the source branches.

pub const MATCH_HIGHLIGHT_NAME: &str = "findbarmatch";
pub const CURRENT_MATCH_HIGHLIGHT_NAME: &str = "findbarmatchcurrent";
pub const MATCH_HIGHLIGHT_PRIORITY: u32 = 0;
pub const CURRENT_MATCH_HIGHLIGHT_PRIORITY: u32 = 1;
/// The `closest()` selector for text nodes that are never searchable.
pub const NON_SEARCHABLE_SELECTOR: &str =
    "datalist, input, option, optgroup, script, select, style, template, textarea";

/// `findbarStatus`: blank for an empty query, the translated "No matches"
/// the caller passes in, otherwise the 1-based `index/count`.
pub fn findbar_status(
    query: &str,
    match_index: usize,
    match_count: usize,
    no_matches_label: &str,
) -> String {
    if query.trim().is_empty() {
        String::new()
    } else if match_count == 0 {
        no_matches_label.to_owned()
    } else {
        format!("{match_index}/{match_count}")
    }
}

/// One tab's saved find bar state (`findbarStateByTabId` values).
/// `match_index` is 0-based here, unlike the displayed 1-based index.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TabFindState {
    pub visible: bool,
    pub query: String,
    pub match_index: usize,
}

/// What restoring a tab asks the caller to do after clearing highlights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabRestore {
    pub visible: bool,
    pub query: String,
    /// When the restored bar is visible with a non-empty query, highlight
    /// this trimmed query and then select this 0-based match index.
    pub rehighlight: Option<(String, usize)>,
}

/// The find bar's own state plus every desktop tab's saved state, kept in
/// insertion order like the JS `Map`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FindBar {
    pub visible: bool,
    pub query: String,
    /// 1-based while matches exist, 0 otherwise.
    pub match_index: usize,
    pub match_count: usize,
    pub state_by_tab_id: Vec<(String, TabFindState)>,
}

impl FindBar {
    /// The `presentedTabId` watcher. Returns `None` when nothing happens
    /// (not Electron, or the same tab); otherwise the caller clears the
    /// highlights and follows the returned restore.
    pub fn switch_tab(
        &mut self,
        is_electron: bool,
        tab_id: &str,
        previous_tab_id: Option<&str>,
        open_tab_ids: &[&str],
    ) -> Option<TabRestore> {
        if !is_electron || previous_tab_id == Some(tab_id) {
            return None;
        }
        // An empty previous id is falsy in the JS and saves nothing.
        if let Some(previous) = previous_tab_id.filter(|id| !id.is_empty()) {
            if self.visible || !self.query.is_empty() {
                let state = TabFindState {
                    visible: self.visible,
                    query: self.query.clone(),
                    match_index: self.match_index.saturating_sub(1),
                };
                match self
                    .state_by_tab_id
                    .iter_mut()
                    .find(|(id, _)| id == previous)
                {
                    Some((_, saved)) => *saved = state,
                    None => self.state_by_tab_id.push((previous.to_owned(), state)),
                }
            } else {
                self.state_by_tab_id.retain(|(id, _)| id != previous);
            }
        }
        // Closed tabs never show their find bar again.
        self.state_by_tab_id
            .retain(|(id, _)| open_tab_ids.contains(&id.as_str()));

        let state = self
            .state_by_tab_id
            .iter()
            .find(|(id, _)| id == tab_id)
            .map(|(_, state)| state.clone())
            .unwrap_or_default();
        self.visible = state.visible;
        self.query = state.query.clone();
        self.match_index = 0;
        self.match_count = 0;
        let trimmed = state.query.trim();
        let rehighlight =
            (state.visible && !trimmed.is_empty()).then(|| (trimmed.to_owned(), state.match_index));
        Some(TabRestore {
            visible: state.visible,
            query: state.query,
            rehighlight,
        })
    }

    /// `openFindbar`, minus focusing the input: the bar shows, and a
    /// non-empty trimmed selection replaces the query. Returns whether the
    /// query was replaced; the caller then focuses, selects, and searches.
    pub fn open(&mut self, selection: Option<&str>) -> bool {
        self.visible = true;
        match selection
            .map(str::trim)
            .filter(|selection| !selection.is_empty())
        {
            Some(selection) => {
                self.query = selection.to_owned();
                true
            }
            None => false,
        }
    }

    /// `closeFindbar`, minus clearing the highlights.
    pub fn close(&mut self) {
        self.visible = false;
        self.match_index = 0;
        self.match_count = 0;
    }
}

/// What `findInPage` decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindAction {
    /// Empty query: counts reset, caller clears the highlights.
    Clear,
    /// Re-highlight this trimmed query from scratch.
    Highlight(String),
    /// Move to this 0-based index (wrapping is `select_match`'s job).
    Select(i64),
}

/// `findInPage`. `backwards` is `Some` for navigation (buttons, Enter with
/// or without Shift, the next/previous shortcuts) and `None` for typing,
/// which always re-highlights. `match_len` is the current match count the
/// caller holds; navigation with no matches re-highlights instead.
pub fn find_in_page(bar: &mut FindBar, backwards: Option<bool>, match_len: usize) -> FindAction {
    let query = bar.query.trim().to_owned();
    if query.is_empty() {
        bar.match_index = 0;
        bar.match_count = 0;
        return FindAction::Clear;
    }
    match backwards {
        Some(backwards) if match_len > 0 => {
            let direction: i64 = if backwards { -1 } else { 1 };
            FindAction::Select(bar.match_index as i64 - 1 + direction)
        }
        _ => FindAction::Highlight(query),
    }
}

/// `handleFindbarNavigationShortcut`: whether the shortcut was handled and,
/// if so, the `backwards` to search with. The caller matches the shortcuts
/// and prevents default when this returns `Some`.
pub fn navigation_shortcut(is_next: bool, is_previous: bool) -> Option<bool> {
    if !is_next && !is_previous {
        None
    } else {
        Some(is_previous)
    }
}

/// `selectFindbarMatch`'s index math: the wrapped 0-based index to paint
/// as current, or `None` when there are no matches (both counts reset).
/// The caller then sets the displayed index to `next + 1` and the count to
/// `match_len`. Reachable indexes are within one wrap of the range, where
/// this matches the JS `(index + length) % length`.
pub fn select_match(index: i64, match_len: usize) -> Option<usize> {
    if match_len == 0 {
        return None;
    }
    Some(index.rem_euclid(match_len as i64) as usize)
}

/// The index `highlightFindbarMatches` selects after painting: the first
/// match, or -1 when there are none.
pub fn initial_match_index(match_len: usize) -> i64 {
    if match_len > 0 {
        0
    } else {
        -1
    }
}

/// `scrollFindbarMatchIntoView`'s offset: how far to scroll so the match
/// centers in the viewport, or `None` for a zero-size match rect.
pub fn scroll_offset(
    rect_top: f64,
    rect_width: f64,
    rect_height: f64,
    viewport_height: f64,
) -> Option<f64> {
    if rect_width == 0.0 && rect_height == 0.0 {
        return None;
    }
    Some(rect_top + rect_height / 2.0 - viewport_height / 2.0)
}

/// Whether a text node is rejected while highlighting, from the caller's
/// DOM checks: inside the find bar itself (`closest('.findbar')`), inside
/// a non-searchable element (`closest(NON_SEARCHABLE_SELECTOR)`), or hidden.
/// A node without a parent element counts as hidden, as in the JS.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextNodeContext {
    pub in_findbar: bool,
    pub in_non_searchable: bool,
    pub has_parent_element: bool,
    pub display_none: bool,
    pub visibility_hidden: bool,
    pub in_aria_hidden: bool,
}

pub fn is_hidden_text_node(context: &TextNodeContext) -> bool {
    !context.has_parent_element
        || context.display_none
        || context.visibility_hidden
        || context.in_aria_hidden
}

pub fn reject_text_node(context: &TextNodeContext) -> bool {
    context.in_findbar || context.in_non_searchable || is_hidden_text_node(context)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_branches() {
        assert_eq!(findbar_status("", 0, 0, "No matches"), "");
        assert_eq!(findbar_status("  ", 1, 3, "No matches"), "");
        assert_eq!(findbar_status("cat", 0, 0, "No matches"), "No matches");
        assert_eq!(findbar_status("cat", 2, 3, "No matches"), "2/3");
    }

    #[test]
    fn tab_switch_saves_and_restores() {
        let mut bar = FindBar {
            visible: true,
            query: "cat".to_owned(),
            match_index: 3,
            match_count: 5,
            state_by_tab_id: vec![],
        };
        let restore = bar.switch_tab(true, "b", Some("a"), &["a", "b"]).unwrap();
        assert_eq!(
            restore,
            TabRestore {
                visible: false,
                query: String::new(),
                rehighlight: None,
            }
        );
        assert_eq!(bar.match_index, 0);
        // Saved 0-based: displayed 3 becomes index 2.
        assert_eq!(bar.state_by_tab_id[0].1.match_index, 2);

        let restore = bar.switch_tab(true, "a", Some("b"), &["a", "b"]).unwrap();
        assert!(restore.visible);
        assert_eq!(restore.query, "cat");
        assert_eq!(restore.rehighlight, Some(("cat".to_owned(), 2)));
    }

    #[test]
    fn tab_switch_noops_and_pruning() {
        let mut bar = FindBar {
            state_by_tab_id: vec![
                ("closed".to_owned(), TabFindState::default()),
                ("a".to_owned(), TabFindState::default()),
            ],
            ..FindBar::default()
        };
        assert_eq!(bar.switch_tab(false, "b", Some("a"), &["a", "b"]), None);
        assert_eq!(bar.switch_tab(true, "a", Some("a"), &["a"]), None);
        // Inactive previous tab state is dropped, closed tabs pruned.
        bar.switch_tab(true, "b", Some("a"), &["a", "b"]).unwrap();
        assert!(bar.state_by_tab_id.is_empty());
    }

    #[test]
    fn hidden_bar_with_query_still_saves() {
        let mut bar = FindBar {
            visible: false,
            query: "dog".to_owned(),
            ..FindBar::default()
        };
        let restore = bar.switch_tab(true, "b", Some("a"), &["a", "b"]).unwrap();
        assert_eq!(bar.state_by_tab_id[0].1.query, "dog");
        assert!(!restore.visible);
        // Restoring a hidden bar does not re-highlight.
        let restore = bar.switch_tab(true, "a", Some("b"), &["a", "b"]).unwrap();
        assert_eq!(restore.query, "dog");
        assert_eq!(restore.rehighlight, None);
    }

    #[test]
    fn open_and_close() {
        let mut bar = FindBar {
            query: "old".to_owned(),
            ..FindBar::default()
        };
        assert!(bar.open(Some("  new  ")));
        assert!(bar.visible);
        assert_eq!(bar.query, "new");
        assert!(!bar.open(Some("   ")));
        assert!(!bar.open(None));
        assert_eq!(bar.query, "new");
        bar.match_index = 2;
        bar.match_count = 4;
        bar.close();
        assert!(!bar.visible);
        assert_eq!((bar.match_index, bar.match_count), (0, 0));
    }

    #[test]
    fn find_in_page_branches() {
        let mut bar = FindBar {
            query: " cat ".to_owned(),
            match_index: 2,
            match_count: 3,
            ..FindBar::default()
        };
        assert_eq!(
            find_in_page(&mut bar, None, 3),
            FindAction::Highlight("cat".to_owned())
        );
        assert_eq!(
            find_in_page(&mut bar, Some(false), 3),
            FindAction::Select(2)
        );
        assert_eq!(find_in_page(&mut bar, Some(true), 3), FindAction::Select(0));
        // Navigation without matches re-highlights.
        assert_eq!(
            find_in_page(&mut bar, Some(false), 0),
            FindAction::Highlight("cat".to_owned())
        );
        bar.query = "  ".to_owned();
        assert_eq!(find_in_page(&mut bar, Some(false), 3), FindAction::Clear);
        assert_eq!((bar.match_index, bar.match_count), (0, 0));
    }

    #[test]
    fn shortcut_and_selection_math() {
        assert_eq!(navigation_shortcut(false, false), None);
        assert_eq!(navigation_shortcut(true, false), Some(false));
        assert_eq!(navigation_shortcut(false, true), Some(true));
        assert_eq!(navigation_shortcut(true, true), Some(true));
        assert_eq!(select_match(0, 3), Some(0));
        assert_eq!(select_match(3, 3), Some(0));
        assert_eq!(select_match(-1, 3), Some(2));
        assert_eq!(select_match(0, 0), None);
        assert_eq!(initial_match_index(3), 0);
        assert_eq!(initial_match_index(0), -1);
    }

    #[test]
    fn scroll_and_node_rejection() {
        assert_eq!(scroll_offset(100.0, 10.0, 20.0, 400.0), Some(-90.0));
        assert_eq!(scroll_offset(100.0, 0.0, 0.0, 400.0), None);
        assert_eq!(scroll_offset(100.0, 0.0, 20.0, 400.0), Some(-90.0));

        let visible = TextNodeContext {
            has_parent_element: true,
            ..TextNodeContext::default()
        };
        assert!(!reject_text_node(&visible));
        assert!(reject_text_node(&TextNodeContext::default()));
        assert!(reject_text_node(&TextNodeContext {
            in_findbar: true,
            ..visible
        }));
        assert!(reject_text_node(&TextNodeContext {
            in_non_searchable: true,
            ..visible
        }));
        assert!(reject_text_node(&TextNodeContext {
            visibility_hidden: true,
            ..visible
        }));
        assert!(reject_text_node(&TextNodeContext {
            in_aria_hidden: true,
            ..visible
        }));
    }
}
