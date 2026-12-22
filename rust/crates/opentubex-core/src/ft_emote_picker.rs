//! Port of `src/renderer/components/FtEmotePicker/FtEmotePicker.vue`
//! (pure logic).
//!
//! Caller boundary: rendering, the search input, scroll clamping, measuring
//! button rectangles, computed direction, IME composition detection
//! (`isComposingKey`), and actually focusing elements stay with the caller,
//! which passes rectangles and flags in and acts on the returned actions.
//! There is no JS unit test for this component; the tests below follow the
//! source branches.

pub const DEFAULT_SELECT_LOCKED: bool = false;
pub const RESULTS_SECTION_ID: &str = "results";

/// One emote, as in the source `PickerEmote` typedef. `label` is the
/// accessible name and tooltip, defaulting to `name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerEmote {
    pub id: String,
    pub name: String,
    pub src: String,
    pub srcset: Option<String>,
    pub locked: bool,
    pub label: Option<String>,
}

/// One section of emotes, as in the source `PickerSection` typedef.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerSection {
    pub id: String,
    pub title: String,
    pub emotes: Vec<PickerEmote>,
}

/// A visible emote: indexes into the input sections plus the
/// `${section.id}:${emote.id}` key the template uses. `rank` is set only
/// for search results (0 exact, 1 prefix, 2 substring).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleEmote {
    pub section_index: usize,
    pub emote_index: usize,
    pub key: String,
    pub rank: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleSection {
    pub id: String,
    pub title: String,
    pub emotes: Vec<VisibleEmote>,
}

fn emote_key(section: &PickerSection, emote: &PickerEmote) -> String {
    format!("{}:{}", section.id, emote.id)
}

/// `visibleSections`. Without a search, non-empty sections show as they are.
/// With one, the matches of every section show together without headings,
/// exact names first, then names that start with the search, then names
/// that merely contain it; equal ranks keep their original order (the JS
/// sort is stable, as is `sort_by_key`).
pub fn visible_sections(sections: &[PickerSection], search: &str) -> Vec<VisibleSection> {
    let query = search.trim().to_lowercase();
    if query.is_empty() {
        return sections
            .iter()
            .enumerate()
            .filter(|(_, section)| !section.emotes.is_empty())
            .map(|(section_index, section)| VisibleSection {
                id: section.id.clone(),
                title: section.title.clone(),
                emotes: section
                    .emotes
                    .iter()
                    .enumerate()
                    .map(|(emote_index, emote)| VisibleEmote {
                        section_index,
                        emote_index,
                        key: emote_key(section, emote),
                        rank: None,
                    })
                    .collect(),
            })
            .collect();
    }

    let mut matches: Vec<VisibleEmote> = Vec::new();
    for (section_index, section) in sections.iter().enumerate() {
        for (emote_index, emote) in section.emotes.iter().enumerate() {
            let name = emote.name.to_lowercase();
            let rank = if name == query {
                0
            } else if name.starts_with(&query) {
                1
            } else if name.contains(&query) {
                2
            } else {
                continue;
            };
            matches.push(VisibleEmote {
                section_index,
                emote_index,
                key: emote_key(section, emote),
                rank: Some(rank),
            });
        }
    }
    if matches.is_empty() {
        return Vec::new();
    }
    matches.sort_by_key(|item| item.rank);
    vec![VisibleSection {
        id: RESULTS_SECTION_ID.to_owned(),
        title: String::new(),
        emotes: matches,
    }]
}

/// The `focusKey` watcher: one emote is in the tab order, the first until
/// another gets focus; when the focused emote disappears the first visible
/// one takes over, or none.
pub fn focus_key_after_visible(current: &str, visible: &[VisibleSection]) -> String {
    let mut first: Option<&str> = None;
    for section in visible {
        for item in &section.emotes {
            if item.key == current {
                return current.to_owned();
            }
            if first.is_none() {
                first = Some(&item.key);
            }
        }
    }
    first.unwrap_or_default().to_owned()
}

/// `choose`: a locked emote is only chosen with `selectLocked`.
pub fn can_choose(locked: bool, select_locked: bool) -> bool {
    !locked || select_locked
}

