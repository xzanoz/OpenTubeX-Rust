//! Pure decisions of `src/renderer/components/Settings/Appearance/InterfaceCustomizer/QuickSettingsCustomizer.vue`.
//!
//! Caller boundary: Vue reactivity, i18n, store dispatch, the catalog/
//! section builders, drag handling, focus and outside-press listening stay
//! with the caller. It hands in id lists and section lookups.

/// Picker element id: `quick-setting-picker-` + Vue id without colons.
pub fn picker_id(vue_id: &str) -> String {
    format!("quick-setting-picker-{}", vue_id.replace(':', ""))
}
/// Exact equality with the defaults, order included.
pub fn is_default_quick_settings(current: &[&str], defaults: &[&str]) -> bool {
    current == defaults
}
/// Selected ids that exist in the catalog, in saved order.
pub fn selected_known_ids<'a>(saved: &[&'a str], catalog_ids: &[&str]) -> Vec<&'a str> {
    saved
        .iter()
        .copied()
        .filter(|id| catalog_ids.contains(id))
        .collect()
}
/// Section ids of the selected settings, first occurrence order, no dupes.
pub fn section_ids<'a>(selected_sections: &[&'a str]) -> Vec<&'a str> {
    let mut out: Vec<&str> = Vec::new();
    for section in selected_sections {
        if !out.contains(section) {
            out.push(section);
        }
    }
    out
}
/// Catalog settings not yet selected (caller locale-sorts by label).
pub fn available_ids<'a>(catalog_ids: &[&'a str], selected: &[&str]) -> Vec<&'a str> {
    catalog_ids
        .iter()
        .copied()
        .filter(|id| !selected.contains(id))
        .collect()
}
/// Adding appends the chosen id; unknown picker index changes nothing.
pub fn with_added<'a>(current: &[&'a str], chosen: Option<&'a str>) -> Option<Vec<&'a str>> {
    chosen.map(|id| {
        let mut next = current.to_vec();
        next.push(id);
        next
    })
}
/// Removing filters the id out (all occurrences, as JS `filter`).
pub fn without_setting<'a>(current: &[&'a str], setting_id: &str) -> Vec<&'a str> {
    current
        .iter()
        .copied()
        .filter(|id| *id != setting_id)
        .collect()
}
/// Picker toggle: closed opens (clearing search), open closes; inactive
/// overlay ignores the toggle entirely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerToggle {
    Ignored,
    Open,
    Close,
}
pub fn picker_toggle(overlay_active: bool, open: bool) -> PickerToggle {
    if !overlay_active {
        PickerToggle::Ignored
    } else if open {
        PickerToggle::Close
    } else {
        PickerToggle::Open
    }
}
/// Outside press closes only an open picker when the press is outside the
/// anchor.
pub fn close_on_outside_press(open: bool, press_inside_anchor: bool) -> bool {
    open && !press_inside_anchor
}
/// 1-based position announced after a move.
pub fn announced_position(zero_based: usize) -> usize {
    zero_based + 1
}
/// Target index within the visible section for a move offset.
pub fn move_target_index(current: usize, offset: i64) -> i64 {
    current as i64 + offset
}
/// Section reorder keeping unavailable platform-specific sections in
/// place: visible slots are refilled from the new visible order, hidden
/// sections stay at their index. `all` may contain `None` for ids whose
/// section is unknown (JS `undefined`), which also stays put.
pub fn reorder_sections<'a>(
    all: &[Option<&'a str>],
    visible_new_order: &[&'a str],
) -> Vec<Option<&'a str>> {
    let mut visible = visible_new_order.iter();
    all.iter()
        .map(|section| match section {
            Some(id) if visible_new_order.contains(id) => visible.next().copied(),
            other => *other,
        })
        .collect()
}
/// Flatten reordered sections back to setting ids: each section's saved
/// settings in saved order. Settings whose section is `None`/unknown are
/// dropped unless a `None` section slot exists (JS `flatMap` over
/// `undefined` keeps those too).
pub fn flatten_by_sections<'a>(
    sections: &[Option<&str>],
    saved: &[(&'a str, Option<&str>)],
) -> Vec<&'a str> {
    sections
        .iter()
        .flat_map(|section| {
            saved
                .iter()
                .filter(move |(_, saved_section)| saved_section == section)
                .map(|(id, _)| *id)
        })
        .collect()
}
/// Reset restores a copy of the defaults.
pub fn reset_ids<'a>(defaults: &[&'a str]) -> Vec<&'a str> {
    defaults.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection() {
        assert_eq!(picker_id(":r0:"), "quick-setting-picker-r0");
        assert!(is_default_quick_settings(&["a", "b"], &["a", "b"]));
        assert!(!is_default_quick_settings(&["b", "a"], &["a", "b"]));
        assert_eq!(
            selected_known_ids(&["a", "gone", "b"], &["a", "b"]),
            vec!["a", "b"]
        );
        assert_eq!(section_ids(&["s1", "s2", "s1"]), vec!["s1", "s2"]);
        assert_eq!(available_ids(&["a", "b", "c"], &["b"]), vec!["a", "c"]);
    }
    #[test]
    fn edits_and_picker() {
        assert_eq!(with_added(&["a"], Some("b")), Some(vec!["a", "b"]));
        assert_eq!(with_added(&["a"], None), None);
        assert_eq!(without_setting(&["a", "b", "a"], "a"), vec!["b"]);
        assert_eq!(picker_toggle(false, false), PickerToggle::Ignored);
        assert_eq!(picker_toggle(true, true), PickerToggle::Close);
        assert!(close_on_outside_press(true, false));
        assert_eq!(announced_position(0), 1);
        assert_eq!(move_target_index(2, -1), 1);
    }
    #[test]
    fn section_reorder_keeps_hidden() {
        // Visible s1,s3 swapped; hidden s2 and unknown stay in place.
        let all = [Some("s1"), Some("s2"), Some("s3"), None];
        let reordered = reorder_sections(&all, &["s3", "s1"]);
        assert_eq!(reordered, vec![Some("s3"), Some("s2"), Some("s1"), None]);
        let saved = [
            ("a", Some("s1")),
            ("b", Some("s2")),
            ("c", Some("s3")),
            ("d", None),
        ];
        assert_eq!(
            flatten_by_sections(&reordered, &saved),
            vec!["c", "b", "a", "d"]
        );
    }
}
