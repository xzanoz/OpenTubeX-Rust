//! Pure decisions of `src/renderer/components/FtSelect/FtSelect.vue`.
//!
//! Caller boundary: Vue props/reactivity, DOM placement and scrolling,
//! focus, pointer and keyboard events, timers and emits stay with the
//! caller. It hands in option names/values as strings and plain flags.

pub const VARIANTS: [&str; 2] = ["filled", "outlined"];
pub const DEFAULT_VARIANT: &str = "outlined";
pub const EMITS: [&str; 4] = ["change", "open", "preview", "reset"];
pub const OPTION_PAGE_SIZE: usize = 100;
pub const PHONE_SEARCH_OPTION_THRESHOLD: usize = 10;
pub const TYPEAHEAD_RESET_MS: u64 = 700;
pub const PAGE_KEY_OFFSET: i64 = 10;
pub const LOAD_SENTINEL_ROOT_MARGIN: &str = "200px";
pub const DROPDOWN_PLACEMENTS: [&str; 2] = ["below", "above"];

pub fn valid_variant(value: &str) -> bool {
    VARIANTS.contains(&value)
}

/// A select in a settings row is also described by the row's description.
pub fn described_by(
    describe_by_id: Option<&str>,
    row_description_id: Option<&str>,
) -> Option<String> {
    let parts: Vec<&str> = [describe_by_id, row_description_id]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

pub fn dropdown_anchor(id: &str) -> String {
    format!("--select-{id}")
}

pub fn option_id(id: &str, index: usize) -> String {
    format!("{id}-option-{index}")
}

/// Desktop long lists get a search panel; phone sheets show search for
/// searchable selects or more than ten options regardless.
pub fn search_panel(searchable: bool, phone_layout: bool) -> bool {
    searchable && !phone_layout
}

pub fn show_search(searchable: bool, phone_layout: bool, option_count: usize) -> bool {
    search_panel(searchable, phone_layout)
        || (phone_layout && (searchable || option_count > PHONE_SEARCH_OPTION_THRESHOLD))
}

/// Indices of the options matching the trimmed, lowercased query; without
/// search shown every option matches.
pub fn filtered_option_indices(names: &[&str], query: &str, search_shown: bool) -> Vec<usize> {
    let query = if search_shown {
        query.trim().to_lowercase()
    } else {
        String::new()
    };
    names
        .iter()
        .enumerate()
        .filter(|(_, name)| query.is_empty() || name.to_lowercase().contains(&query))
        .map(|(index, _)| index)
        .collect()
}

/// The rendered window `[start, limit)` of a lazy list, clamped to the
/// filtered length; non-lazy lists render everything.
pub fn rendered_window(
    lazy: bool,
    start: usize,
    limit: usize,
    filtered_len: usize,
) -> (usize, usize) {
    if lazy {
        (start.min(filtered_len), limit.min(filtered_len))
    } else {
        (0, filtered_len)
    }
}

/// Extend the rendered window by a page to reach a neighbouring option, or
/// move it to a distant one without rendering every option in between.
pub fn render_option_at(
    lazy: bool,
    visible_index: i64,
    start: usize,
    limit: usize,
) -> (usize, usize) {
    if !lazy || visible_index < 0 {
        return (start, limit);
    }
    let visible = visible_index as usize;
    if visible >= start && visible < limit {
        (start, limit)
    } else if visible >= limit && visible < limit + OPTION_PAGE_SIZE {
        (start, limit + OPTION_PAGE_SIZE)
    } else if visible < start && visible + OPTION_PAGE_SIZE >= start {
        (start.saturating_sub(OPTION_PAGE_SIZE), limit)
    } else {
        let new_start = visible / OPTION_PAGE_SIZE * OPTION_PAGE_SIZE;
        (new_start, new_start + OPTION_PAGE_SIZE)
    }
}

/// Loading earlier rows moves the window start back one page, floored at 0.
pub fn load_previous_start(start: usize) -> usize {
    start.saturating_sub(OPTION_PAGE_SIZE)
}

pub fn load_more_limit(limit: usize) -> usize {
    limit + OPTION_PAGE_SIZE
}

/// Selected option indices: membership for multiple, equality otherwise.
pub fn selected_indices(
    values: &[&str],
    multiple: bool,
    value: Option<&str>,
    selected: &[&str],
) -> Vec<usize> {
    values
        .iter()
        .enumerate()
        .filter(|(_, candidate)| {
            if multiple {
                selected.contains(candidate)
            } else {
                value == Some(candidate)
            }
        })
        .map(|(index, _)| index)
        .collect()
}

pub fn selected_index(indices: &[usize]) -> Option<usize> {
    indices.first().copied()
}

/// The field names the chosen options, or the empty label when none is.
pub fn selected_name(names: &[&str], indices: &[usize], empty_label: &str) -> String {
    let chosen: Vec<&str> = indices
        .iter()
        .filter_map(|index| names.get(*index).copied())
        .collect();
    if chosen.is_empty() {
        empty_label.to_string()
    } else {
        chosen.join(", ")
    }
}

/// Native options of a lazy list: every checked option for multiple, the
/// single selected one otherwise, all options when not lazy.
pub fn native_option_indices(
    lazy: bool,
    multiple: bool,
    selected: &[usize],
    option_count: usize,
) -> Vec<usize> {
    if !lazy {
        (0..option_count).collect()
    } else if multiple {
        selected.to_vec()
    } else {
        selected.first().copied().into_iter().collect()
    }
}

/// Content-sized selects reserve their default option's width only when a
/// listed default exists outside settings rows and multi-selects.
pub fn default_sizer_eligible(
    size_to_content: bool,
    in_settings_row: bool,
    multiple: bool,
    setting_key: &str,
    has_default_setting: bool,
) -> bool {
    size_to_content
        && !in_settings_row
        && !multiple
        && !setting_key.is_empty()
        && has_default_setting
}

pub fn sizer_shown(size_to_content: bool, in_settings_row: bool) -> bool {
    size_to_content || in_settings_row
}

/// Names that size the field: sizing names win over option names, the empty
/// label always counts, multi-selects reserve every option checked.
pub fn all_sizer_names(
    sizing_names: Option<&[&str]>,
    names: &[&str],
    empty_label: &str,
    multiple: bool,
) -> String {
    let mut parts: Vec<String> = sizing_names
        .unwrap_or(names)
        .iter()
        .map(|name| name.to_string())
        .collect();
    parts.push(empty_label.to_string());
    parts.push(if multiple {
        names.join(", ")
    } else {
        String::new()
    });
    parts.retain(|part| !part.is_empty());
    parts.join("\n")
}

pub fn has_option_icons(icon_is_array: &[bool], images: &[Option<&str>]) -> bool {
    icon_is_array.iter().any(|is_array| *is_array)
        || images
            .iter()
            .any(|image| image.is_some_and(|src| !src.is_empty()))
}

pub fn has_option_visuals(has_icons: bool, colors: &[Option<&str>]) -> bool {
    has_icons
        || colors
            .iter()
            .any(|color| color.is_none() || color.is_some_and(|value| !value.is_empty()))
}

/// The field lists several chosen options by name, so no single one's
/// icon or image leads it.
pub fn selected_visual_shown(multiple: bool, selected_count: usize) -> bool {
    !(multiple && selected_count != 1)
}

pub fn selected_locale(is_locale_selector: bool, value: &str) -> Option<&str> {
    if !is_locale_selector || value == "system" || value.is_empty() {
        None
    } else {
        Some(value)
    }
}

/// Highlight movement among the filtered options, clamped at both ends; a
/// highlight outside the filter jumps to the end the offset points from.
pub fn move_active_index(visible: &[usize], active: usize, offset: i64) -> Option<usize> {
    if visible.is_empty() {
        return None;
    }
    let next = match visible.iter().position(|index| *index == active) {
        None => {
            if offset > 0 {
                0
            } else {
                visible.len() - 1
            }
        }
        Some(current) => (current as i64 + offset).clamp(0, visible.len() as i64 - 1) as usize,
    };
    Some(visible[next])
}

/// The first option from `index` on, walking by `step`, that is not disabled.
pub fn enabled_index_from(disabled: &[bool], index: i64, step: i64) -> Option<usize> {
    let mut i = index;
    while i >= 0 && (i as usize) < disabled.len() {
        if !disabled[i as usize] {
            return Some(i as usize);
        }
        i += step;
    }
    None
}

/// Closed-select offset target: clamping after the offset lands moving
/// down from an unlisted value (no selection) on the first option.
/// Disabled options are stepped over, falling back the other way.
pub fn select_offset_target(
    disabled: &[bool],
    selected: Option<usize>,
    offset: i64,
) -> Option<usize> {
    if disabled.is_empty() {
        return None;
    }
    let base = selected.map(|index| index as i64).unwrap_or(-1);
    let target = (base + offset).clamp(0, disabled.len() as i64 - 1);
    let step = offset.signum();
    enabled_index_from(disabled, target, step)
        .or_else(|| enabled_index_from(disabled, target, -step))
}

/// Home/End on a closed select pick the first/last enabled option.
pub fn edge_index(disabled: &[bool], home: bool) -> Option<usize> {
    if disabled.is_empty() {
        None
    } else if home {
        enabled_index_from(disabled, 0, 1)
    } else {
        enabled_index_from(disabled, disabled.len() as i64 - 1, -1)
    }
}

/// Arrow and page keys as highlight/selection offsets.
pub fn key_offset(key: &str) -> Option<i64> {
    match key {
        "ArrowDown" => Some(1),
        "ArrowUp" => Some(-1),
        "PageDown" => Some(PAGE_KEY_OFFSET),
        "PageUp" => Some(-PAGE_KEY_OFFSET),
        _ => None,
    }
}

/// Typeahead matches the first name starting with the typed prefix.
pub fn typeahead_match(names: &[&str], prefix: &str) -> Option<usize> {
    let prefix = prefix.to_lowercase();
    names
        .iter()
        .position(|name| name.to_lowercase().starts_with(&prefix))
}

/// Toggling one value of a multiple select, keeping option order.
pub fn toggle_multiple<'a>(values: &[&'a str], selected: &[&str], target: &str) -> Vec<&'a str> {
    values
        .iter()
        .copied()
        .filter(|value| {
            if *value == target {
                !selected.contains(value)
            } else {
                selected.contains(value)
            }
        })
        .collect()
}