/// The button title and aria-label: `label || name`, so an empty label
/// falls back to the name.
pub fn accessible_name<'a>(label: Option<&'a str>, name: &'a str) -> &'a str {
    match label {
        Some(label) if !label.is_empty() => label,
        _ => name,
    }
}

/// The `aria-disabled` binding: `'true'` for a locked emote that cannot be
/// chosen, otherwise the attribute is absent.
pub fn aria_disabled(locked: bool, select_locked: bool) -> Option<&'static str> {
    (locked && !select_locked).then_some("true")
}

/// The roving `tabindex` binding.
pub fn tabindex(key: &str, focus_key: &str) -> i32 {
    if key == focus_key {
        0
    } else {
        -1
    }
}

/// The section heading id, `${idPrefix}-${section.id}`.
pub fn section_title_id(id_prefix: &str, section_id: &str) -> String {
    format!("{id_prefix}-{section_id}")
}

/// The grid's `aria-labelledby` / `aria-label` pair: a titled section
/// labels the grid by its heading, an untitled one (search results) by the
/// translated "Search Results" the caller passes in.
pub fn grid_aria_label<'a>(
    id_prefix: &str,
    section: &VisibleSection,
    search_results_label: &'a str,
) -> (Option<String>, Option<&'a str>) {
    if section.title.is_empty() {
        (None, Some(search_results_label))
    } else {
        (Some(section_title_id(id_prefix, &section.id)), None)
    }
}

/// A button rectangle as the caller measured it (`getBoundingClientRect`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonRect {
    pub top: f64,
    pub left: f64,
    pub width: f64,
}

/// What `handleGridKeydown` decided. `Focus` and `FocusSearch` come with
/// `preventDefault()`; `Ignore` leaves the event alone (an unhandled key,
/// a target outside the grid, or ArrowDown with no row below).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridKeyAction {
    Ignore,
    FocusSearch,
    Focus(usize),
}

/// `handleGridKeydown` over the caller's button rectangles, in DOM order.
/// `index` is the event target's position, `None` when it is not a button;
/// `rtl` is the computed direction of the current button.
pub fn grid_key_action(
    key: &str,
    index: Option<usize>,
    rects: &[ButtonRect],
    rtl: bool,
) -> GridKeyAction {
    let Some(index) = index.filter(|index| *index < rects.len()) else {
        return GridKeyAction::Ignore;
    };
    let next = match key {
        "ArrowRight" => index.checked_add_signed(if rtl { -1 } else { 1 }),
        "ArrowLeft" => index.checked_add_signed(if rtl { 1 } else { -1 }),
        "ArrowDown" | "ArrowUp" => {
            let down = key == "ArrowDown";
            let current = rects[index];
            let rows: Vec<usize> = rects
                .iter()
                .enumerate()
                .filter(|(_, rect)| {
                    if down {
                        rect.top > current.top + 1.0
                    } else {
                        rect.top < current.top - 1.0
                    }
                })
                .map(|(i, _)| i)
                .collect();
            if rows.is_empty() {
                // Up from the first row returns to the search; down from
                // the last row does nothing, without preventing default.
                return if down {
                    GridKeyAction::Ignore
                } else {
                    GridKeyAction::FocusSearch
                };
            }
            let row_top = rows.iter().map(|i| rects[*i].top).fold(
                if down {
                    f64::INFINITY
                } else {
                    f64::NEG_INFINITY
                },
                |acc, top| {
                    if down {
                        acc.min(top)
                    } else {
                        acc.max(top)
                    }
                },
            );
            let center = current.left + current.width / 2.0;
            // The nearest emote in that row; ties keep the earlier button,
            // as the JS reduce only replaces on a strictly smaller distance.
            let mut best: Option<usize> = None;
            for i in rows
                .into_iter()
                .filter(|i| (rects[*i].top - row_top).abs() <= 1.0)
            {
                let distance = (rects[i].left + rects[i].width / 2.0 - center).abs();
                let better = match best {
                    None => true,
                    Some(best) => {
                        distance < (rects[best].left + rects[best].width / 2.0 - center).abs()
                    }
                };
                if better {
                    best = Some(i);
                }
            }
            best
        }
        "Home" => Some(0),
        "End" => rects.len().checked_sub(1),
        _ => return GridKeyAction::Ignore,
    };
    // `focusButton(next ?? buttons[index])`: stepping off either end keeps
    // focus where it is, still preventing default.
    GridKeyAction::Focus(next.filter(|next| *next < rects.len()).unwrap_or(index))
}

