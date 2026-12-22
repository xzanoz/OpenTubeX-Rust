//! Port of the pure row-balancing and labeling logic in
//! `src/renderer/components/FtMobileContextMenu/FtMobileContextMenu.vue`
//! (`quickActionAccessibleName`, `balanceQuickActionRows`,
//! `mobileContextQuickActionGroups`, and the non-quick filter behind
//! `mobileContextMenuRows`).
//!
//! Caller boundary: Vue reactivity, the sheet, focus handling, sharing, and
//! `collapseSeparators` (from `helpers/menuSeparators`) stay in the caller;
//! this module only decides names, grouping, and row shapes. JavaScript
//! `toLocaleLowerCase` is approximated with Unicode lowercasing, which
//! matches for the labels involved; locale-specific casing is the caller's.

/// `MOBILE_QUICK_ACTION_COLUMNS`.
pub const MOBILE_QUICK_ACTION_COLUMNS: usize = 4;

/// `quickActionAccessibleName`: the label alone when there is no short label
/// or the label already contains it (case-insensitively), otherwise
/// `"short, label"`. An empty short label counts as missing, as in
/// JavaScript falsiness.
pub fn quick_action_accessible_name(label: &str, short_label: Option<&str>) -> String {
    match short_label {
        Some(short)
            if !short.is_empty() && !label.to_lowercase().contains(&short.to_lowercase()) =>
        {
            format!("{short}, {label}")
        }
        _ => label.to_string(),
    }
}

/// `balanceQuickActionRows`: rows of at most
/// [`MOBILE_QUICK_ACTION_COLUMNS`] actions, rebalanced so rows differ by at
/// most one column (5 actions become 3+2, 7 become 4+3, 9 become 3+3+3).
/// An empty list yields no rows: in JavaScript the column count is `NaN`
/// and `Array.from` treats the resulting length as 0.
pub fn balance_quick_action_rows<T>(actions: &[T]) -> Vec<&[T]> {
    if actions.is_empty() {
        return Vec::new();
    }
    let row_count = actions.len().div_ceil(MOBILE_QUICK_ACTION_COLUMNS);
    let columns = actions.len().div_ceil(row_count);
    actions.chunks(columns).collect()
}

/// One entry of `mobileContextQuickActionGroups`.
#[derive(Debug, Clone, PartialEq)]
pub struct QuickActionGroup<'a, T> {
    pub class_name: &'a str,
    pub rows: Vec<&'a [T]>,
}

/// `mobileContextQuickActionGroups`: empty groups are dropped, the rest are
/// balanced into rows, order preserved.
pub fn mobile_context_quick_action_groups<'a, T>(
    groups: &[(&'a str, &'a [T])],
) -> Vec<QuickActionGroup<'a, T>> {
    groups
        .iter()
        .filter(|(_, actions)| !actions.is_empty())
        .map(|(class_name, actions)| QuickActionGroup {
            class_name,
            rows: balance_quick_action_rows(actions),
        })
        .collect()
}

/// The filter behind `mobileContextMenuRows`: menu items that are not quick
/// actions, in order. The caller still runs `collapseSeparators` on the
/// result, exactly as the component does.
pub fn non_quick_menu_rows<T>(items: &[T], is_quick_action: impl Fn(&T) -> bool) -> Vec<&T> {
    items.iter().filter(|item| !is_quick_action(item)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row_lengths<T>(rows: &[&[T]]) -> Vec<usize> {
        rows.iter().map(|row| row.len()).collect()
    }

    #[test]
    fn accessible_name_prefixes_only_new_short_labels() {
        assert_eq!(quick_action_accessible_name("Copy link", None), "Copy link");
        assert_eq!(
            quick_action_accessible_name("Copy link", Some("")),
            "Copy link"
        );
        assert_eq!(
            quick_action_accessible_name("Copy Link", Some("copy")),
            "Copy Link"
        );
        assert_eq!(
            quick_action_accessible_name("Open externally", Some("Tab")),
            "Tab, Open externally"
        );
    }

    #[test]
    fn rows_balance_within_four_columns() {
        let actions: Vec<i32> = (0..13).collect();
        assert_eq!(
            row_lengths(&balance_quick_action_rows(&actions[..0])),
            vec![]
        );
        assert_eq!(
            row_lengths(&balance_quick_action_rows(&actions[..1])),
            vec![1]
        );
        assert_eq!(
            row_lengths(&balance_quick_action_rows(&actions[..4])),
            vec![4]
        );
        assert_eq!(
            row_lengths(&balance_quick_action_rows(&actions[..5])),
            vec![3, 2]
        );
        assert_eq!(
            row_lengths(&balance_quick_action_rows(&actions[..6])),
            vec![3, 3]
        );
        assert_eq!(
            row_lengths(&balance_quick_action_rows(&actions[..7])),
            vec![4, 3]
        );
        assert_eq!(
            row_lengths(&balance_quick_action_rows(&actions[..8])),
            vec![4, 4]
        );
        assert_eq!(
            row_lengths(&balance_quick_action_rows(&actions[..9])),
            vec![3, 3, 3]
        );
        assert_eq!(
            row_lengths(&balance_quick_action_rows(&actions[..13])),
            vec![4, 4, 4, 1]
        );
    }

    #[test]
    fn rows_keep_action_order() {
        let actions = ["a", "b", "c", "d", "e"];
        assert_eq!(
            balance_quick_action_rows(&actions),
            vec![&["a", "b", "c"][..], &["d", "e"][..]]
        );
    }

    #[test]
    fn groups_drop_empty_and_balance_the_rest() {
        let quick = [1, 2, 3, 4, 5];
        let thumbs: [i32; 0] = [];
        let groups = mobile_context_quick_action_groups(&[
            ("mobileLinkShortcutRow", &quick[..]),
            ("mobileThumbnailActionRow", &thumbs[..]),
        ]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].class_name, "mobileLinkShortcutRow");
        assert_eq!(row_lengths(&groups[0].rows), vec![3, 2]);
    }

    #[test]
    fn non_quick_rows_filter_in_order() {
        let items = [
            ("share", true),
            ("open", false),
            ("copy", true),
            ("save", false),
        ];
        let rows = non_quick_menu_rows(&items, |item| item.1);
        assert_eq!(rows, vec![&("open", false), &("save", false)]);
    }
}