/// Whether picking an option emits a change: disabled picks never do, a
/// single pick only when the value actually changes.
pub fn pick_emits_change(
    disabled: bool,
    value_disabled: bool,
    multiple: bool,
    same_value: bool,
) -> bool {
    !disabled && !value_disabled && (multiple || !same_value)
}

/// Native select change: chosen values in option order for multiple; the
/// matching option value (original type) or the raw string otherwise.
pub fn native_multiple_values<'a>(values: &[&'a str], chosen: &[&str]) -> Vec<&'a str> {
    values
        .iter()
        .copied()
        .filter(|value| chosen.contains(value))
        .collect()
}

pub fn native_single_value<'a>(values: &[&'a str], chosen: &'a str) -> &'a str {
    values
        .iter()
        .copied()
        .find(|value| *value == chosen)
        .unwrap_or(chosen)
}

/// Preview emits while open once it was already open, and `null` on close.
pub fn preview_emitted(shown: bool, was_shown: bool) -> bool {
    let _ = shown;
    was_shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_visibility_and_filtering() {
        assert!(search_panel(true, false));
        assert!(!show_search(false, true, 10));
        assert!(show_search(false, true, 11));
        let names = ["Apple", "banana", "Apricot"];
        assert_eq!(filtered_option_indices(&names, " ap ", true), [0, 2]);
        assert_eq!(filtered_option_indices(&names, "ap", false), [0, 1, 2]);
    }

    #[test]
    fn lazy_window() {
        assert_eq!(rendered_window(true, 0, 100, 40), (0, 40));
        assert_eq!(render_option_at(true, 150, 0, 100), (0, 200));
        assert_eq!(render_option_at(true, 90, 100, 200), (0, 200));
        assert_eq!(render_option_at(true, 450, 0, 100), (400, 500));
        assert_eq!(render_option_at(false, 450, 0, 100), (0, 100));
        assert_eq!(load_previous_start(50), 0);
    }

    #[test]
    fn selection_rules() {
        let values = ["a", "b", "c"];
        assert_eq!(selected_indices(&values, true, None, &["c", "a"]), [0, 2]);
        assert_eq!(selected_indices(&values, false, Some("b"), &[]), [1]);
        assert_eq!(selected_name(&["A", "B"], &[1], "none"), "B");
        assert_eq!(selected_name(&["A"], &[], "none"), "none");
        assert_eq!(toggle_multiple(&values, &["a", "b"], "b"), ["a"]);
        assert_eq!(toggle_multiple(&values, &["a"], "c"), ["a", "c"]);
        assert!(!pick_emits_change(false, false, false, true));
        assert!(pick_emits_change(false, false, true, true));
    }

    #[test]
    fn movement_and_disabled() {
        let visible = [2, 5, 9];
        assert_eq!(move_active_index(&visible, 5, 10), Some(9));
        assert_eq!(move_active_index(&visible, 7, -1), Some(9));
        assert_eq!(move_active_index(&visible, 7, 1), Some(2));
        let disabled = [true, false, true, false];
        assert_eq!(enabled_index_from(&disabled, 2, 1), Some(3));
        assert_eq!(select_offset_target(&disabled, None, 1), Some(1));
        assert_eq!(select_offset_target(&disabled, Some(3), 1), Some(3));
        assert_eq!(edge_index(&disabled, true), Some(1));
        assert_eq!(edge_index(&disabled, false), Some(3));
        assert_eq!(key_offset("PageUp"), Some(-10));
    }

    #[test]
    fn sizer_and_locale() {
        assert!(default_sizer_eligible(true, false, false, "theme", true));
        assert!(!default_sizer_eligible(true, true, false, "theme", true));
        assert_eq!(all_sizer_names(None, &["A", "B"], "", true), "A\nB\nA, B");
        assert_eq!(selected_locale(true, "system"), None);
        assert_eq!(selected_locale(true, "de"), Some("de"));
        assert_eq!(described_by(Some("a"), Some("b")).as_deref(), Some("a b"));
        assert_eq!(described_by(None, None), None);
        assert_eq!(typeahead_match(&["Apple", "apricot"], "APR"), Some(1));
    }
}