/// What `handleSearchKeydown` decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchKeyAction {
    Ignore,
    /// ArrowDown: focus the first emote button, if there is one.
    FocusFirstEmote,
    /// Enter: choose this visible emote (indexes into the input sections).
    Choose {
        section_index: usize,
        emote_index: usize,
    },
}

/// `handleSearchKeydown`. `composing` is the caller's `isComposingKey`
/// result; those keys pick and confirm IME candidates instead.
pub fn search_key_action(
    key: &str,
    composing: bool,
    sections: &[PickerSection],
    visible: &[VisibleSection],
    select_locked: bool,
) -> SearchKeyAction {
    if composing {
        return SearchKeyAction::Ignore;
    }
    match key {
        "ArrowDown" => SearchKeyAction::FocusFirstEmote,
        "Enter" => {
            for section in visible {
                for item in &section.emotes {
                    let emote = &sections[item.section_index].emotes[item.emote_index];
                    if can_choose(emote.locked, select_locked) {
                        return SearchKeyAction::Choose {
                            section_index: item.section_index,
                            emote_index: item.emote_index,
                        };
                    }
                }
            }
            SearchKeyAction::Ignore
        }
        _ => SearchKeyAction::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emote(id: &str, name: &str) -> PickerEmote {
        PickerEmote {
            id: id.to_owned(),
            name: name.to_owned(),
            src: format!("{id}.png"),
            srcset: None,
            locked: false,
            label: None,
        }
    }

    fn sections() -> Vec<PickerSection> {
        vec![
            PickerSection {
                id: "a".to_owned(),
                title: "A".to_owned(),
                emotes: vec![emote("1", "cat"), emote("2", "cats"), emote("3", "dog")],
            },
            PickerSection {
                id: "empty".to_owned(),
                title: "Empty".to_owned(),
                emotes: vec![],
            },
            PickerSection {
                id: "b".to_owned(),
                title: "B".to_owned(),
                emotes: vec![emote("4", "wildcat"), emote("5", "CAT")],
            },
        ]
    }

    #[test]
    fn no_search_keeps_sections_and_drops_empty_ones() {
        let visible = visible_sections(&sections(), "  ");
        assert_eq!(visible.len(), 2);
        assert_eq!(visible[0].id, "a");
        assert_eq!(visible[0].emotes[1].key, "a:2");
        assert_eq!(visible[1].emotes[0].section_index, 2);
        assert!(visible
            .iter()
            .all(|s| s.emotes.iter().all(|e| e.rank.is_none())));
    }

    #[test]
    fn search_ranks_exact_then_prefix_then_substring() {
        let visible = visible_sections(&sections(), " Cat ");
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].id, "results");
        assert_eq!(visible[0].title, "");
        let keys: Vec<(&str, Option<u8>)> = visible[0]
            .emotes
            .iter()
            .map(|e| (e.key.as_str(), e.rank))
            .collect();
        // Exact matches keep their original order across sections.
        assert_eq!(
            keys,
            [
                ("a:1", Some(0)),
                ("b:5", Some(0)),
                ("a:2", Some(1)),
                ("b:4", Some(2))
            ]
        );
        assert!(visible_sections(&sections(), "zebra").is_empty());
    }

    #[test]
    fn focus_key_falls_back_to_first_visible() {
        let visible = visible_sections(&sections(), "");
        assert_eq!(focus_key_after_visible("b:4", &visible), "b:4");
        assert_eq!(focus_key_after_visible("gone:9", &visible), "a:1");
        assert_eq!(focus_key_after_visible("", &visible), "a:1");
        assert_eq!(focus_key_after_visible("a:1", &[]), "");
    }

    #[test]
    fn locked_and_label_rules() {
        assert!(can_choose(false, false));
        assert!(!can_choose(true, false));
        assert!(can_choose(true, true));
        assert_eq!(accessible_name(Some("Cat face"), "cat"), "Cat face");
        assert_eq!(accessible_name(Some(""), "cat"), "cat");
        assert_eq!(accessible_name(None, "cat"), "cat");
        assert_eq!(aria_disabled(true, false), Some("true"));
        assert_eq!(aria_disabled(true, true), None);
        assert_eq!(aria_disabled(false, false), None);
        assert_eq!(tabindex("a:1", "a:1"), 0);
        assert_eq!(tabindex("a:2", "a:1"), -1);
    }

    #[test]
    fn grid_aria_labels() {
        let visible = visible_sections(&sections(), "");
        assert_eq!(
            grid_aria_label("v1", &visible[0], "Search Results"),
            (Some("v1-a".to_owned()), None)
        );
        let results = visible_sections(&sections(), "cat");
        assert_eq!(
            grid_aria_label("v1", &results[0], "Search Results"),
            (None, Some("Search Results"))
        );
    }

    fn rect(top: f64, left: f64) -> ButtonRect {
        ButtonRect {
            top,
            left,
            width: 40.0,
        }
    }

    #[test]
    fn grid_left_right_and_ends() {
        // Two rows of two.
        let rects = [
            rect(0.0, 0.0),
            rect(0.0, 50.0),
            rect(50.0, 0.0),
            rect(50.0, 50.0),
        ];
        assert_eq!(
            grid_key_action("ArrowRight", Some(0), &rects, false),
            GridKeyAction::Focus(1)
        );
        assert_eq!(
            grid_key_action("ArrowRight", Some(0), &rects, true),
            GridKeyAction::Focus(0)
        );
        assert_eq!(
            grid_key_action("ArrowLeft", Some(1), &rects, true),
            GridKeyAction::Focus(2)
        );
        assert_eq!(
            grid_key_action("ArrowLeft", Some(0), &rects, false),
            GridKeyAction::Focus(0)
        );
        assert_eq!(
            grid_key_action("Home", Some(3), &rects, false),
            GridKeyAction::Focus(0)
        );
        assert_eq!(
            grid_key_action("End", Some(0), &rects, false),
            GridKeyAction::Focus(3)
        );
        assert_eq!(
            grid_key_action("Tab", Some(0), &rects, false),
            GridKeyAction::Ignore
        );
        assert_eq!(
            grid_key_action("ArrowRight", None, &rects, false),
            GridKeyAction::Ignore
        );
    }

    #[test]
    fn grid_up_down_picks_nearest_in_row() {
        // Second row is offset, so the nearest center wins over the column.
        let rects = [
            rect(0.0, 0.0),
            rect(0.0, 50.0),
            rect(50.0, 30.0),
            rect(50.0, 90.0),
        ];
        assert_eq!(
            grid_key_action("ArrowDown", Some(0), &rects, false),
            GridKeyAction::Focus(2)
        );
        assert_eq!(
            grid_key_action("ArrowDown", Some(1), &rects, false),
            GridKeyAction::Focus(2)
        );
        assert_eq!(
            grid_key_action("ArrowUp", Some(3), &rects, false),
            GridKeyAction::Focus(1)
        );
        assert_eq!(
            grid_key_action("ArrowDown", Some(2), &rects, false),
            GridKeyAction::Ignore
        );
        assert_eq!(
            grid_key_action("ArrowUp", Some(0), &rects, false),
            GridKeyAction::FocusSearch
        );
    }

    #[test]
    fn search_keys() {
        let mut sections = sections();
        sections[0].emotes[0].locked = true;
        let visible = visible_sections(&sections, "cat");
        assert_eq!(
            search_key_action("ArrowDown", false, &sections, &visible, false),
            SearchKeyAction::FocusFirstEmote
        );
        // Enter skips the locked exact match for the next choosable one.
        assert_eq!(
            search_key_action("Enter", false, &sections, &visible, false),
            SearchKeyAction::Choose {
                section_index: 2,
                emote_index: 1
            }
        );
        assert_eq!(
            search_key_action("Enter", false, &sections, &visible, true),
            SearchKeyAction::Choose {
                section_index: 0,
                emote_index: 0
            }
        );
        assert_eq!(
            search_key_action("Enter", true, &sections, &visible, true),
            SearchKeyAction::Ignore
        );
        assert_eq!(
            search_key_action("a", false, &sections, &visible, true),
            SearchKeyAction::Ignore
        );
        assert_eq!(
            search_key_action("Enter", false, &sections, &[], false),
            SearchKeyAction::Ignore
        );
    }
}
